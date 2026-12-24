mod collectors;

use clap::Parser;
use diagnode_shared::ip_in_cidr;
use std::time::Duration;
use tracing::{error, info, warn};

#[derive(Parser, Debug)]
#[command(
    name = "diagnode-agent",
    version,
    about = "DiagNode Hardware Diagnostic Agent — memantau kondisi PC/Laptop secara real-time dalam satu blok jaringan"
)]
struct Args {
    /// Alamat URL server DiagNode (Axum)
    #[arg(long, default_value = "http://127.0.0.1:3000")]
    server: String,

    /// Blok IP / Subnet jaringan instansi yang diizinkan (CIDR)
    #[arg(long, default_value = "192.168.10.0/24")]
    subnet: String,

    /// Override MAC Address manual (opsional, default otomatis deteksi LAN fisik)
    #[arg(long)]
    mac: Option<String>,

    /// Interval pengiriman telemetry real-time dalam detik
    #[arg(long, default_value_t = 15)]
    interval: u64,

    /// Izinkan pengiriman meskipun IP di luar subnet (untuk pengujian lokal)
    #[arg(long, default_value_t = false)]
    allow_any_subnet: bool,

    /// Jalankan sekali lalu keluar
    #[arg(long, default_value_t = false)]
    once: bool,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "diagnode_agent=info".into()),
        )
        .init();

    let args = Args::parse();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .expect("Gagal membuat HTTP client");

    let endpoint = format!("{}/api/telemetry", args.server.trim_end_matches('/'));
    info!("=========================================================");
    info!(" DiagNode Agent aktif");
    info!(" Target Server : {}", endpoint);
    info!(" Blok Subnet   : {}", args.subnet);
    info!(" Interval      : {} detik", args.interval);
    info!("=========================================================");

    loop {
        let (mac, ip) = collectors::detect_primary_network(args.mac.as_deref());
        let in_subnet = ip_in_cidr(&ip, &args.subnet);

        info!("Terdeteksi MAC={} | IP={} | Dalam Blok Subnet={} ({})", mac, ip, in_subnet, args.subnet);

        if !in_subnet && !args.allow_any_subnet {
            warn!(
                "IP {} berada di luar blok jaringan instansi ({}). Menunggu hingga terhubung ke LAN yang sesuai (atau gunakan --allow-any-subnet untuk uji lokal).",
                ip, args.subnet
            );
        } else {
            let payload = collectors::collect_full_telemetry(mac.clone(), ip.clone(), args.subnet.clone());
            match client.post(&endpoint).json(&payload).send().await {
                Ok(resp) if resp.status().is_success() => {
                    let body: serde_json::Value = resp.json().await.unwrap_or_default();
                    let score = body
                        .get("overall_health")
                        .and_then(|h| h.get("score"))
                        .and_then(|s| s.as_u64())
                        .unwrap_or(0);
                    let label = body
                        .get("overall_health")
                        .and_then(|h| h.get("label"))
                        .and_then(|s| s.as_str())
                        .unwrap_or("-");
                    info!("Telemetry diterima server! Skor Kesehatan: {}% ({})", score, label);
                    if let Some(shield_val) = body.get("shield") {
                        if let Ok(shield_cfg) = serde_json::from_value::<diagnode_shared::AgentShieldInstructions>(shield_val.clone()) {
                            collectors::apply_shield_instructions(&shield_cfg);
                        }
                    }
                    if let Some(rec_val) = body.get("recovery_task").filter(|v| !v.is_null()) {
                        if let Ok(rec_task) = serde_json::from_value::<diagnode_shared::AgentRecoveryTask>(rec_val.clone()) {
                            info!("Menerima perintah Data Recovery dari server: action={}", rec_task.action);
                            collectors::execute_recovery_task(rec_task);
                        }
                    }
                }
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    error!("Server menolak telemetry ({}): {}", status, text);
                }
                Err(err) => {
                    error!("Gagal terhubung ke server {}: {}", endpoint, err);
                }
            }
        }

        if args.once {
            break;
        }
        tokio::time::sleep(Duration::from_secs(args.interval)).await;
    }
}
