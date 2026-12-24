mod db;
mod seed;

use axum::{
    async_trait,
    extract::{FromRequestParts, Host, Path, Query, State},
    http::{header, request::Parts, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{delete, get, post, put},
    Json, Router,
};
use db::Database;
use diagnode_shared::{
    AdoptDeviceRequest, AgentRecoveryTask, BulkAdoptRequest, CreateNetworkConfigRequest,
    CreateSiteGroupRequest, CreateUserRequest, DeviceRecord, DeviceShieldRequest,
    DownMuteNoteRequest, LoginRequest, PingResult, RebootDeviceRequest, RegisterDeviceRequest,
    ScanNetworkRequest, ScannedHost, TelemetryPayload, UpdateDeviceRequest,
    UpdateShieldConfigRequest, UpdateUserRequest, UserInfo, UserRole,
};
use futures_util::stream::Stream;
use serde::{Deserialize, Serialize};
use std::{
    convert::Infallible,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use sysinfo::System;
use tokio::sync::broadcast;
use tokio_stream::{wrappers::BroadcastStream, StreamExt};
use tower_http::{
    cors::{Any, CorsLayer},
    services::ServeDir,
    trace::TraceLayer,
};
use tracing::info;

#[derive(Clone)]
struct AppState {
    db: Database,
    events_tx: broadcast::Sender<String>,
    sys_info: Arc<Mutex<System>>,
}

#[derive(Serialize)]
struct ApiError {
    error: String,
}

fn err_response(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(ApiError { error: msg.into() })).into_response()
}

fn extract_bearer_or_query_token(parts: &Parts) -> Option<String> {
    if let Some(auth) = parts.headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    if let Some(query) = parts.uri.query() {
        for pair in query.split('&') {
            if let Some(val) = pair.strip_prefix("token=") {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

struct AuthUser {
    user: UserInfo,
    token: String,
}

#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = extract_bearer_or_query_token(parts).ok_or_else(|| {
            err_response(StatusCode::UNAUTHORIZED, "Silakan login terlebih dahulu")
        })?;
        let user = state.db.validate_token(&token).ok_or_else(|| {
            err_response(
                StatusCode::UNAUTHORIZED,
                "Sesi login tidak valid atau telah kedaluwarsa",
            )
        })?;
        Ok(AuthUser { user, token })
    }
}

struct AdminUser(UserInfo);

#[async_trait]
impl FromRequestParts<AppState> for AdminUser {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = AuthUser::from_request_parts(parts, state).await?;
        if auth.user.role != UserRole::Admin {
            return Err(err_response(
                StatusCode::FORBIDDEN,
                "Akses ditolak: fitur ini khusus untuk role Admin",
            ));
        }
        Ok(AdminUser(auth.user))
    }
}

#[derive(Deserialize)]
struct HistoryQuery {
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct InstallScriptQuery {
    subnet: Option<String>,
    interval: Option<u64>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("RUST_LOG")
                .unwrap_or_else(|_| "diagnode_server=info,tower_http=info".into()),
        )
        .init();

    let db_path = std::env::var("DIAGNODE_DB").unwrap_or_else(|_| "diagnode.db".to_string());
    let bind_addr = std::env::var("DIAGNODE_BIND").unwrap_or_else(|_| "0.0.0.0:3000".to_string());
    let web_dir = std::env::var("DIAGNODE_WEB_DIR").unwrap_or_else(|_| "web".to_string());

    let db = Database::open(&db_path).expect("Gagal membuka database SQLite");

    if db
        .ensure_default_admin()
        .expect("Gagal inisialisasi akun admin default")
    {
        info!("Akun Admin default dibuat -> Username: admin | Password: Admin@123");
    }

    seed::ensure_default_sites(&db);

    if db.is_empty().unwrap_or(false) && std::env::var("DIAGNODE_SEED_DEMO").is_ok() {
        info!("Database kosong & DIAGNODE_SEED_DEMO aktif — mengisi data demo instansi awal...");
        seed::seed_demo_data(&db);
    }

    let (events_tx, _) = broadcast::channel::<String>(256);
    let mut sys = System::new();
    sys.refresh_cpu_all();
    sys.refresh_memory();
    let sys_info = Arc::new(Mutex::new(sys));
    let state = AppState {
        db: db.clone(),
        events_tx: events_tx.clone(),
        sys_info: sys_info.clone(),
    };

    // Background 15-second real-time Ping/SNMP poller for Access Points, Switch Manage & Routers
    {
        let poller_db = db.clone();
        let poller_tx = events_tx.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(15));
            loop {
                interval.tick().await;
                let infra_devices: Vec<DeviceRecord> = poller_db
                    .list_devices()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|d| d.device_type.is_network_infra())
                    .collect();

                for dev in infra_devices {
                    let db_c = poller_db.clone();
                    let tx_c = poller_tx.clone();
                    tokio::spawn(async move {
                        let _ = probe_single_infra_device(&db_c, &tx_c, &dev).await;
                    });
                }
            }
        });
    }

    // Background 60-second Auto-Reboot Scheduler for Access Points (checks interval days + HH:MM WIB)
    {
        use chrono::Timelike;
        let sched_db = db.clone();
        let sched_tx = events_tx.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(60));
            let wib = chrono::FixedOffset::east_opt(7 * 3600).unwrap();
            loop {
                interval.tick().await;
                let now = chrono::Utc::now();
                let now_wib = now.with_timezone(&wib);
                let scheduled_aps: Vec<DeviceRecord> = sched_db
                    .list_devices()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|d| {
                        d.device_type.is_network_infra()
                            && d.auto_reboot_enabled
                            && d.auto_reboot_interval_days >= 1
                            && !d.ssh_username.trim().is_empty()
                            && !d.ssh_password.is_empty()
                    })
                    .collect();

                for ap in scheduled_aps {
                    let mut parts = ap.auto_reboot_time.trim().split(':');
                    let target_h: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(3).min(23);
                    let target_m: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0).min(59);

                    if now_wib.hour() != target_h || now_wib.minute() != target_m {
                        continue;
                    }

                    let due = match ap.last_auto_reboot_at {
                        Some(last) => {
                            let elapsed = now - last;
                            elapsed >= chrono::Duration::hours((ap.auto_reboot_interval_days as i64) * 24 - 1)
                        }
                        None => true,
                    };
                    if !due {
                        continue;
                    }
                    let ip_str = ap
                        .last_reported_ip
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(&ap.static_ip)
                        .trim()
                        .to_string();
                    if ip_str.parse::<std::net::IpAddr>().is_err() {
                        continue;
                    }
                    let db_c = sched_db.clone();
                    let tx_c = sched_tx.clone();
                    let mac_c = ap.mac_address.clone();
                    let name_c = ap.operator_name.clone();
                    let user_c = ap.ssh_username.trim().to_string();
                    let pass_c = ap.ssh_password.clone();
                    let days = ap.auto_reboot_interval_days;
                    let time_lbl = format!("{:02}:{:02}", target_h, target_m);
                    // Mark timestamp before running to avoid duplicate triggers within the same cycle
                    let _ = db_c.mark_auto_rebooted(&mac_c);
                    tokio::spawn(async move {
                        let ip_clone = ip_str.clone();
                        let u_clone = user_c.clone();
                        let p_clone = pass_c.clone();
                        let res = tokio::task::spawn_blocking(move || {
                            execute_ssh_reboot(&ip_clone, &u_clone, &p_clone)
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("Task error: {e}")));
                        match res {
                            Ok(_) => {
                                let _ = db_c.append_device_log(
                                    &mac_c,
                                    "INFO",
                                    "SSH",
                                    &format!(
                                        "Auto-Reboot terjadwal (setiap {} hari jam {} WIB) berhasil dikirim ke {} ({})",
                                        days, time_lbl, name_c, ip_str
                                    ),
                                );
                                let _ = tx_c.send(
                                    serde_json::json!({
                                        "type": "device_rebooted",
                                        "mac": mac_c,
                                        "scheduled": true
                                    })
                                    .to_string(),
                                );
                            }
                            Err(err) => {
                                let _ = db_c.append_device_log(
                                    &mac_c,
                                    "ERROR",
                                    "SSH",
                                    &format!(
                                        "Auto-Reboot terjadwal (setiap {} hari jam {} WIB) gagal ke {} ({}): {}",
                                        days, time_lbl, name_c, ip_str, err
                                    ),
                                );
                            }
                        }
                    });
                }
            }
        });
    }

    let api_router = Router::new()
        // Public endpoints
        .route("/health", get(api_health))
        .route("/auth/login", post(api_login))
        .route("/auth/avatar", get(api_user_avatar))
        .route("/telemetry", post(api_ingest_telemetry))
        // Authenticated endpoints (Admin & Teknisi)
        .route("/auth/logout", post(api_logout))
        .route("/auth/me", get(api_me))
        .route("/stats", get(api_stats))
        .route("/devices", get(api_list_devices).post(api_register_device))
        .route("/devices/bulk-adopt", post(api_bulk_adopt_devices))
        .route("/logs", get(api_global_logs))
        .route("/network/scan", post(api_scan_network))
        .route(
            "/devices/:mac",
            get(api_get_device)
                .put(api_update_device)
                .delete(api_delete_device),
        )
        .route("/devices/:mac/history", get(api_device_history))
        .route("/devices/:mac/logs", get(api_device_logs))
        .route("/devices/:mac/ping", post(api_device_ping))
        .route("/devices/:mac/adopt", post(api_adopt_device))
        .route("/devices/:mac/forget", post(api_forget_device))
        .route("/devices/:mac/down-note", post(api_set_down_note))
        .route("/devices/:mac/probe", post(api_probe_infra_device))
        .route("/devices/:mac/reboot", post(api_reboot_device))
        .route("/devices/:mac/shield", post(api_set_device_shield))
        .route("/devices/:mac/scan", post(api_request_device_scan))
        .route("/devices/:mac/recovery", post(api_trigger_device_recovery))
        .route("/devices/:mac/simulate", post(api_simulate_device))
        .route("/shield/config", get(api_get_shield_config).put(api_update_shield_config))
        .route("/shield/apply-all", post(api_shield_apply_all))
        .route("/sites", get(api_list_sites).post(api_add_site))
        .route("/sites/:id", delete(api_delete_site))
        .route("/networks", get(api_list_networks).post(api_add_network))
        .route("/networks/:id", delete(api_delete_network))
        .route("/mikrotik/leases", get(api_mikrotik_leases))
        .route("/events", get(api_sse_events))
        // Admin-only User Management endpoints
        .route("/users", get(api_list_users).post(api_create_user))
        .route("/users/:id", put(api_update_user).delete(api_delete_user));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let web_path = PathBuf::from(&web_dir);
    let app = Router::new()
        .nest("/api", api_router)
        .route("/install.ps1", get(serve_install_ps1))
        .route("/install.sh", get(serve_install_sh))
        .route("/download/diagnode-agent.exe", get(serve_agent_binary))
        .route("/download/diagnode-agent-linux", get(serve_agent_linux_binary))
        .fallback_service(ServeDir::new(web_path).append_index_html_on_directories(true))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr: SocketAddr = bind_addr
        .parse()
        .expect("Format DIAGNODE_BIND tidak valid (contoh: 0.0.0.0:3000)");

    info!("=========================================================");
    info!(" DiagNode Server (Axum + SQLite) berjalan di http://{}", addr);
    info!(" Database : {}", db_path);
    info!(" Dashboard: http://localhost:{}/", addr.port());
    info!(" Login    : admin / Admin@123 (default)");
    info!("=========================================================");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Gagal bind TCP listener");
    axum::serve(listener, app).await.expect("Server error");
}

// -------------------- Public & Auth Handlers --------------------

async fn api_health() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "service": "diagnode-server",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

async fn serve_agent_binary() -> Response {
    let candidates = [
        std::env::var("DIAGNODE_AGENT_BIN").unwrap_or_default(),
        "/app/diagnode-agent.exe".to_string(),
        "diagnode-agent.exe".to_string(),
        "target/release/diagnode-agent.exe".to_string(),
        "target/x86_64-pc-windows-gnu/release/diagnode-agent.exe".to_string(),
        "target/debug/diagnode-agent.exe".to_string(),
    ];

    for path in candidates.iter().filter(|p| !p.is_empty()) {
        if let Ok(bytes) = tokio::fs::read(path).await {
            return (
                [
                    (header::CONTENT_TYPE, "application/octet-stream"),
                    (
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=\"diagnode-agent.exe\"",
                    ),
                ],
                bytes,
            )
                .into_response();
        }
    }

    err_response(
        StatusCode::NOT_FOUND,
        "File diagnode-agent.exe belum ditemukan di server. Pastikan image Docker terbaru sudah di-build atau upload diagnode-agent.exe ke /app/diagnode-agent.exe.",
    )
}

async fn serve_agent_linux_binary() -> Response {
    let candidates = [
        std::env::var("DIAGNODE_AGENT_LINUX_BIN").unwrap_or_default(),
        "/app/diagnode-agent-linux".to_string(),
        "diagnode-agent-linux".to_string(),
        "target/release/diagnode-agent".to_string(),
        "target/x86_64-unknown-linux-gnu/release/diagnode-agent".to_string(),
        "target/debug/diagnode-agent".to_string(),
    ];

    for path in candidates.iter().filter(|p| !p.is_empty()) {
        if let Ok(bytes) = tokio::fs::read(path).await {
            return (
                [
                    (header::CONTENT_TYPE, "application/octet-stream"),
                    (
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=\"diagnode-agent-linux\"",
                    ),
                ],
                bytes,
            )
                .into_response();
        }
    }

    err_response(
        StatusCode::NOT_FOUND,
        "File diagnode-agent-linux belum ditemukan di server. Build image Docker terbaru atau letakkan binary Linux di /app/diagnode-agent-linux.",
    )
}

async fn serve_install_sh(
    State(state): State<AppState>,
    Host(host): Host,
    headers: axum::http::HeaderMap,
    Query(q): Query<InstallScriptQuery>,
) -> Response {
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or("http").trim())
        .filter(|s| *s == "https" || *s == "http")
        .unwrap_or("http");
    let server_url = format!("{scheme}://{host}");
    let default_subnet = state
        .db
        .list_networks()
        .ok()
        .and_then(|nets| nets.first().map(|n| n.cidr.clone()))
        .unwrap_or_else(|| "10.10.10.0/24".to_string());
    let subnet = q
        .subnet
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_subnet);
    let interval = q.interval.unwrap_or(15).clamp(5, 3600);

    let script = format!(
        r#"#!/usr/bin/env bash
# ============================================================================
# DiagNode Agent — Linux & Docker Server Installer / Clean Uninstaller
# ============================================================================
set -euo pipefail

SERVER_URL="{server_url}"
SUBNET="{subnet}"
INTERVAL="{interval}"
INSTALL_DIR="/opt/diagnode"
BIN_PATH="$INSTALL_DIR/diagnode-agent"
SERVICE_NAME="diagnode-agent"
SERVICE_FILE="/etc/systemd/system/${{SERVICE_NAME}}.service"
DOWNLOAD_URL="${{SERVER_URL}}/download/diagnode-agent-linux"

if [ "${{EUID:-$(id -u)}}" -ne 0 ]; then
  echo "[ERROR] Jalankan script ini dengan sudo / root: curl -fsSL \"${{SERVER_URL}}/install.sh\" | sudo bash"
  exit 1
fi

download_agent() {{
  mkdir -p "$INSTALL_DIR"
  echo "  Mengunduh diagnode-agent-linux dari $DOWNLOAD_URL ..."
  systemctl stop "$SERVICE_NAME" 2>/dev/null || true
  pkill -9 -f "$BIN_PATH" 2>/dev/null || true
  curl -fSL "$DOWNLOAD_URL" -o "$BIN_PATH"
  chmod +x "$BIN_PATH"
  echo "  [OK] Binary terpasang di $BIN_PATH"
}}

install_systemd() {{
  download_agent
  cat > "$SERVICE_FILE" <<EOF
[Unit]
Description=DiagNode Hardware & Server Diagnostic Agent
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
ExecStart=${{BIN_PATH}} --server ${{SERVER_URL}} --subnet ${{SUBNET}} --interval ${{INTERVAL}} --allow-any-subnet
Restart=always
RestartSec=10
WorkingDirectory=${{INSTALL_DIR}}

[Install]
WantedBy=multi-user.target
EOF

  systemctl daemon-reload
  systemctl enable --now "$SERVICE_NAME"
  echo ""
  echo "  [OK] DiagNode Agent terpasang sebagai systemd service & berjalan aktif!"
  echo "  Buka Dashboard ${{SERVER_URL}} -> menu PC & Laptop -> klik Adopt."
}}

test_once() {{
  [ -x "$BIN_PATH" ] || download_agent
  echo "  Mengirim telemetry sekali ke ${{SERVER_URL}} ..."
  "$BIN_PATH" --server "$SERVER_URL" --subnet "$SUBNET" --interval "$INTERVAL" --allow-any-subnet --once
}}

show_status() {{
  echo ""
  echo "  --- Status DiagNode Agent (Linux) ---"
  echo "  Binary  : $([ -x "$BIN_PATH" ] && echo "ADA ($BIN_PATH)" || echo "TIDAK ADA")"
  echo "  Service : $(systemctl is-active "$SERVICE_NAME" 2>/dev/null || echo "TIDAK TERDAFTAR")"
  echo "  Proses  : $(pgrep -a -f diagnode-agent || echo "TIDAK BERJALAN")"
}}

restart_agent() {{
  systemctl restart "$SERVICE_NAME" 2>/dev/null || true
  echo "  [OK] Service $SERVICE_NAME di-restart."
}}

stop_agent() {{
  systemctl stop "$SERVICE_NAME" 2>/dev/null || true
  pkill -9 -f "$BIN_PATH" 2>/dev/null || true
  echo "  [OK] Service $SERVICE_NAME dihentikan sementara."
}}

uninstall_clean() {{
  echo ""
  echo "  Menghapus DiagNode Agent secara bersih tanpa sisa..."
  systemctl stop "$SERVICE_NAME" 2>/dev/null || true
  systemctl disable "$SERVICE_NAME" 2>/dev/null || true
  rm -f "$SERVICE_FILE"
  systemctl daemon-reload 2>/dev/null || true
  systemctl reset-failed 2>/dev/null || true

  pkill -9 -f "diagnode-agent" 2>/dev/null || true
  sleep 1

  rm -rf "$INSTALL_DIR" /usr/local/bin/diagnode-agent /etc/diagnode /var/log/diagnode*

  # Bersihkan blok DiagNode Shield dari /etc/hosts jika ada
  if [ -f /etc/hosts ] && grep -q "BEGIN DIAGNODE SHIELD" /etc/hosts; then
    sed -i '/# === BEGIN DIAGNODE SHIELD ===/,/# === END DIAGNODE SHIELD ===/d' /etc/hosts 2>/dev/null || true
  fi

  echo "  [VERIFIKASI BERSIH]"
  echo "  - Systemd Service : $([ -f "$SERVICE_FILE" ] && echo "MASIH ADA" || echo "HILANG / BERSIH")"
  echo "  - Proses Aktif    : $(pgrep -f diagnode-agent >/dev/null 2>&1 && echo "MASIH ADA" || echo "HILANG / BERSIH")"
  echo "  - Folder Agent    : $([ -d "$INSTALL_DIR" ] && echo "MASIH ADA" || echo "HILANG / BERSIH")"
  echo "  [OK] DiagNode Agent telah di-uninstall bersih tak tersisa!"
}}

case "${{1:-}}" in
  --install)   install_systemd; exit 0 ;;
  --uninstall) uninstall_clean; exit 0 ;;
  --once)      test_once; exit 0 ;;
  --status)    show_status; exit 0 ;;
esac

if [ ! -t 0 ]; then
  install_systemd
  exit 0
fi

while true; do
  clear || true
  HOST_NAME="$(hostname 2>/dev/null || echo linux-host)"
  SVC_STATE="$(systemctl is-active "$SERVICE_NAME" 2>/dev/null || echo inactive)"
  printf "\033[1;36m"
  echo "+======================================================================+"
  echo "|   ____  ___    _    ____ _   _  ___  ____  _____    ____ _     ___   |"
  echo "|  |  _ \|_ _|  / \  / ___| \ | |/ _ \|  _ \| ____|  / ___| |   |_ _|  |"
  echo "|  | | | || |  / _ \| |  _|  \| | | | | | | |  _|   | |   | |    | |   |"
  echo "|  | |_| || | / ___ \ |_| | |\  | |_| | |_| | |___  | |___| |___ | |   |"
  echo "|  |____/|___/_/   \_\____|_| \_|\___/|____/|_____|  \____|_____|___|  |"
  printf "\033[0m"
  printf "\033[1;32m|  [SYS::AGENT_MANAGER v2.0]   //   Copyright (c) @rezkybangga         |\033[0m\n"
  echo "+======================================================================+"
  printf "  \033[0;90mHOST   :\033[0m %-24s \033[0;90mSTATUS :\033[0m %s\n" "$HOST_NAME" "$SVC_STATE"
  printf "  \033[0;90mSERVER :\033[0m %-24s \033[0;90mSUBNET :\033[0m %s\n" "$SERVER_URL" "$SUBNET"
  echo "+----------------------------------------------------------------------+"
  printf "  \033[1;32m> [1] ./install --systemd\033[0m     :: Install & Jalankan Service Otomatis\n"
  printf "  \033[1;36m> [2] ./agent   --once\033[0m        :: Tes Koneksi & Kirim Telemetry\n"
  printf "  \033[1;33m> [3] ./status  --inspect\033[0m     :: Cek Status Service, PID & Shield\n"
  printf "  \033[1;37m> [4] ./service --restart\033[0m     :: Restart Background Service\n"
  printf "  \033[0;33m> [5] ./service --stop\033[0m        :: Hentikan Service Sementara\n"
  printf "  \033[1;31m> [6] ./purge   --clean-all\033[0m   :: Uninstall Bersih Tak Tersisa\n"
  echo ""
  printf "  \033[0;90m> [0] exit 0\033[0m                  :: Keluar dari Console\n"
  echo "+----------------------------------------------------------------------+"
  printf "  \033[0;35m(c) 2026 rezkybangga — DiagNode Telemetry & Security Shield\033[0m\n"
  echo "+======================================================================+"
  echo ""
  printf "\033[1;32mroot@diagnode\033[0m:\033[1;36m~/agent\033[0m$ pilih [1-6,0] > "
  read -r choice
  case "$choice" in
    1) install_systemd; read -r -p "  [ENTER] Kembali ke console..." ;;
    2) test_once; read -r -p "  [ENTER] Kembali ke console..." ;;
    3) show_status; read -r -p "  [ENTER] Kembali ke console..." ;;
    4) restart_agent; read -r -p "  [ENTER] Kembali ke console..." ;;
    5) stop_agent; read -r -p "  [ENTER] Kembali ke console..." ;;
    6) uninstall_clean; read -r -p "  [ENTER] Kembali ke console..." ;;
    0) break ;;
  esac
done
"#
    );

    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        script,
    )
        .into_response()
}

async fn serve_install_ps1(
    State(state): State<AppState>,
    Host(host): Host,
    headers: axum::http::HeaderMap,
    Query(q): Query<InstallScriptQuery>,
) -> Response {
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or("http").trim())
        .filter(|s| *s == "https" || *s == "http")
        .unwrap_or("http");
    let server_url = format!("{scheme}://{host}");
    let default_subnet = state
        .db
        .list_networks()
        .ok()
        .and_then(|nets| nets.first().map(|n| n.cidr.clone()))
        .unwrap_or_else(|| "10.10.10.0/24".to_string());
    let subnet = q
        .subnet
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_subnet);
    let interval = q.interval.unwrap_or(15).clamp(5, 3600);

    let script = format!(
        r#"# ============================================================================
# DiagNode Agent — Interactive PowerShell Installer (PS 5.1 & PS 7 Compatible)
# ============================================================================
$ErrorActionPreference = "Stop"
$ProgressPreference    = "SilentlyContinue"
try {{ [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 }} catch {{}}

$ServerUrl   = "{server_url}"
$Subnet      = "{subnet}"
$Interval    = {interval}
$TaskName    = "DiagNodeAgent"
$DownloadUrl = "$ServerUrl/download/diagnode-agent.exe"

function Test-IsAdmin {{
    try {{
        $id = [Security.Principal.WindowsIdentity]::GetCurrent()
        $p  = New-Object Security.Principal.WindowsPrincipal($id)
        return $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    }} catch {{
        return $false
    }}
}}

$IsAdmin    = Test-IsAdmin
$InstallDir = if ($IsAdmin) {{ "C:\ProgramData\DiagNode" }} else {{ Join-Path $env:LOCALAPPDATA "DiagNode" }}
$TargetExe  = Join-Path $InstallDir "diagnode-agent.exe"

function Download-Agent {{
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Write-Host "  Mengunduh diagnode-agent.exe dari $DownloadUrl ..." -ForegroundColor Cyan
    Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
    Invoke-WebRequest -Uri $DownloadUrl -OutFile $TargetExe -UseBasicParsing
    if (-not (Test-Path $TargetExe) -or ((Get-Item $TargetExe).Length -lt 100000)) {{
        throw "File diagnode-agent.exe yang diunduh tidak valid atau tidak ditemukan di server ($DownloadUrl)."
    }}
    Write-Host "  [OK] Download selesai -> $TargetExe" -ForegroundColor Green
}}

function Install-DiagNodeAgent {{
    Download-Agent
    $ArgsStr  = "--server $ServerUrl --subnet $Subnet --interval $Interval --allow-any-subnet"
    $Action   = New-ScheduledTaskAction -Execute $TargetExe -Argument $ArgsStr -WorkingDirectory $InstallDir
    $Settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -ExecutionTimeLimit (New-TimeSpan -Days 0)

    if ($IsAdmin) {{
        $Trigger   = New-ScheduledTaskTrigger -AtStartup
        $Principal = New-ScheduledTaskPrincipal -UserId "SYSTEM" -LogonType ServiceAccount -RunLevel Highest
        Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Settings $Settings -Principal $Principal -Force | Out-Null
        try {{ Start-ScheduledTask -TaskName $TaskName -ErrorAction Stop }} catch {{}}
    }} else {{
        $Trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
        Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Settings $Settings -Force | Out-Null
        try {{ Start-ScheduledTask -TaskName $TaskName -ErrorAction Stop }} catch {{}}
    }}

    Start-Sleep -Seconds 1
    if (-not (Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue)) {{
        Start-Process -FilePath $TargetExe -ArgumentList $ArgsStr -WorkingDirectory $InstallDir -WindowStyle Hidden
    }}

    Write-Host "`n  [OK] DiagNode Agent terpasang & berjalan aktif di background!" -ForegroundColor Green
    Write-Host "  Mode  : $(if ($IsAdmin) {{ 'Administrator (SYSTEM Startup)' }} else {{ 'User Logon Background' }})" -ForegroundColor Gray
    Write-Host "  Buka Dashboard $ServerUrl -> menu Perangkat PC / Laptop -> klik Adopt." -ForegroundColor Gray
}}

function Test-DiagNodeOnce {{
    if (-not (Test-Path $TargetExe)) {{ Download-Agent }}
    Write-Host "`n  Menjalankan pengecekan & kirim telemetry sekali ke $ServerUrl ...`n" -ForegroundColor Cyan
    & $TargetExe --server $ServerUrl --subnet $Subnet --interval $Interval --allow-any-subnet --once
}}

function Show-AgentStatus {{
    $task = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
    $proc = Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue
    Write-Host "`n  --- Status DiagNode Agent ---" -ForegroundColor Cyan
    Write-Host ("  Binary terpasang : " + (if (Test-Path $TargetExe) {{ "YA ($TargetExe)" }} else {{ "BELUM" }}))
    Write-Host ("  Scheduled Task   : " + (if ($task) {{ $task.State }} else {{ "BELUM TERDAFTAR" }}))
    Write-Host ("  Proses Berjalan  : " + (if ($proc) {{ "AKTIF (PID: $($proc.Id -join ', '))" }} else {{ "TIDAK BERJALAN" }}))
    Write-Host "  Target Server    : $ServerUrl (Subnet: $Subnet, Interval: $Interval dtk)"
}}

function Restart-DiagNodeAgent {{
    Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
    Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
    try {{ Start-ScheduledTask -TaskName $TaskName -ErrorAction Stop }} catch {{}}
    Start-Sleep -Seconds 1
    if (-not (Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue) -and (Test-Path $TargetExe)) {{
        $ArgsStr = "--server $ServerUrl --subnet $Subnet --interval $Interval --allow-any-subnet"
        Start-Process -FilePath $TargetExe -ArgumentList $ArgsStr -WorkingDirectory $InstallDir -WindowStyle Hidden
    }}
    Write-Host "`n  [OK] DiagNode Agent telah di-restart." -ForegroundColor Green
}}

function Stop-DiagNodeAgent {{
    Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
    Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Write-Host "`n  [OK] DiagNode Agent dihentikan sementara." -ForegroundColor Yellow
}}

function Uninstall-DiagNodeAgent {{
    Write-Host "`n  Menghapus DiagNode Agent secara bersih tanpa sisa..." -ForegroundColor Yellow

    # 1. Nonaktifkan, hentikan, dan hapus Scheduled Task (PS + schtasks fallback)
    try {{ Disable-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue | Out-Null }} catch {{}}
    try {{ Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue | Out-Null }} catch {{}}
    try {{ Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue }} catch {{}}
    cmd /c "schtasks /End /TN `"$TaskName`" >nul 2>&1"
    cmd /c "schtasks /Delete /TN `"$TaskName`" /F >nul 2>&1"

    # 2. Hentikan Windows Service jika pernah terdaftar
    $svc = Get-Service -Name $TaskName -ErrorAction SilentlyContinue
    if ($svc) {{
        Stop-Service -Name $TaskName -Force -ErrorAction SilentlyContinue
        cmd /c "sc.exe delete `"$TaskName`" >nul 2>&1"
    }}

    # 3. Paksa hentikan seluruh proses diagnode-agent dan tunggu benar-benar tertutup
    for ($i = 0; $i -lt 6; $i++) {{
        Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        cmd /c "taskkill /F /IM diagnode-agent.exe /T >nul 2>&1"
        if (-not (Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue)) {{ break }}
        Start-Sleep -Milliseconds 500
    }}

    # 4. Hapus seluruh folder instalasi (ProgramData & LocalAppData) dengan retry
    $AllDirs = @("C:\ProgramData\DiagNode", (Join-Path $env:LOCALAPPDATA "DiagNode")) | Select-Object -Unique
    foreach ($dir in $AllDirs) {{
        if (Test-Path $dir) {{
            for ($r = 0; $r -lt 6; $r++) {{
                Remove-Item -Path $dir -Recurse -Force -ErrorAction SilentlyContinue
                if (-not (Test-Path $dir)) {{ break }}
                Start-Sleep -Milliseconds 500
            }}
        }}
    }}

    # 5. Bersihkan Registry Run / Startup shortcut & blok DiagNode Shield di hosts jika ada
    Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name $TaskName -ErrorAction SilentlyContinue
    Remove-ItemProperty -Path "HKLM:\Software\Microsoft\Windows\CurrentVersion\Run" -Name $TaskName -ErrorAction SilentlyContinue
    try {{
        $hostsFile = "$env:SystemRoot\System32\drivers\etc\hosts"
        if (Test-Path $hostsFile) {{
            $rawHosts = Get-Content -Path $hostsFile -Raw -ErrorAction SilentlyContinue
            if ($rawHosts -and $rawHosts -match "BEGIN DIAGNODE SHIELD") {{
                $cleaned = [regex]::Replace($rawHosts, "(?s)\r?\n?# === BEGIN DIAGNODE SHIELD ===.*?# === END DIAGNODE SHIELD ===\r?\n?", "")
                Set-Content -Path $hostsFile -Value $cleaned -Encoding ASCII -Force -ErrorAction SilentlyContinue
                cmd /c "ipconfig /flushdns >nul 2>&1"
            }}
        }}
    }} catch {{}}

    # 6. Verifikasi hasil uninstall
    $taskLeft = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
    $procLeft = Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue
    $dirLeft  = $AllDirs | Where-Object {{ Test-Path $_ }}

    Write-Host "`n  --- Verifikasi Uninstall Bersih ---" -ForegroundColor Cyan
    Write-Host ("  Scheduled Task : " + (if ($taskLeft) {{ "MASIH ADA" }} else {{ "HILANG / BERSIH" }}))
    Write-Host ("  Proses Aktif   : " + (if ($procLeft) {{ "MASIH ADA" }} else {{ "HILANG / BERSIH" }}))
    Write-Host ("  Folder & File  : " + (if ($dirLeft)  {{ "MASIH ADA ($($dirLeft -join ', '))" }} else {{ "HILANG / BERSIH" }}))

    if (-not $taskLeft -and -not $procLeft -and -not $dirLeft) {{
        Write-Host "`n  [OK] DiagNode Agent berhasil di-uninstall bersih tak tersisa!" -ForegroundColor Green
    }} else {{
        Write-Host "`n  [PERINGATAN] Sebagian komponen butuh hak Administrator untuk dihapus. Jalankan PowerShell as Administrator lalu pilih [5]." -ForegroundColor Red
    }}
}}

while ($true) {{
    Clear-Host
    $privLbl = if ($IsAdmin) {{ "ADMINISTRATOR" }} else {{ "STANDARD_USER" }}
    $procNow = Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue
    $runLbl  = if ($procNow) {{ "ONLINE (PID:$($procNow[0].Id))" }} else {{ "OFFLINE" }}
    Write-Host ""
    Write-Host "  +======================================================================+" -ForegroundColor DarkCyan
    Write-Host "  |   ____  ___    _    ____ _   _  ___  ____  _____    ____ _     ___   |" -ForegroundColor Cyan
    Write-Host "  |  |  _ \|_ _|  / \  / ___| \ | |/ _ \|  _ \| ____|  / ___| |   |_ _|  |" -ForegroundColor Cyan
    Write-Host "  |  | | | || |  / _ \| |  _|  \| | | | | | | |  _|   | |   | |    | |   |" -ForegroundColor Cyan
    Write-Host "  |  | |_| || | / ___ \ |_| | |\  | |_| | |_| | |___  | |___| |___ | |   |" -ForegroundColor Cyan
    Write-Host "  |  |____/|___/_/   \_\____|_| \_|\___/|____/|_____|  \____|_____|___|  |" -ForegroundColor Cyan
    Write-Host "  |                                                                      |" -ForegroundColor DarkCyan
    Write-Host "  |  [SYS::AGENT_MANAGER v2.0]   //   Copyright (c) @rezkybangga         |" -ForegroundColor Green
    Write-Host "  +======================================================================+" -ForegroundColor DarkCyan
    Write-Host "  |  HOST   : " -NoNewline -ForegroundColor DarkGray; Write-Host ("$($env:COMPUTERNAME)".PadRight(23)) -NoNewline -ForegroundColor White; Write-Host " |  PRIV   : " -NoNewline -ForegroundColor DarkGray; Write-Host $privLbl -ForegroundColor Yellow
    Write-Host "  |  AGENT  : " -NoNewline -ForegroundColor DarkGray; Write-Host ($runLbl.PadRight(23)) -NoNewline -ForegroundColor $(if ($procNow) {{ "Green" }} else {{ "Red" }}); Write-Host " |  SUBNET : " -NoNewline -ForegroundColor DarkGray; Write-Host $Subnet -ForegroundColor Cyan
    Write-Host "  |  SERVER : " -NoNewline -ForegroundColor DarkGray; Write-Host $ServerUrl -ForegroundColor Gray
    Write-Host "  +----------------------------------------------------------------------+" -ForegroundColor DarkGray
    Write-Host "  |  > [1] " -NoNewline -ForegroundColor Green; Write-Host "./install --daemon" -NoNewline -ForegroundColor Green; Write-Host "     :: Install & Jalankan Background" -ForegroundColor White
    Write-Host "  |  > [2] " -NoNewline -ForegroundColor Cyan; Write-Host "./agent   --once" -NoNewline -ForegroundColor Cyan; Write-Host "       :: Tes Koneksi & Kirim Telemetry" -ForegroundColor White
    Write-Host "  |  > [3] " -NoNewline -ForegroundColor Yellow; Write-Host "./status  --inspect" -NoNewline -ForegroundColor Yellow; Write-Host "    :: Cek Status Task, PID & Shield" -ForegroundColor White
    Write-Host "  |  > [4] " -NoNewline -ForegroundColor White; Write-Host "./service --restart" -NoNewline -ForegroundColor White; Write-Host "    :: Restart Background Agent" -ForegroundColor Gray
    Write-Host "  |  > [5] " -NoNewline -ForegroundColor DarkYellow; Write-Host "./service --stop" -NoNewline -ForegroundColor DarkYellow; Write-Host "       :: Hentikan Agent Sementara" -ForegroundColor Gray
    Write-Host "  |  > [6] " -NoNewline -ForegroundColor Red; Write-Host "./purge   --clean-all" -NoNewline -ForegroundColor Red; Write-Host "  :: Uninstall Bersih Tak Tersisa" -ForegroundColor Red
    Write-Host "  |                                                                      |" -ForegroundColor DarkGray
    Write-Host "  |  > [0] " -NoNewline -ForegroundColor DarkGray; Write-Host "exit 0" -NoNewline -ForegroundColor DarkGray; Write-Host "                 :: Keluar dari Console" -ForegroundColor DarkGray
    Write-Host "  +----------------------------------------------------------------------+" -ForegroundColor DarkGray
    Write-Host "  |  Copyright (c) 2026 @rezkybangga — DiagNode Telemetry & Shield       |" -ForegroundColor Magenta
    Write-Host "  +======================================================================+" -ForegroundColor DarkCyan
    Write-Host ""
    Write-Host "  root@diagnode" -NoNewline -ForegroundColor Green
    Write-Host ":" -NoNewline -ForegroundColor White
    Write-Host "~/agent" -NoNewline -ForegroundColor Cyan
    Write-Host "$ " -NoNewline -ForegroundColor White
    $choice = Read-Host "pilih [1-6,0]"
    switch ($choice.Trim()) {{
        "1" {{ try {{ Install-DiagNodeAgent }} catch {{ Write-Host "  [ERROR] $_" -ForegroundColor Red }}; Read-Host "`n  [ENTER] Kembali ke console" | Out-Null }}
        "2" {{ try {{ Test-DiagNodeOnce }} catch {{ Write-Host "  [ERROR] $_" -ForegroundColor Red }}; Read-Host "`n  [ENTER] Kembali ke console" | Out-Null }}
        "3" {{ Show-AgentStatus; Read-Host "`n  [ENTER] Kembali ke console" | Out-Null }}
        "4" {{ Restart-DiagNodeAgent; Read-Host "`n  [ENTER] Kembali ke console" | Out-Null }}
        "5" {{ Stop-DiagNodeAgent; Read-Host "`n  [ENTER] Kembali ke console" | Out-Null }}
        "6" {{ Uninstall-DiagNodeAgent; Read-Host "`n  [ENTER] Kembali ke console" | Out-Null }}
        "0" {{ break }}
    }}
}}
"#
    );

    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        script,
    )
        .into_response()
}

async fn api_login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Response {
    match state.db.authenticate(&req.username, &req.password) {
        Ok(res) => Json(res).into_response(),
        Err(msg) => err_response(StatusCode::UNAUTHORIZED, msg),
    }
}

#[derive(Deserialize)]
struct AvatarQuery {
    username: Option<String>,
}

async fn api_user_avatar(
    State(state): State<AppState>,
    Query(q): Query<AvatarQuery>,
) -> Response {
    let uname = q.username.unwrap_or_default().trim().to_ascii_lowercase();
    if uname.is_empty() {
        return Json(serde_json::json!({ "avatar_url": "", "full_name": "" })).into_response();
    }
    if let Ok(users) = state.db.list_users() {
        if let Some(u) = users
            .into_iter()
            .find(|u| u.active && u.username.eq_ignore_ascii_case(&uname))
        {
            return Json(serde_json::json!({
                "avatar_url": u.avatar_url,
                "full_name": u.full_name
            }))
            .into_response();
        }
    }
    Json(serde_json::json!({ "avatar_url": "", "full_name": "" })).into_response()
}

async fn api_logout(State(state): State<AppState>, auth: AuthUser) -> impl IntoResponse {
    state.db.logout(&auth.token);
    Json(serde_json::json!({ "logged_out": true }))
}

async fn api_me(auth: AuthUser) -> impl IntoResponse {
    Json(auth.user)
}

// -------------------- User Management (Admin & Teknisi Self-Password) --------------------

async fn api_list_users(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> Response {
    match state.db.list_users() {
        Ok(users) => Json(users).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_create_user(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(req): Json<CreateUserRequest>,
) -> Response {
    match state.db.create_user(&req) {
        Ok(user) => (StatusCode::CREATED, Json(user)).into_response(),
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_update_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(mut req): Json<UpdateUserRequest>,
) -> Response {
    // Role-based access control:
    // - Admin: can update any user (name, role, active, password, avatar)
    // - Teknisi: can ONLY update their own account (password, name, avatar), never role/active or other users
    if auth.user.role != UserRole::Admin {
        if auth.user.role == UserRole::Teknisi {
            if auth.user.id != id {
                return err_response(
                    StatusCode::FORBIDDEN,
                    "Akses ditolak: Teknisi hanya dapat mengubah password akunnya sendiri.",
                );
            }
            req.role = None;
            req.active = None;
        } else {
            return err_response(
                StatusCode::FORBIDDEN,
                "Akses ditolak: selain level Admin tidak diperbolehkan mengubah password user.",
            );
        }
    }

    match state.db.update_user(&id, &req) {
        Ok(user) => Json(user).into_response(),
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_delete_user(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<String>,
) -> Response {
    match state.db.delete_user(&id, &admin.id) {
        Ok(()) => Json(serde_json::json!({ "deleted": true })).into_response(),
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

// -------------------- Monitoring & Device Handlers --------------------

async fn api_stats(State(state): State<AppState>, _auth: AuthUser) -> Response {
    let (cpu_pct, ram_pct) = {
        let mut sys = state.sys_info.lock().unwrap();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        let cpu = (sys.global_cpu_usage() * 10.0).round() / 10.0;
        let tot = sys.total_memory() as f64;
        let used = sys.used_memory() as f64;
        let ram = if tot > 0.0 {
            ((used / tot) * 1000.0).round() as f32 / 10.0
        } else {
            0.0
        };
        (cpu, ram)
    };

    match state.db.compute_stats() {
        Ok(mut stats) => {
            stats.server_cpu_pct = cpu_pct;
            stats.server_ram_pct = ram_pct;
            Json(stats).into_response()
        }
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_list_devices(State(state): State<AppState>, _auth: AuthUser) -> Response {
    match state.db.list_devices() {
        Ok(devices) => Json(devices).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_register_device(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<RegisterDeviceRequest>,
) -> Response {
    match state.db.register_device(&req) {
        Ok(device) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "device_registered", "mac": device.mac_address })
                    .to_string(),
            );
            (StatusCode::CREATED, Json(device)).into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_get_device(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
) -> Response {
    match state.db.get_device_by_mac(&mac) {
        Ok(Some(device)) => Json(device).into_response(),
        Ok(None) => err_response(StatusCode::NOT_FOUND, "Perangkat tidak ditemukan"),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_update_device(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
    Json(req): Json<UpdateDeviceRequest>,
) -> Response {
    match state.db.update_device(&mac, &req) {
        Ok(device) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "device_updated", "mac": device.mac_address })
                    .to_string(),
            );
            Json(device).into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_delete_device(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(mac): Path<String>,
) -> Response {
    match state.db.delete_device(&mac) {
        Ok(0) => err_response(StatusCode::NOT_FOUND, "Perangkat tidak ditemukan"),
        Ok(_) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "device_deleted", "mac": mac }).to_string(),
            );
            Json(serde_json::json!({ "deleted": true })).into_response()
        }
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_device_history(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
    Query(q): Query<HistoryQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(30).clamp(1, 200);
    match state.db.get_device_history(&mac, limit) {
        Ok(points) => Json(points).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_global_logs(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(q): Query<HistoryQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(200).clamp(1, 500);
    match state.db.list_global_logs(limit) {
        Ok(logs) => Json(logs).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_bulk_adopt_devices(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<BulkAdoptRequest>,
) -> Response {
    match state.db.bulk_adopt_devices(&req) {
        Ok(adopted) => {
            // Trigger immediate probe for each adopted infra device in background
            for dev in adopted.clone() {
                let db_c = state.db.clone();
                let tx_c = state.events_tx.clone();
                tokio::spawn(async move {
                    if dev.device_type.is_network_infra() {
                        let _ = probe_single_infra_device(&db_c, &tx_c, &dev).await;
                    }
                });
            }
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "bulk_adopted", "count": adopted.len() }).to_string(),
            );
            Json(serde_json::json!({
                "adopted_count": adopted.len(),
                "devices": adopted
            }))
            .into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_scan_network(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(req): Json<ScanNetworkRequest>,
) -> Response {
    let Ok(parsed) = req.cidr.trim().parse::<ipnet::Ipv4Net>() else {
        return err_response(
            StatusCode::BAD_REQUEST,
            "Format blok IP CIDR tidak valid (contoh: 10.10.10.0/24 atau 10.10.10.1/24)",
        );
    };
    let net = parsed.trunc();
    if net.prefix_len() < 23 {
        return err_response(
            StatusCode::BAD_REQUEST,
            "Blok subnet terlalu besar. Gunakan maksimal /23 atau /24 (maks 254–510 host).",
        );
    }

    let existing_devices = state.db.list_devices().unwrap_or_default();
    let existing_ips: std::collections::HashSet<String> = existing_devices
        .iter()
        .map(|d| d.static_ip.clone())
        .collect();
    let existing_macs: std::collections::HashSet<String> = existing_devices
        .iter()
        .map(|d| d.mac_address.clone())
        .collect();

    let mode = req.probe_mode.to_ascii_lowercase();
    let community = if req.snmp_community.trim().is_empty() {
        "public".to_string()
    } else {
        req.snmp_community.trim().to_string()
    };

    let hosts: Vec<std::net::Ipv4Addr> = net.hosts().take(254).collect();
    let sem = Arc::new(tokio::sync::Semaphore::new(48));
    let mut handles = Vec::with_capacity(hosts.len());

    for ipv4 in hosts {
        let sem_c = sem.clone();
        let mode_c = mode.clone();
        let comm_c = community.clone();
        handles.push(tokio::spawn(async move {
            let _permit = sem_c.acquire_owned().await.ok()?;
            let ip_str = ipv4.to_string();
            let ip_addr = std::net::IpAddr::V4(ipv4);
            tokio::task::spawn_blocking(move || {
                let p = run_single_icmp_ping(&ip_str);
                let mut open_ports = Vec::new();
                let mut snmp_descr = String::new();
                let mut snmp_ok = false;

                if p.reachable || mode_c == "snmp" || mode_c == "ping_snmp" {
                    if mode_c == "snmp" || mode_c == "ping_snmp" || p.reachable {
                        let (ok, _ms, descr) = run_snmp_v2c_probe_with_descr(ip_addr, &comm_c);
                        snmp_ok = ok;
                        snmp_descr = descr;
                    }
                    if p.reachable || snmp_ok {
                        for port in [22u16, 80, 443, 8291, 8080, 8443] {
                            let addr = std::net::SocketAddr::new(ip_addr, port);
                            if std::net::TcpStream::connect_timeout(
                                &addr,
                                Duration::from_millis(250),
                            )
                            .is_ok()
                            {
                                open_ports.push(port);
                            }
                        }
                    }
                }

                if p.reachable || snmp_ok || !open_ports.is_empty() {
                    Some((ipv4, p.latency_ms, open_ports, snmp_descr))
                } else {
                    None
                }
            })
            .await
            .ok()
            .flatten()
        }));
    }

    let mut found_raw = Vec::new();
    for h in handles {
        if let Ok(Some(item)) = h.await {
            found_raw.push(item);
        }
    }

    // Read local ARP table once after pinging so MAC addresses are populated
    let arp_map = tokio::task::spawn_blocking(read_arp_table)
        .await
        .unwrap_or_default();

    let mut scanned = Vec::new();
    for (ipv4, latency_ms, open_ports, snmp_descr) in found_raw {
        let ip_str = ipv4.to_string();
        let octs = ipv4.octets();
        let mac = arp_map.get(&ip_str).cloned().unwrap_or_else(|| {
            format!(
                "02:DA:{:02X}:{:02X}:{:02X}:{:02X}",
                octs[0], octs[1], octs[2], octs[3]
            )
        });
        let (vendor, model) = detect_vendor_model(&mac, &open_ports, &snmp_descr);
        let already = existing_ips.contains(&ip_str) || existing_macs.contains(&mac);
        scanned.push(ScannedHost {
            ip: ip_str,
            mac_address: mac,
            latency_ms,
            open_ports,
            snmp_sys_descr: snmp_descr,
            detected_vendor: vendor,
            detected_model: model,
            already_registered: already,
        });
    }

    scanned.sort_by(|a, b| {
        let pa = a.ip.parse::<std::net::Ipv4Addr>().ok();
        let pb = b.ip.parse::<std::net::Ipv4Addr>().ok();
        pa.cmp(&pb)
    });

    Json(serde_json::json!({
        "cidr": net.to_string(),
        "found_count": scanned.len(),
        "hosts": scanned
    }))
    .into_response()
}

fn read_arp_table() -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    // Linux: /proc/net/arp
    if let Ok(content) = std::fs::read_to_string("/proc/net/arp") {
        for line in content.lines().skip(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 {
                let ip = cols[0].trim();
                let mac = diagnode_shared::normalize_mac(cols[3]);
                if mac.len() == 17 && mac != "00:00:00:00:00:00" {
                    map.insert(ip.to_string(), mac);
                }
            }
        }
    }
    // Windows fallback: arp -a
    #[cfg(target_os = "windows")]
    if map.is_empty() {
        if let Ok(out) = std::process::Command::new("arp").arg("-a").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 2 && cols[0].parse::<std::net::Ipv4Addr>().is_ok() {
                    let mac = diagnode_shared::normalize_mac(cols[1]);
                    if mac.len() == 17 && mac != "FF:FF:FF:FF:FF:FF" && mac != "00:00:00:00:00:00" {
                        map.insert(cols[0].to_string(), mac);
                    }
                }
            }
        }
    }
    map
}

fn detect_vendor_model(mac: &str, open_ports: &[u16], snmp_descr: &str) -> (String, String) {
    let d_low = snmp_descr.to_lowercase();
    if !snmp_descr.is_empty() {
        if d_low.contains("ubnt") || d_low.contains("unifi") || d_low.contains("uap") || d_low.contains("u6") {
            return ("Ubiquiti UniFi".to_string(), snmp_descr.chars().take(48).collect());
        }
        if d_low.contains("mikrotik") || d_low.contains("routeros") {
            return ("MikroTik".to_string(), snmp_descr.chars().take(48).collect());
        }
        if d_low.contains("linksys") {
            return ("Linksys".to_string(), snmp_descr.chars().take(48).collect());
        }
        if d_low.contains("cisco") {
            return ("Cisco".to_string(), snmp_descr.chars().take(48).collect());
        }
        if d_low.contains("tp-link") || d_low.contains("omada") {
            return ("TP-Link".to_string(), snmp_descr.chars().take(48).collect());
        }
        if d_low.contains("ruijie") || d_low.contains("reyee") {
            return ("Ruijie".to_string(), snmp_descr.chars().take(48).collect());
        }
        return ("SNMP Device".to_string(), snmp_descr.chars().take(48).collect());
    }

    let oui = mac.get(0..8).unwrap_or("");
    if matches!(oui, "FC:EC:DA" | "78:8A:20" | "F0:9F:C2" | "68:D7:9A" | "D0:21:F9" | "74:AC:B9" | "24:5A:4C" | "E0:63:DA" | "B4:FB:E4") {
        return ("Ubiquiti UniFi".to_string(), "UniFi Access Point".to_string());
    }
    if open_ports.contains(&8291) || matches!(oui, "48:8F:5A" | "D4:CA:6D" | "CC:2D:E0" | "74:4D:28" | "E4:8D:8C" | "6C:3B:6B" | "B8:69:F4") {
        return ("MikroTik".to_string(), "MikroTik RouterOS".to_string());
    }
    if matches!(oui, "D8:EC:5E" | "C0:56:27" | "58:EF:68") {
        return ("Linksys".to_string(), "Linksys Managed Switch".to_string());
    }
    if matches!(oui, "50:C7:BF" | "C0:25:E9" | "B0:BE:76" | "98:DA:C4") {
        return ("TP-Link".to_string(), "TP-Link Network Device".to_string());
    }
    if open_ports.contains(&8443) {
        return ("Ubiquiti UniFi".to_string(), "UniFi Device".to_string());
    }
    ("Network Device".to_string(), "Auto-Detected Host".to_string())
}

async fn api_device_logs(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
    Query(q): Query<HistoryQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(60).clamp(1, 150);
    match state.db.get_device_logs(&mac, limit) {
        Ok(logs) => Json(logs).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_device_ping(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
) -> Response {
    let device = match state.db.get_device_by_mac(&mac) {
        Ok(Some(d)) => d,
        Ok(None) => return err_response(StatusCode::NOT_FOUND, "Perangkat tidak ditemukan"),
        Err(e) => return err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let target_ip_str = device
        .last_reported_ip
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&device.static_ip)
        .trim()
        .to_string();

    // Strict IP validation to prevent any command injection
    let Ok(valid_ip) = target_ip_str.parse::<std::net::IpAddr>() else {
        return err_response(StatusCode::BAD_REQUEST, "Alamat IP perangkat tidak valid");
    };
    let ip_arg = valid_ip.to_string();

    let ping_res = tokio::task::spawn_blocking(move || run_single_icmp_ping(&ip_arg))
        .await
        .unwrap_or_else(|_| PingResult {
            ip: target_ip_str.clone(),
            reachable: false,
            latency_ms: None,
            ttl: None,
            output_line: "Ping task error".to_string(),
            timestamp: chrono::Utc::now(),
        });

    let level = if ping_res.reachable { "INFO" } else { "WARN" };
    let msg = if ping_res.reachable {
        format!(
            "PING {} -> Reply OK (latency {} ms, TTL={})",
            ping_res.ip,
            ping_res
                .latency_ms
                .map(|v| format!("{v:.1}"))
                .unwrap_or_else(|| "<1".to_string()),
            ping_res.ttl.map(|t| t.to_string()).unwrap_or_else(|| "-".to_string())
        )
    } else {
        format!("PING {} -> Request Timed Out / Unreachable", ping_res.ip)
    };
    let _ = state.db.append_device_log(&device.mac_address, level, "PING", &msg);

    Json(ping_res).into_response()
}

fn run_single_icmp_ping(ip: &str) -> PingResult {
    let now = chrono::Utc::now();
    #[cfg(target_os = "windows")]
    let output = std::process::Command::new("ping")
        .args(["-n", "1", "-w", "1000", ip])
        .output();

    #[cfg(not(target_os = "windows"))]
    let output = std::process::Command::new("ping")
        .args(["-c", "1", "-W", "1", ip])
        .output();

    let Ok(out) = output else {
        return PingResult {
            ip: ip.to_string(),
            reachable: false,
            latency_ms: None,
            ttl: None,
            output_line: "Gagal menjalankan utilitas ping".to_string(),
            timestamp: now,
        };
    };

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let lower = stdout.to_lowercase();
    let reachable = out.status.success() && (lower.contains("ttl=") || lower.contains("bytes from"));

    let mut latency_ms: Option<f32> = None;
    let mut ttl: Option<u32> = None;
    let mut best_line = String::new();

    for line in stdout.lines() {
        let l = line.trim();
        let ll = l.to_lowercase();
        if ll.contains("ttl=") || ll.contains("timed out") || ll.contains("unreachable") {
            best_line = l.to_string();
        }
        if let Some(pos) = ll.find("time=") {
            let after = &ll[pos + 5..];
            let num: String = after
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(v) = num.parse::<f32>() {
                latency_ms = Some(v);
            }
        } else if ll.contains("time<1ms") {
            latency_ms = Some(0.5);
        }
        if let Some(pos) = ll.find("ttl=") {
            let after = &ll[pos + 4..];
            let num: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = num.parse::<u32>() {
                ttl = Some(v);
            }
        }
    }

    if best_line.is_empty() {
        best_line = if reachable {
            format!("Reply from {ip}")
        } else {
            format!("Request timed out for {ip}")
        };
    }

    PingResult {
        ip: ip.to_string(),
        reachable,
        latency_ms,
        ttl,
        output_line: best_line,
        timestamp: now,
    }
}

async fn api_ingest_telemetry(
    State(state): State<AppState>,
    Json(payload): Json<TelemetryPayload>,
) -> Response {
    match state.db.ingest_telemetry(payload) {
        Ok((device, health)) => {
            let shield = state.db.build_and_consume_agent_shield(&device.mac_address);
            let recovery_task = state.db.consume_agent_recovery_task(&device.mac_address);
            let _ = state.events_tx.send(
                serde_json::json!({
                    "type": "telemetry",
                    "mac": device.mac_address,
                    "score": health.score,
                    "category": health.category
                })
                .to_string(),
            );
            Json(serde_json::json!({
                "status": "accepted",
                "mac_address": device.mac_address,
                "expected_static_ip": device.static_ip,
                "ip_mismatch": device.ip_mismatch,
                "in_allowed_subnet": device.in_allowed_subnet,
                "overall_health": health,
                "shield": shield,
                "recovery_task": recovery_task
            }))
            .into_response()
        }
        Err(msg) => err_response(StatusCode::FORBIDDEN, msg),
    }
}

// -------------------- DiagNode Shield Handlers --------------------

async fn api_get_shield_config(State(state): State<AppState>, _auth: AuthUser) -> Response {
    match state.db.get_shield_config() {
        Ok(cfg) => Json(cfg).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_update_shield_config(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(req): Json<UpdateShieldConfigRequest>,
) -> Response {
    match state.db.update_shield_config(&req) {
        Ok(cfg) => Json(cfg).into_response(),
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_set_device_shield(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
    Json(req): Json<DeviceShieldRequest>,
) -> Response {
    match state.db.set_device_shield(&mac, &req) {
        Ok(device) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "shield_updated", "mac": device.mac_address }).to_string(),
            );
            Json(device).into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_shield_apply_all(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(req): Json<DeviceShieldRequest>,
) -> Response {
    match state.db.apply_shield_all_pcs(&req) {
        Ok(count) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "shield_mass_updated", "count": count }).to_string(),
            );
            Json(serde_json::json!({ "updated": count })).into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_request_device_scan(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
) -> Response {
    match state.db.request_device_scan(&mac) {
        Ok(device) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "scan_requested", "mac": device.mac_address }).to_string(),
            );
            Json(device).into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_trigger_device_recovery(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
    Json(task): Json<AgentRecoveryTask>,
) -> Response {
    match state.db.request_device_recovery(&mac, &task) {
        Ok(device) => {
            let _ = state.events_tx.send(
                serde_json::json!({
                    "type": "recovery_requested",
                    "mac": device.mac_address,
                    "action": task.action
                })
                .to_string(),
            );
            Json(device).into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_adopt_device(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
    Json(req): Json<AdoptDeviceRequest>,
) -> Response {
    match state.db.adopt_device(&mac, &req) {
        Ok(device) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "device_adopted", "mac": device.mac_address })
                    .to_string(),
            );
            Json(device).into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_forget_device(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
) -> Response {
    match state.db.forget_device(&mac) {
        Ok(0) => err_response(StatusCode::NOT_FOUND, "Perangkat tidak ditemukan"),
        Ok(_) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "device_forgotten", "mac": mac }).to_string(),
            );
            Json(serde_json::json!({ "forgotten": true, "mac": mac })).into_response()
        }
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_list_sites(State(state): State<AppState>, _auth: AuthUser) -> Response {
    match state.db.list_sites() {
        Ok(sites) => Json(sites).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_add_site(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(req): Json<CreateSiteGroupRequest>,
) -> Response {
    match state.db.add_site(&req) {
        Ok(site) => (StatusCode::CREATED, Json(site)).into_response(),
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_delete_site(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<i64>,
) -> Response {
    match state.db.delete_site(id) {
        Ok(0) => err_response(StatusCode::NOT_FOUND, "Site / Group tidak ditemukan"),
        Ok(_) => Json(serde_json::json!({ "deleted": true })).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_set_down_note(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
    Json(req): Json<DownMuteNoteRequest>,
) -> Response {
    match state.db.set_down_mute_note(&mac, &req.note) {
        Ok(device) => {
            let _ = state.events_tx.send(
                serde_json::json!({ "type": "down_note_updated", "mac": device.mac_address })
                    .to_string(),
            );
            Json(device).into_response()
        }
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_probe_infra_device(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
) -> Response {
    let device = match state.db.get_device_by_mac(&mac) {
        Ok(Some(d)) => d,
        Ok(None) => return err_response(StatusCode::NOT_FOUND, "Perangkat tidak ditemukan"),
        Err(e) => return err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    match probe_single_infra_device(&state.db, &state.events_tx, &device).await {
        Ok(updated) => Json(updated).into_response(),
        Err(msg) => err_response(StatusCode::BAD_REQUEST, msg),
    }
}

async fn api_reboot_device(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(mac): Path<String>,
    Json(req): Json<RebootDeviceRequest>,
) -> Response {
    let device = match state.db.get_device_by_mac(&mac) {
        Ok(Some(d)) => d,
        Ok(None) => return err_response(StatusCode::NOT_FOUND, "Perangkat tidak ditemukan"),
        Err(e) => return err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let target_ip_str = device
        .last_reported_ip
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&device.static_ip)
        .trim()
        .to_string();

    let Ok(valid_ip) = target_ip_str.parse::<std::net::IpAddr>() else {
        return err_response(StatusCode::BAD_REQUEST, "Alamat IP perangkat tidak valid");
    };

    let ssh_user = req
        .ssh_username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(device.ssh_username.trim())
        .to_string();
    let ssh_pass = req
        .ssh_password
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&device.ssh_password)
        .to_string();

    if ssh_user.is_empty() || ssh_pass.is_empty() {
        return err_response(
            StatusCode::BAD_REQUEST,
            "Username dan Password SSH belum diatur. Silakan isi skema SSH terlebih dahulu.",
        );
    }

    // Validate SSH username to avoid shell injection
    if !ssh_user
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return err_response(
            StatusCode::BAD_REQUEST,
            "Username SSH hanya boleh berisi huruf, angka, titik, garis bawah, atau strip.",
        );
    }

    if req.save_credentials
        || req.auto_reboot_enabled.is_some()
        || req.auto_reboot_interval_days.is_some()
        || req.auto_reboot_time.is_some()
    {
        let upd = UpdateDeviceRequest {
            static_ip: None,
            operator_name: None,
            department: None,
            location: None,
            device_type: None,
            network_block: None,
            notes: None,
            probe_mode: None,
            snmp_community: None,
            device_model: None,
            ssh_username: if req.save_credentials { Some(ssh_user.clone()) } else { None },
            ssh_password: if req.save_credentials { Some(ssh_pass.clone()) } else { None },
            auto_reboot_enabled: req.auto_reboot_enabled,
            auto_reboot_interval_days: req.auto_reboot_interval_days,
            auto_reboot_time: req.auto_reboot_time.clone(),
        };
        let _ = state.db.update_device(&device.mac_address, &upd);
    }

    let ip_str = valid_ip.to_string();
    let user_c = ssh_user.clone();
    let pass_c = ssh_pass.clone();
    let res = tokio::task::spawn_blocking(move || execute_ssh_reboot(&ip_str, &user_c, &pass_c))
        .await
        .unwrap_or_else(|e| Err(format!("SSH task error: {e}")));

    match res {
        Ok(out) => {
            let _ = state.db.mark_auto_rebooted(&device.mac_address);
            let _ = state.db.append_device_log(
                &device.mac_address,
                "INFO",
                "SSH",
                &format!(
                    "Perintah SSH 'reboot' berhasil dikirim ke {}@{} oleh {}",
                    ssh_user, valid_ip, auth.user.username
                ),
            );
            let _ = state.events_tx.send(
                serde_json::json!({
                    "type": "device_rebooted",
                    "mac": device.mac_address,
                    "ip": valid_ip.to_string()
                })
                .to_string(),
            );
            Json(serde_json::json!({
                "ok": true,
                "message": format!("Perintah SSH 'reboot' berhasil dikirim ke {} ({})", device.operator_name, valid_ip),
                "output": out
            }))
            .into_response()
        }
        Err(err) => {
            let _ = state.db.append_device_log(
                &device.mac_address,
                "ERROR",
                "SSH",
                &format!("Gagal SSH reboot ke {}@{}: {}", ssh_user, valid_ip, err),
            );
            err_response(StatusCode::BAD_GATEWAY, format!("Gagal SSH Reboot: {err}"))
        }
    }
}

fn execute_ssh_reboot(ip: &str, username: &str, password: &str) -> Result<String, String> {
    let target = format!("{username}@{ip}");

    // 1. Linux/Docker preferred: sshpass + ssh (with UniFi-compatible legacy & modern algorithms)
    #[cfg(not(target_os = "windows"))]
    {
        let ssh_opts_legacy = [
            "-o", "StrictHostKeyChecking=no",
            "-o", "UserKnownHostsFile=/dev/null",
            "-o", "ConnectTimeout=10",
            "-o", "HostKeyAlgorithms=+ssh-rsa",
            "-o", "PubkeyAcceptedAlgorithms=+ssh-rsa",
            "-o", "KexAlgorithms=+diffie-hellman-group1-sha1,diffie-hellman-group14-sha1",
        ];
        if let Ok(out) = std::process::Command::new("sshpass")
            .arg("-e")
            .arg("ssh")
            .args(&ssh_opts_legacy)
            .arg(&target)
            .arg("reboot")
            .env("SSHPASS", password)
            .output()
        {
            let combined = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            // Note: UniFi reboot often drops the SSH connection immediately (exit code 255 / closed by remote host)
            if out.status.success() || combined.to_lowercase().contains("closed by remote host") {
                return Ok(combined.trim().to_string());
            }
            // Retry without legacy options in case remote or ssh rejects one of them
            if let Ok(out2) = std::process::Command::new("sshpass")
                .arg("-e")
                .arg("ssh")
                .args([
                    "-o", "StrictHostKeyChecking=no",
                    "-o", "UserKnownHostsFile=/dev/null",
                    "-o", "ConnectTimeout=10",
                ])
                .arg(&target)
                .arg("reboot")
                .env("SSHPASS", password)
                .output()
            {
                let combined2 = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out2.stdout),
                    String::from_utf8_lossy(&out2.stderr)
                );
                if out2.status.success() || combined2.to_lowercase().contains("closed by remote host") {
                    return Ok(combined2.trim().to_string());
                }
                return Err(combined2.trim().to_string());
            }
            return Err(combined.trim().to_string());
        }
        return Err("Utilitas 'sshpass' belum terpasang di server Linux/Docker.".to_string());
    }

    // 2. Windows: try plink.exe (PuTTY) first, then OpenSSH with SSH_ASKPASS
    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        use std::process::Stdio;

        if let Ok(mut child) = std::process::Command::new("plink")
            .args(["-ssh", "-pw", password, "-batch", &target, "reboot"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(b"y\n");
            }
            if let Ok(out) = child.wait_with_output() {
                let combined = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                if out.status.success() || combined.to_lowercase().contains("closed by remote host") {
                    return Ok(combined.trim().to_string());
                }
                // If host key is not cached yet, retry accepting host key via stdin (without -batch)
                if combined.to_lowercase().contains("host key is not cached")
                    || combined.to_lowercase().contains("store key in cache")
                {
                    if let Ok(mut child2) = std::process::Command::new("plink")
                        .args(["-ssh", "-pw", password, &target, "reboot"])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped())
                        .spawn()
                    {
                        if let Some(mut stdin2) = child2.stdin.take() {
                            let _ = stdin2.write_all(b"y\n");
                        }
                        if let Ok(out2) = child2.wait_with_output() {
                            let combined2 = format!(
                                "{}{}",
                                String::from_utf8_lossy(&out2.stdout),
                                String::from_utf8_lossy(&out2.stderr)
                            );
                            if out2.status.success()
                                || combined2.to_lowercase().contains("closed by remote host")
                            {
                                return Ok(combined2.trim().to_string());
                            }
                            return Err(combined2.trim().to_string());
                        }
                    }
                }
                return Err(combined.trim().to_string());
            }
        }

        // Fallback: Windows OpenSSH with temporary SSH_ASKPASS batch script
        let askpass_path = std::env::temp_dir().join(format!("diagnode_askpass_{}.cmd", uuid::Uuid::new_v4()));
        let escaped_pw = password.replace('%', "%%");
        let _ = std::fs::write(&askpass_path, format!("@echo off\r\necho {escaped_pw}\r\n"));

        let res = std::process::Command::new("ssh")
            .args([
                "-o", "StrictHostKeyChecking=no",
                "-o", "UserKnownHostsFile=NUL",
                "-o", "ConnectTimeout=10",
                "-o", "HostKeyAlgorithms=+ssh-rsa",
                "-o", "PubkeyAcceptedAlgorithms=+ssh-rsa",
                &target,
                "reboot",
            ])
            .env("SSH_ASKPASS", &askpass_path)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("DISPLAY", "none")
            .stdin(Stdio::null())
            .output();

        let _ = std::fs::remove_file(&askpass_path);

        match res {
            Ok(out) => {
                let combined = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                if out.status.success() || combined.to_lowercase().contains("closed by remote host") {
                    Ok(combined.trim().to_string())
                } else {
                    Err(combined.trim().to_string())
                }
            }
            Err(e) => Err(format!("Gagal menjalankan SSH client: {e}")),
        }
    }
}

async fn probe_single_infra_device(
    db: &Database,
    events_tx: &broadcast::Sender<String>,
    device: &DeviceRecord,
) -> Result<DeviceRecord, String> {
    let target_ip_str = device
        .last_reported_ip
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&device.static_ip)
        .trim()
        .to_string();

    let valid_ip = target_ip_str
        .parse::<std::net::IpAddr>()
        .map_err(|_| "Alamat IP perangkat tidak valid".to_string())?;
    let ip_arg = valid_ip.to_string();
    let mode = device.probe_mode.to_ascii_lowercase();
    let community = if device.snmp_community.trim().is_empty() {
        "public".to_string()
    } else {
        device.snmp_community.trim().to_string()
    };

    let mode_c = mode.clone();
    let comm_c = community.clone();
    let (ping_res, snmp_ok, snmp_ms, open_ports) = tokio::task::spawn_blocking(move || {
        let do_ping = mode_c != "snmp";
        let do_snmp = mode_c == "snmp" || mode_c == "ping_snmp";

        let p = if do_ping {
            run_single_icmp_ping(&ip_arg)
        } else {
            PingResult {
                ip: ip_arg.clone(),
                reachable: false,
                latency_ms: None,
                ttl: None,
                output_line: "Mode SNMP".to_string(),
                timestamp: chrono::Utc::now(),
            }
        };

        let (s_ok, s_ms, _s_descr) = if do_snmp {
            run_snmp_v2c_probe_with_descr(valid_ip, &comm_c)
        } else {
            (false, None, String::new())
        };

        let candidate_ports: [u16; 6] = [22, 80, 443, 8291, 8080, 8443];
        let mut open = Vec::new();
        for port in candidate_ports {
            let addr = std::net::SocketAddr::new(valid_ip, port);
            if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(350)).is_ok() {
                open.push(port);
            }
        }
        (p, s_ok, s_ms, open)
    })
    .await
    .map_err(|e| format!("Probe task error: {e}"))?;

    let reachable = if mode == "snmp" {
        snmp_ok
    } else if mode == "ping_snmp" {
        ping_res.reachable || snmp_ok || !open_ports.is_empty()
    } else {
        ping_res.reachable || !open_ports.is_empty()
    };

    let latency_ms = ping_res.latency_ms.or(snmp_ms);

    let mut payload = seed::build_infra_telemetry(
        &device.mac_address,
        &target_ip_str,
        &device.network_block,
        &device.device_type,
        &device.operator_name,
        &device.notes,
        &device.device_model,
        reachable,
        latency_ms,
        open_ports,
    );

    if let Some(inf) = payload.infra_diag.as_mut() {
        let mode_lbl = match mode.as_str() {
            "snmp" => format!("SNMPv2c (community: {})", community),
            "ping_snmp" => format!("Ping + SNMPv2c ({})", community),
            _ => "ICMP Ping + Port Check".to_string(),
        };
        if reachable {
            inf.detail = format!(
                "[Trigger: {mode_lbl}] Status UP — respon {:.1} ms{}",
                latency_ms.unwrap_or(1.0),
                if snmp_ok { " (SNMP UDP/161 OK)" } else { "" }
            );
        } else {
            inf.detail = format!(
                "[Trigger: {mode_lbl}] Status DOWN — IP {} tidak merespons.",
                target_ip_str
            );
        }
    }

    let (updated, health) = db.ingest_telemetry(payload)?;
    let _ = events_tx.send(
        serde_json::json!({
            "type": "infra_probe",
            "mac": updated.mac_address,
            "online": updated.online,
            "score": health.score
        })
        .to_string(),
    );
    Ok(updated)
}

/// Pure-Rust SNMPv2c UDP/161 GetRequest for sysDescr (1.3.6.1.2.1.1.1.0), returning (ok, ms, sysDescr)
fn run_snmp_v2c_probe_with_descr(ip: std::net::IpAddr, community: &str) -> (bool, Option<f32>, String) {
    let bind_addr = if ip.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let Ok(sock) = std::net::UdpSocket::bind(bind_addr) else {
        return (false, None, String::new());
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(850)));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(450)));

    let comm = community.as_bytes();
    let oid_val: [u8; 10] = [0x06, 0x08, 0x2b, 0x06, 0x01, 0x02, 0x01, 0x01, 0x01, 0x00];
    let varbind_inner: Vec<u8> = [oid_val.as_slice(), &[0x05, 0x00]].concat();
    let mut varbind = vec![0x30, varbind_inner.len() as u8];
    varbind.extend_from_slice(&varbind_inner);
    let mut varbind_list = vec![0x30, varbind.len() as u8];
    varbind_list.extend_from_slice(&varbind);

    let mut pdu_body = vec![
        0x02, 0x02, 0x12, 0x34,
        0x02, 0x01, 0x00,
        0x02, 0x01, 0x00,
    ];
    pdu_body.extend_from_slice(&varbind_list);
    let mut pdu = vec![0xa0, pdu_body.len() as u8];
    pdu.extend_from_slice(&pdu_body);

    let mut msg_body = vec![0x02, 0x01, 0x01];
    msg_body.push(0x04);
    msg_body.push(comm.len().min(64) as u8);
    msg_body.extend_from_slice(&comm[..comm.len().min(64)]);
    msg_body.extend_from_slice(&pdu);

    let mut packet = vec![0x30, msg_body.len() as u8];
    packet.extend_from_slice(&msg_body);

    let start = std::time::Instant::now();
    let target = std::net::SocketAddr::new(ip, 161);
    if sock.send_to(&packet, target).is_err() {
        return (false, None, String::new());
    }
    let mut buf = [0u8; 1500];
    match sock.recv_from(&mut buf) {
        Ok((n, _)) if n > 10 && buf[0] == 0x30 => {
            let ms = (start.elapsed().as_secs_f32() * 1000.0 * 10.0).round() / 10.0;
            // Extract printable sysDescr string after the OID bytes if present
            let slice = &buf[..n];
            let descr = if let Some(pos) = slice.windows(oid_val.len()).position(|w| w == oid_val) {
                let rest = &slice[pos + oid_val.len()..];
                if rest.len() >= 2 && rest[0] == 0x04 {
                    let (len, hdr) = if rest[1] & 0x80 == 0 {
                        (rest[1] as usize, 2usize)
                    } else if rest[1] == 0x81 && rest.len() >= 3 {
                        (rest[2] as usize, 3usize)
                    } else {
                        (0, 2)
                    };
                    let end = (hdr + len).min(rest.len());
                    String::from_utf8_lossy(&rest[hdr..end])
                        .chars()
                        .filter(|c| c.is_ascii_graphic() || *c == ' ')
                        .collect::<String>()
                        .trim()
                        .to_string()
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            (true, Some(ms), descr)
        }
        _ => (false, None, String::new()),
    }
}

async fn api_simulate_device(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(mac): Path<String>,
) -> Response {
    let device = match state.db.get_device_by_mac(&mac) {
        Ok(Some(d)) => d,
        Ok(None) => return err_response(StatusCode::NOT_FOUND, "Perangkat tidak ditemukan"),
        Err(e) => return err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let payload = seed::build_simulated_telemetry(
        &device.mac_address,
        &device.static_ip,
        &device.network_block,
        &device.device_type,
    );

    match state.db.ingest_telemetry(payload) {
        Ok((updated, health)) => {
            let _ = state.events_tx.send(
                serde_json::json!({
                    "type": "telemetry",
                    "mac": updated.mac_address,
                    "score": health.score
                })
                .to_string(),
            );
            Json(updated).into_response()
        }
        Err(msg) => err_response(StatusCode::INTERNAL_SERVER_ERROR, msg),
    }
}

async fn api_list_networks(State(state): State<AppState>, _auth: AuthUser) -> Response {
    match state.db.list_networks() {
        Ok(nets) => Json(nets).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_add_network(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(req): Json<CreateNetworkConfigRequest>,
) -> Response {
    match state.db.add_network(&req) {
        Ok(net) => (StatusCode::CREATED, Json(net)).into_response(),
        Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Gagal menambah subnet: {e}")),
    }
}

async fn api_delete_network(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<i64>,
) -> Response {
    match state.db.delete_network(id) {
        Ok(0) => err_response(StatusCode::NOT_FOUND, "Network block tidak ditemukan"),
        Ok(_) => Json(serde_json::json!({ "deleted": true })).into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_mikrotik_leases(State(state): State<AppState>, _auth: AuthUser) -> Response {
    match state.db.generate_mikrotik_leases() {
        Ok(script) => (
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            script,
        )
            .into_response(),
        Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_sse_events(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(data) => Some(Ok(Event::default().data(data))),
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("ping"),
    )
}
