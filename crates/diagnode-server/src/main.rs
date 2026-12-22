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
    AdoptDeviceRequest, CreateNetworkConfigRequest, CreateSiteGroupRequest, CreateUserRequest,
    DeviceRecord, DownMuteNoteRequest, LoginRequest, PingResult, RegisterDeviceRequest,
    TelemetryPayload, UpdateDeviceRequest, UpdateUserRequest, UserInfo, UserRole,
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

    if db.is_empty().unwrap_or(false) && std::env::var("DIAGNODE_NO_SEED").is_err() {
        info!("Database kosong — mengisi data demo instansi awal (set DIAGNODE_NO_SEED=1 untuk menonaktifkan)...");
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

    let api_router = Router::new()
        // Public endpoints
        .route("/health", get(api_health))
        .route("/auth/login", post(api_login))
        .route("/telemetry", post(api_ingest_telemetry))
        // Authenticated endpoints (Admin & Teknisi)
        .route("/auth/logout", post(api_logout))
        .route("/auth/me", get(api_me))
        .route("/stats", get(api_stats))
        .route("/devices", get(api_list_devices).post(api_register_device))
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
        .route("/devices/:mac/simulate", post(api_simulate_device))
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
        .route("/download/diagnode-agent.exe", get(serve_agent_binary))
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

function Uninstall-DiagNodeAgent {{
    Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
    Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue
    Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
    Remove-Item $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "`n  [OK] DiagNode Agent berhasil dihapus dari PC ini." -ForegroundColor Yellow
}}

while ($true) {{
    Clear-Host
    Write-Host ""
    Write-Host "  ____________________________________________________________" -ForegroundColor DarkGray
    Write-Host ""
    Write-Host "             DiagNode Agent Installer & Manager               " -ForegroundColor Cyan
    Write-Host "      Server: $ServerUrl  |  Subnet: $Subnet" -ForegroundColor DarkGray
    Write-Host "  ____________________________________________________________" -ForegroundColor DarkGray
    Write-Host ""
    Write-Host "      [1] " -NoNewline; Write-Host "Install & Jalankan Background" -ForegroundColor Green -NoNewline; Write-Host "  - Otomatis saat Startup"
    Write-Host "      [2] " -NoNewline; Write-Host "Tes Koneksi (Kirim Sekali)" -ForegroundColor Cyan -NoNewline; Write-Host "     - Uji telemetry ke Server"
    Write-Host "      [3] " -NoNewline; Write-Host "Cek Status Agent" -ForegroundColor Yellow -NoNewline; Write-Host "               - Task & Proses Aktif"
    Write-Host "      [4] " -NoNewline; Write-Host "Restart Agent" -ForegroundColor White -NoNewline; Write-Host "                  - Mulai ulang service"
    Write-Host "      [5] " -NoNewline; Write-Host "Uninstall Agent" -ForegroundColor Red -NoNewline; Write-Host "                - Hapus dari PC ini"
    Write-Host ""
    Write-Host "      [0] Exit"
    Write-Host "  ____________________________________________________________" -ForegroundColor DarkGray
    Write-Host ""
    $choice = Read-Host "  Pilih menu [1,2,3,4,5,0]"
    switch ($choice.Trim()) {{
        "1" {{ try {{ Install-DiagNodeAgent }} catch {{ Write-Host "  [ERROR] $_" -ForegroundColor Red }}; Read-Host "`n  Tekan Enter untuk kembali ke menu" | Out-Null }}
        "2" {{ try {{ Test-DiagNodeOnce }} catch {{ Write-Host "  [ERROR] $_" -ForegroundColor Red }}; Read-Host "`n  Tekan Enter untuk kembali ke menu" | Out-Null }}
        "3" {{ Show-AgentStatus; Read-Host "`n  Tekan Enter untuk kembali ke menu" | Out-Null }}
        "4" {{ Restart-DiagNodeAgent; Read-Host "`n  Tekan Enter untuk kembali ke menu" | Out-Null }}
        "5" {{ Uninstall-DiagNodeAgent; Read-Host "`n  Tekan Enter untuk kembali ke menu" | Out-Null }}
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

async fn api_logout(State(state): State<AppState>, auth: AuthUser) -> impl IntoResponse {
    state.db.logout(&auth.token);
    Json(serde_json::json!({ "logged_out": true }))
}

async fn api_me(auth: AuthUser) -> impl IntoResponse {
    Json(auth.user)
}

// -------------------- User Management (Admin Only) --------------------

async fn api_list_users(
    State(state): State<AppState>,
    _admin: AdminUser,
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
    _admin: AdminUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> Response {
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
                "overall_health": health
            }))
            .into_response()
        }
        Err(msg) => err_response(StatusCode::FORBIDDEN, msg),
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

        let (s_ok, s_ms) = if do_snmp {
            run_snmp_v2c_probe(valid_ip, &comm_c)
        } else {
            (false, None)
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

/// Pure-Rust SNMPv2c UDP/161 GetRequest for sysDescr (1.3.6.1.2.1.1.1.0)
fn run_snmp_v2c_probe(ip: std::net::IpAddr, community: &str) -> (bool, Option<f32>) {
    let bind_addr = if ip.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let Ok(sock) = std::net::UdpSocket::bind(bind_addr) else {
        return (false, None);
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(900)));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(500)));

    // Build minimal ASN.1 BER SNMPv2c GetRequest for OID 1.3.6.1.2.1.1.1.0 (sysDescr.0)
    let comm = community.as_bytes();
    let oid_val: [u8; 10] = [0x06, 0x08, 0x2b, 0x06, 0x01, 0x02, 0x01, 0x01, 0x01, 0x00];
    let varbind_inner: Vec<u8> = [oid_val.as_slice(), &[0x05, 0x00]].concat();
    let mut varbind = vec![0x30, varbind_inner.len() as u8];
    varbind.extend_from_slice(&varbind_inner);
    let mut varbind_list = vec![0x30, varbind.len() as u8];
    varbind_list.extend_from_slice(&varbind);

    let mut pdu_body = vec![
        0x02, 0x02, 0x12, 0x34, // request-id
        0x02, 0x01, 0x00,       // error-status = 0
        0x02, 0x01, 0x00,       // error-index = 0
    ];
    pdu_body.extend_from_slice(&varbind_list);
    let mut pdu = vec![0xa0, pdu_body.len() as u8]; // GetRequest-PDU
    pdu.extend_from_slice(&pdu_body);

    let mut msg_body = vec![0x02, 0x01, 0x01]; // version = 1 (SNMPv2c)
    msg_body.push(0x04); // OCTET STRING community
    msg_body.push(comm.len().min(64) as u8);
    msg_body.extend_from_slice(&comm[..comm.len().min(64)]);
    msg_body.extend_from_slice(&pdu);

    let mut packet = vec![0x30, msg_body.len() as u8];
    packet.extend_from_slice(&msg_body);

    let start = std::time::Instant::now();
    let target = std::net::SocketAddr::new(ip, 161);
    if sock.send_to(&packet, target).is_err() {
        return (false, None);
    }
    let mut buf = [0u8; 1500];
    match sock.recv_from(&mut buf) {
        Ok((n, _)) if n > 10 && buf[0] == 0x30 => {
            let ms = (start.elapsed().as_secs_f32() * 1000.0 * 10.0).round() / 10.0;
            (true, Some(ms))
        }
        _ => (false, None),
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
