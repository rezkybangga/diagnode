use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Normalize MAC address to uppercase colon-separated format: AA:BB:CC:DD:EE:FF
pub fn normalize_mac(mac: &str) -> String {
    let cleaned: String = mac
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if cleaned.len() == 12 {
        cleaned
            .as_bytes()
            .chunks(2)
            .map(|c| std::str::from_utf8(c).unwrap_or(""))
            .collect::<Vec<_>>()
            .join(":")
    } else {
        mac.trim().to_ascii_uppercase().replace('-', ":")
    }
}

/// Check if an IPv4 string belongs to a CIDR network block (e.g. "192.168.10.0/24")
pub fn ip_in_cidr(ip_str: &str, cidr_str: &str) -> bool {
    let Ok(ip) = ip_str.trim().parse::<std::net::IpAddr>() else {
        return false;
    };
    let Ok(net) = cidr_str.trim().parse::<ipnet::IpNet>() else {
        return false;
    };
    net.contains(&ip)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeviceType {
    Pc,
    Laptop,
    AccessPoint,
    SwitchManage,
    Router,
}

impl DeviceType {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeviceType::Pc => "pc",
            DeviceType::Laptop => "laptop",
            DeviceType::AccessPoint => "access_point",
            DeviceType::SwitchManage => "switch_manage",
            DeviceType::Router => "router",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "laptop" | "notebook" => DeviceType::Laptop,
            "access_point" | "accesspoint" | "ap" | "unifi" => DeviceType::AccessPoint,
            "switch_manage" | "switch" | "switch_managed" => DeviceType::SwitchManage,
            "router" | "mikrotik" => DeviceType::Router,
            _ => DeviceType::Pc,
        }
    }

    pub fn is_network_infra(&self) -> bool {
        matches!(
            self,
            DeviceType::AccessPoint | DeviceType::SwitchManage | DeviceType::Router
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HealthCategory {
    HighPerformance,   // 80 - 100%
    MediumPerformance, // 50 - 79%
    LowPerformance,    // 30 - 49%
    Emergency,         // 0 - 29%
}

impl HealthCategory {
    pub fn from_score(score: u8) -> Self {
        match score {
            80..=100 => HealthCategory::HighPerformance,
            50..=79 => HealthCategory::MediumPerformance,
            30..=49 => HealthCategory::LowPerformance,
            _ => HealthCategory::Emergency,
        }
    }

    pub fn label_id(&self) -> &'static str {
        match self {
            HealthCategory::HighPerformance => "High Performance (Perangkat Aman)",
            HealthCategory::MediumPerformance => "Medium Performance (Perlu Monitoring)",
            HealthCategory::LowPerformance => "Low Performance (Perlu Perawatan)",
            HealthCategory::Emergency => "Darurat (Segera Tindakan)",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            HealthCategory::HighPerformance => "High Performance",
            HealthCategory::MediumPerformance => "Medium Performance",
            HealthCategory::LowPerformance => "Low Performance",
            HealthCategory::Emergency => "Darurat",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterDeviceRequest {
    pub mac_address: String,
    pub static_ip: String,
    pub operator_name: String,
    pub department: String,
    pub location: String,
    pub device_type: DeviceType,
    pub network_block: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default = "default_probe_mode")]
    pub probe_mode: String, // "ping", "snmp", "ping_snmp"
    #[serde(default = "default_snmp_community")]
    pub snmp_community: String,
    #[serde(default)]
    pub device_model: String,
    #[serde(default)]
    pub ssh_username: String,
    #[serde(default)]
    pub ssh_password: String,
    #[serde(default)]
    pub auto_reboot_enabled: bool,
    #[serde(default = "default_auto_reboot_days")]
    pub auto_reboot_interval_days: u32,
    #[serde(default = "default_auto_reboot_time")]
    pub auto_reboot_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateDeviceRequest {
    pub static_ip: Option<String>,
    pub operator_name: Option<String>,
    pub department: Option<String>,
    pub location: Option<String>,
    pub device_type: Option<DeviceType>,
    pub network_block: Option<String>,
    pub notes: Option<String>,
    pub probe_mode: Option<String>,
    pub snmp_community: Option<String>,
    pub device_model: Option<String>,
    pub ssh_username: Option<String>,
    pub ssh_password: Option<String>,
    pub auto_reboot_enabled: Option<bool>,
    pub auto_reboot_interval_days: Option<u32>,
    pub auto_reboot_time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebootDeviceRequest {
    #[serde(default)]
    pub ssh_username: Option<String>,
    #[serde(default)]
    pub ssh_password: Option<String>,
    #[serde(default)]
    pub save_credentials: bool,
    #[serde(default)]
    pub auto_reboot_enabled: Option<bool>,
    #[serde(default)]
    pub auto_reboot_interval_days: Option<u32>,
    #[serde(default)]
    pub auto_reboot_time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownMuteNoteRequest {
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteGroup {
    pub id: i64,
    pub name: String,
    pub category: String, // "Fakultas", "Unit Kerja", "Lembaga"
    pub code: String,
    pub description: String,
    pub default_subnet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSiteGroupRequest {
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub default_subnet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdoptDeviceRequest {
    pub operator_name: String,
    pub department: String, // Site / Group name
    pub location: String,
    pub static_ip: String,
    pub device_type: DeviceType,
    pub network_block: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    pub id: i64,
    pub cidr: String,
    pub description: String,
    pub mikrotik_dhcp_server: String,
    pub gateway_ip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateNetworkConfigRequest {
    pub cidr: String,
    pub description: String,
    #[serde(default = "default_dhcp_server")]
    pub mikrotik_dhcp_server: String,
    #[serde(default)]
    pub gateway_ip: String,
}

fn default_dhcp_server() -> String {
    "dhcp1".to_string()
}

fn default_true() -> bool {
    true
}

fn default_probe_mode() -> String {
    "ping".to_string()
}

fn default_snmp_community() -> String {
    "public".to_string()
}

fn default_auto_reboot_days() -> u32 {
    7
}

fn default_auto_reboot_time() -> String {
    "03:00".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuSpec {
    pub model: String,
    pub vendor: String,
    pub cores: u32,
    pub threads: u32,
    pub base_clock_mhz: u32,
    pub max_clock_mhz: u32,
    pub architecture: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RamModule {
    pub slot: String,
    pub manufacturer: String,
    pub capacity_gb: f64,
    pub speed_mhz: u32,
    pub memory_type: String,
    pub part_number: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorySpec {
    pub total_gb: f64,
    pub memory_type: String,
    pub speed_mhz: u32,
    pub slots_used: u32,
    pub slots_total: u32,
    pub modules: Vec<RamModule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuSpec {
    pub name: String,
    pub vendor: String,
    pub is_external: bool,
    pub vram_mb: u64,
    pub driver_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotherboardSpec {
    pub manufacturer: String,
    pub model: String,
    pub serial_number: String,
    pub bios_version: String,
    pub bios_date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSpec {
    pub name: String,
    pub model: String,
    pub media_type: String, // NVMe SSD, SATA SSD, HDD
    pub capacity_gb: f64,
    pub interface: String,
    pub serial_number: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareSpecs {
    pub hostname: String,
    pub os_name: String,
    pub os_version: String,
    pub uptime_secs: u64,
    pub cpu: CpuSpec,
    pub memory: MemorySpec,
    pub gpus: Vec<GpuSpec>,
    pub motherboard: MotherboardSpec,
    pub storages: Vec<StorageSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuDiag {
    pub temperature_c: f32,
    pub usage_percent: f32,
    pub clock_mhz: u32,
    pub status: String,
    pub health_score: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuDiag {
    pub name: String,
    pub is_external: bool,
    pub temperature_c: f32,
    pub usage_percent: f32,
    pub vram_used_mb: u64,
    pub vram_total_mb: u64,
    pub vga_test_result: String, // Pass, Warning, Fail
    pub vga_test_detail: String,
    pub health_score: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerDiag {
    pub psu_status: String, // Normal, Tidak Stabil, Drop, Kritis
    pub voltage_12v: f32,
    pub voltage_5v: f32,
    pub voltage_3v3: f32,
    pub vcore_v: f32,
    pub ac_online: bool,
    pub voltage_fluctuation_pct: f32,
    pub detail: String,
    pub health_score: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionDiag {
    pub mount_point: String,    // e.g. "C:\", "D:\", "E:\"
    pub volume_label: String,   // e.g. "Windows OS", "Data Kampus"
    pub file_system: String,    // e.g. "NTFS", "exFAT", "FAT32"
    pub disk_name: String,      // Parent physical disk name/index if known
    pub total_gb: f64,
    pub used_gb: f64,
    pub free_gb: f64,
    pub used_percent: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageDiag {
    pub name: String,
    pub model: String,
    pub media_type: String,
    pub smart_status: String, // Healthy, Caution, Critical
    pub temperature_c: f32,
    pub health_percent: u8,
    pub used_percent: f32,
    pub wear_level_pct: u8,
    pub reallocated_sectors: u32,
    pub detail: String,
    #[serde(default)]
    pub capacity_gb: f64,
    #[serde(default)]
    pub interface: String,
    #[serde(default)]
    pub serial_number: String,
    #[serde(default)]
    pub partitions: Vec<PartitionDiag>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryDiag {
    pub present: bool,
    pub cycle_count: u32,
    pub design_capacity_mwh: u64,
    pub design_capacity_kwh: f64,
    pub full_charge_capacity_mwh: u64,
    pub full_charge_capacity_kwh: f64,
    pub charge_percent: u8,
    pub health_percent: u8,
    pub wear_level_pct: u8,
    pub status: String, // Charging, Discharging, Full, Wear Warning, Critical
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDiag {
    pub usage_percent: f32,
    pub used_gb: f64,
    pub available_gb: f64,
    pub memtest_status: String, // Pass, Warning, Fail
    pub memtest_errors: u32,
    pub memtest_bandwidth_mbps: f64,
    pub memtest_detail: String,
    pub health_score: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoboDiag {
    pub chipset_temp_c: f32,
    pub fan_rpm: u32,
    pub pnp_error_count: u32,
    pub bios_status: String,
    pub auto_check_status: String, // Normal, Warning, Critical
    pub detail: String,
    pub health_score: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentScores {
    pub cpu: u8,
    pub gpu: u8,
    pub power: u8,
    pub storage: u8,
    pub memory: u8,
    pub motherboard: u8,
    pub battery: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverallHealthSummary {
    pub score: u8,
    pub category: HealthCategory,
    pub label: String,
    pub summary_review: String,
    pub recommendations: Vec<String>,
    pub component_scores: ComponentScores,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NetworkDiag {
    pub connection_type: String,   // "LAN" or "WiFi"
    pub adapter_name: String,      // e.g. "Intel(R) Ethernet Controller I225-V" or "Intel(R) Wi-Fi 6E AX211"
    pub interface_alias: String,   // e.g. "Ethernet", "Wi-Fi"
    pub driver_version: String,    // e.g. "2.1.4.2"
    pub driver_provider: String,   // e.g. "Intel", "Realtek"
    pub link_speed_mbps: u64,      // Current negotiated speed in Mbps (e.g. 1000, 100, 866, 1201)
    pub speed_label: String,       // e.g. "1 Gbps (Gigabit)", "100 Mbps", "866 Mbps"
    pub is_gigabit_link: bool,     // true if link_speed_mbps >= 1000
    pub driver_supports_gigabit: bool, // true if NIC/driver supports >= 1 Gbps
    pub wifi_standard: String,     // e.g. "WiFi 6 (802.11ax)", "WiFi 5 (802.11ac)", "WiFi 4 (802.11n)", "" for LAN
    pub wifi_ssid: String,         // Connected SSID if WiFi
    pub wifi_band: String,         // e.g. "5 GHz", "2.4 GHz", "6 GHz"
    pub wifi_signal_pct: u8,       // 0..=100 if WiFi
    pub detail: String,            // Human-readable diagnostic note
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InfraDiag {
    pub vendor: String,             // e.g. "Ubiquiti UniFi", "MikroTik", "TP-Link Omada", "Cisco"
    pub model: String,              // e.g. "U6-Pro", "CRS326-24G-2S+", "RB5009UG+S+"
    pub firmware_version: String,   // e.g. "6.6.77", "RouterOS 7.16.1"
    pub ping_latency_ms: Option<f32>,
    pub reachable: bool,
    pub open_ports: Vec<u16>,       // e.g. [22, 80, 443, 8291]
    pub uplink_speed_mbps: u64,     // e.g. 1000, 2500, 100
    pub uplink_label: String,       // e.g. "1 Gbps (Gigabit)", "100 Mbps"
    pub active_clients: u32,        // WiFi clients for AP / active leases for Router / active ports for Switch
    pub total_ports: u32,           // Switch/Router total ports (0 for AP)
    pub poe_watts: f32,             // PoE power draw (W)
    pub wifi_channel: String,       // e.g. "Ch 36 (5 GHz) / Ch 6 (2.4 GHz)" for AP
    pub board_temp_c: f32,
    pub cpu_usage_pct: f32,
    pub memory_usage_pct: f32,
    pub voltage_v: f32,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ThreatLogItem {
    pub threat_name: String,
    pub severity: String,
    pub file_path: String,
    pub detected_at: String,
    pub action_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SecurityDiag {
    pub adblock_active: bool,
    pub adblock_rules_count: u32,
    pub defender_enabled: bool,
    pub realtime_protection: bool,
    pub firewall_enabled: bool,
    pub signature_version: String,
    pub threats_detected: u32,
    pub last_scan_status: String,
    pub detail: String,
    #[serde(default)]
    pub threat_logs: Vec<ThreatLogItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ShieldConfig {
    pub custom_blacklist: Vec<String>,
    pub custom_whitelist: Vec<String>,
    pub builtin_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateShieldConfigRequest {
    #[serde(default)]
    pub custom_blacklist: Vec<String>,
    #[serde(default)]
    pub custom_whitelist: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceShieldRequest {
    pub shield_adblock: Option<bool>,
    pub shield_defender_guard: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AgentShieldInstructions {
    pub adblock_enabled: bool,
    pub defender_guard: bool,
    pub trigger_quick_scan: bool,
    pub blocked_domains: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RecoveryItem {
    pub id: String,
    pub source: String, // "RecycleBin", "ShadowCopy", "DeepScan"
    pub file_name: String,
    pub original_path: String,
    pub size_bytes: u64,
    pub deleted_at: String,
    pub extension: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ShadowCopyInfo {
    pub shadow_id: String,
    pub volume: String,
    pub created_at: String,
    pub device_object: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RecoveryDiag {
    pub scanned_at: String,
    pub disk_health_ok: bool,
    pub disk_safety_note: String,
    pub recommended_dest: String,
    #[serde(default)]
    pub recycle_bin_items: Vec<RecoveryItem>,
    #[serde(default)]
    pub shadow_copies: Vec<ShadowCopyInfo>,
    pub deep_scan_available: bool,
    pub last_recovery_status: String,
    #[serde(default)]
    pub last_recovery_files: Vec<String>,
    pub last_recovery_virus_clean: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AgentRecoveryTask {
    pub action: String, // "scan", "restore_recycle", "restore_shadow", "deep_recovery"
    #[serde(default)]
    pub target_items: Vec<String>,
    #[serde(default)]
    pub destination_dir: String,
    #[serde(default)]
    pub extensions: String,
    #[serde(default)]
    pub source_drive: String,
    #[serde(default = "default_true")]
    pub auto_virus_scan: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryPayload {
    pub mac_address: String,
    pub reported_ip: String,
    pub subnet_cidr: String,
    pub timestamp: DateTime<Utc>,
    pub specs: HardwareSpecs,
    pub cpu_diag: CpuDiag,
    pub gpu_diags: Vec<GpuDiag>,
    pub power_diag: PowerDiag,
    pub storage_diags: Vec<StorageDiag>,
    #[serde(default)]
    pub active_partitions: Vec<PartitionDiag>,
    pub battery_diag: Option<BatteryDiag>,
    pub memory_diag: MemoryDiag,
    pub mobo_diag: MoboDiag,
    #[serde(default)]
    pub network_diag: Option<NetworkDiag>,
    #[serde(default)]
    pub infra_diag: Option<InfraDiag>,
    #[serde(default)]
    pub security_diag: Option<SecurityDiag>,
    #[serde(default)]
    pub recovery_diag: Option<RecoveryDiag>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceRecord {
    pub id: String,
    pub mac_address: String,
    pub static_ip: String,
    pub last_reported_ip: Option<String>,
    pub ip_mismatch: bool,
    pub in_allowed_subnet: bool,
    pub operator_name: String,
    pub department: String,
    pub location: String,
    pub device_type: DeviceType,
    pub network_block: String,
    pub notes: String,
    #[serde(default = "default_probe_mode")]
    pub probe_mode: String,
    #[serde(default = "default_snmp_community")]
    pub snmp_community: String,
    #[serde(default)]
    pub device_model: String,
    #[serde(default)]
    pub ssh_username: String,
    #[serde(default)]
    pub ssh_password: String,
    #[serde(default)]
    pub auto_reboot_enabled: bool,
    #[serde(default = "default_auto_reboot_days")]
    pub auto_reboot_interval_days: u32,
    #[serde(default = "default_auto_reboot_time")]
    pub auto_reboot_time: String,
    #[serde(default)]
    pub last_auto_reboot_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub shield_adblock: bool,
    #[serde(default)]
    pub shield_defender_guard: bool,
    #[serde(default)]
    pub pending_scan: bool,
    #[serde(default)]
    pub pending_recovery_action: String,
    #[serde(default)]
    pub down_mute_note: String,
    #[serde(default = "default_true")]
    pub adopted: bool,
    pub online: bool,
    pub last_seen: Option<DateTime<Utc>>,
    #[serde(default)]
    pub status_changed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub overall_health: Option<OverallHealthSummary>,
    pub latest_telemetry: Option<TelemetryPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryHistoryPoint {
    pub timestamp: DateTime<Utc>,
    pub overall_score: u8,
    pub cpu_temp_c: f32,
    pub cpu_usage_pct: f32,
    pub memory_usage_pct: f32,
    pub gpu_temp_c: f32,
    pub power_health: u8,
    pub storage_health: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceLogEntry {
    pub id: i64,
    pub device_mac: String,
    pub timestamp: DateTime<Utc>,
    pub level: String,    // "INFO", "WARN", "ERROR"
    pub category: String, // "AGENT", "PING", "HARDWARE", "SOFTWARE", "NETWORK"
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalLogEntry {
    pub id: i64,
    pub device_mac: String,
    pub device_name: String,
    pub device_ip: String,
    pub device_type: DeviceType,
    pub department: String,
    pub timestamp: DateTime<Utc>,
    pub level: String,
    pub category: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanNetworkRequest {
    pub cidr: String,
    #[serde(default = "default_probe_mode")]
    pub probe_mode: String,
    #[serde(default = "default_snmp_community")]
    pub snmp_community: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannedHost {
    pub ip: String,
    pub mac_address: String,
    pub latency_ms: Option<f32>,
    pub open_ports: Vec<u16>,
    pub snmp_sys_descr: String,
    pub detected_vendor: String,
    pub detected_model: String,
    pub already_registered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkAdoptItem {
    pub ip: String,
    pub mac_address: String,
    pub name: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub location: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkAdoptRequest {
    pub device_type: DeviceType,
    pub department: String, // Site / Group
    pub network_block: String,
    #[serde(default = "default_probe_mode")]
    pub probe_mode: String,
    #[serde(default = "default_snmp_community")]
    pub snmp_community: String,
    #[serde(default)]
    pub force_model: String,
    #[serde(default)]
    pub default_location: String,
    #[serde(default)]
    pub ssh_username: String,
    #[serde(default)]
    pub ssh_password: String,
    pub items: Vec<BulkAdoptItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingResult {
    pub ip: String,
    pub reachable: bool,
    pub latency_ms: Option<f32>,
    pub ttl: Option<u32>,
    pub output_line: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardStats {
    pub total_devices: usize,
    pub online_devices: usize,
    pub offline_devices: usize,
    pub high_performance_count: usize,
    pub medium_performance_count: usize,
    pub low_performance_count: usize,
    pub emergency_count: usize,
    pub unregistered_or_pending: usize,
    pub average_health_score: f32,
    pub average_cpu_temp: f32,
    pub ip_mismatch_count: usize,
    #[serde(default)]
    pub server_cpu_pct: f32,
    #[serde(default)]
    pub server_ram_pct: f32,
}

// ============================================================================
// Authentication & User Management Models
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    Admin,
    Teknisi,
}

impl UserRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            UserRole::Admin => "admin",
            UserRole::Teknisi => "teknisi",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "admin" | "administrator" => UserRole::Admin,
            _ => UserRole::Teknisi,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: String,
    pub username: String,
    pub full_name: String,
    pub role: UserRole,
    pub active: bool,
    #[serde(default)]
    pub avatar_url: String,
    pub created_at: DateTime<Utc>,
    pub last_login: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: UserInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub full_name: String,
    pub password: String,
    pub role: UserRole,
    #[serde(default)]
    pub avatar_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateUserRequest {
    pub full_name: Option<String>,
    pub password: Option<String>,
    pub role: Option<UserRole>,
    pub active: Option<bool>,
    pub avatar_url: Option<String>,
}

/// Compute comprehensive weighted overall health score (0-100%) and Indonesian review text
pub fn evaluate_overall_health(payload: &TelemetryPayload) -> OverallHealthSummary {
    let cpu_score = payload.cpu_diag.health_score.min(100);

    let gpu_score = if payload.gpu_diags.is_empty() {
        100
    } else {
        let sum: u32 = payload.gpu_diags.iter().map(|g| g.health_score.min(100) as u32).sum();
        (sum / payload.gpu_diags.len() as u32) as u8
    };

    let power_score = payload.power_diag.health_score.min(100);

    let storage_score = if payload.storage_diags.is_empty() {
        100
    } else {
        // Weight towards the weakest drive so a failing disk drags the score down appropriately
        let min_s = payload.storage_diags.iter().map(|s| s.health_percent.min(100)).min().unwrap_or(100) as f32;
        let avg_s = payload.storage_diags.iter().map(|s| s.health_percent.min(100) as f32).sum::<f32>()
            / payload.storage_diags.len() as f32;
        ((min_s * 0.6 + avg_s * 0.4).round() as u8).min(100)
    };

    let memory_score = payload.memory_diag.health_score.min(100);
    let mobo_score = payload.mobo_diag.health_score.min(100);

    let battery_score = payload
        .battery_diag
        .as_ref()
        .filter(|b| b.present)
        .map(|b| b.health_percent.min(100));

    // Weighted average
    let raw_score: f32 = if let Some(bat) = battery_score {
        cpu_score as f32 * 0.18
            + gpu_score as f32 * 0.14
            + power_score as f32 * 0.14
            + storage_score as f32 * 0.18
            + memory_score as f32 * 0.14
            + mobo_score as f32 * 0.12
            + bat as f32 * 0.10
    } else {
        cpu_score as f32 * 0.20
            + gpu_score as f32 * 0.16
            + power_score as f32 * 0.16
            + storage_score as f32 * 0.20
            + memory_score as f32 * 0.15
            + mobo_score as f32 * 0.13
    };

    // Critical safety cap: if any critical hardware component is < 25%, cap overall score so emergency is surfaced
    let mut final_score = raw_score.round().clamp(0.0, 100.0) as u8;
    let critical_min = [cpu_score, power_score, storage_score, memory_score, mobo_score]
        .into_iter()
        .min()
        .unwrap_or(100);
    if critical_min < 25 && final_score > 29 {
        final_score = 28;
    }

    let category = HealthCategory::from_score(final_score);

    let mut recommendations = Vec::new();
    if payload.cpu_diag.temperature_c >= 85.0 {
        recommendations.push(format!(
            "Suhu CPU tinggi ({:.1}°C): bersihkan heatsink/kipas dan ganti thermal paste.",
            payload.cpu_diag.temperature_c
        ));
    } else if payload.cpu_diag.temperature_c >= 75.0 {
        recommendations.push(format!(
            "Suhu CPU mulai hangat ({:.1}°C): pantau sirkulasi udara casing.",
            payload.cpu_diag.temperature_c
        ));
    }

    for g in &payload.gpu_diags {
        if g.vga_test_result.eq_ignore_ascii_case("Fail") || g.health_score < 50 {
            recommendations.push(format!(
                "VGA {} ({}) bermasalah ({}): cek driver, suhu ({:.1}°C), atau slot PCIe.",
                g.name,
                if g.is_external { "Eksternal" } else { "Onboard" },
                g.vga_test_result,
                g.temperature_c
            ));
        }
    }

    if power_score < 70 {
        recommendations.push(format!(
            "Kelistrikan/PSU {} (12V={:.2}V, 5V={:.2}V, fluktuasi {:.1}%): periksa PSU & gunakan UPS/stabilizer.",
            payload.power_diag.psu_status,
            payload.power_diag.voltage_12v,
            payload.power_diag.voltage_5v,
            payload.power_diag.voltage_fluctuation_pct
        ));
    }

    for s in &payload.storage_diags {
        if s.health_percent < 60 || !s.smart_status.eq_ignore_ascii_case("Healthy") {
            recommendations.push(format!(
                "Storage {} ({}) status {} (health {}%): segera backup data dan siapkan penggantian.",
                s.model, s.media_type, s.smart_status, s.health_percent
            ));
        }
    }

    if payload.memory_diag.memtest_errors > 0 || memory_score < 60 {
        recommendations.push(format!(
            "MemTest mendeteksi {} error (status {}): bersihkan pin RAM atau ganti modul RAM.",
            payload.memory_diag.memtest_errors, payload.memory_diag.memtest_status
        ));
    }

    if mobo_score < 70 || payload.mobo_diag.pnp_error_count > 0 {
        recommendations.push(format!(
            "Motherboard {} ({} error perangkat, chipset {:.1}°C): periksa driver chipset & kondisi kapasitor/kipas.",
            payload.mobo_diag.auto_check_status,
            payload.mobo_diag.pnp_error_count,
            payload.mobo_diag.chipset_temp_c
        ));
    }

    if let Some(bat) = &payload.battery_diag {
        if bat.present && bat.health_percent < 65 {
            recommendations.push(format!(
                "Baterai laptop kesehatan {}% ({} siklus, {:.4} kWh / {:.4} kWh design): pertimbangkan penggantian baterai.",
                bat.health_percent, bat.cycle_count, bat.full_charge_capacity_kwh, bat.design_capacity_kwh
            ));
        }
    }

    if recommendations.is_empty() {
        recommendations.push("Seluruh komponen dalam kondisi optimal. Lanjutkan pemantauan berkala.".to_string());
    }

    let summary_review = match category {
        HealthCategory::HighPerformance => format!(
            "Skor kesehatan {}% — High Performance. Perangkat dalam kondisi aman dan prima untuk operasional harian.",
            final_score
        ),
        HealthCategory::MediumPerformance => format!(
            "Skor kesehatan {}% — Medium Performance. Perangkat masih layak pakai namun beberapa komponen perlu pemantauan.",
            final_score
        ),
        HealthCategory::LowPerformance => format!(
            "Skor kesehatan {}% — Low Performance. Performa menurun dan terdapat komponen yang memerlukan perawatan/servis segera.",
            final_score
        ),
        HealthCategory::Emergency => format!(
            "Skor kesehatan {}% — DARURAT! Terdeteksi kerusakan/ketidakstabilan kritis. Segera lakukan backup dan penanganan teknisi.",
            final_score
        ),
    };

    OverallHealthSummary {
        score: final_score,
        category: category.clone(),
        label: category.label_id().to_string(),
        summary_review,
        recommendations,
        component_scores: ComponentScores {
            cpu: cpu_score,
            gpu: gpu_score,
            power: power_score,
            storage: storage_score,
            memory: memory_score,
            motherboard: mobo_score,
            battery: battery_score,
        },
    }
}
