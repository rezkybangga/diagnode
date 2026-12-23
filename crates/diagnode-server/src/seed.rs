use crate::db::Database;
use chrono::{Duration, Utc};
use diagnode_shared::{
    BatteryDiag, CpuDiag, CpuSpec, CreateNetworkConfigRequest, CreateSiteGroupRequest, DeviceType,
    GpuDiag, GpuSpec, HardwareSpecs, InfraDiag, MemoryDiag, MemorySpec, MoboDiag, MotherboardSpec,
    NetworkDiag, PartitionDiag, PowerDiag, RamModule, RegisterDeviceRequest, StorageDiag,
    StorageSpec, TelemetryPayload,
};

pub fn ensure_default_sites(db: &Database) {
    if db.list_sites().map(|s| !s.is_empty()).unwrap_or(false) {
        return;
    }
    let defaults = vec![
        CreateSiteGroupRequest {
            name: "Fakultas Teknik".to_string(),
            category: "Fakultas".to_string(),
            code: "FT".to_string(),
            description: "Lab Komputer, Jaringan, Multimedia & Ruang Dosen FT".to_string(),
            default_subnet: "192.168.10.0/24".to_string(),
        },
        CreateSiteGroupRequest {
            name: "Tata Usaha & Administrasi".to_string(),
            category: "Unit Kerja".to_string(),
            code: "TU".to_string(),
            description: "Loket Akademik, Keuangan & Arsip".to_string(),
            default_subnet: "192.168.20.0/24".to_string(),
        },
        CreateSiteGroupRequest {
            name: "Unit Penjaminan Mutu".to_string(),
            category: "Unit Kerja".to_string(),
            code: "UPM".to_string(),
            description: "Audit Mutu Internal & Akreditasi".to_string(),
            default_subnet: "192.168.20.0/24".to_string(),
        },
        CreateSiteGroupRequest {
            name: "Lembaga Penelitian & Pengabdian (LPPM)".to_string(),
            category: "Lembaga".to_string(),
            code: "LPPM".to_string(),
            description: "Pusat Riset, Publikasi & Pengabdian Masyarakat".to_string(),
            default_subnet: "192.168.10.0/24".to_string(),
        },
    ];
    for s in defaults {
        let _ = db.add_site(&s);
    }
}

pub fn seed_demo_data(db: &Database) {
    ensure_default_sites(db);
    let _ = db.add_network(&CreateNetworkConfigRequest {
        cidr: "192.168.10.0/24".to_string(),
        description: "LAN Fakultas Teknik — Blok Utama (MikroTik Static)".to_string(),
        mikrotik_dhcp_server: "dhcp-lan-ft".to_string(),
        gateway_ip: "192.168.10.1".to_string(),
    });
    let _ = db.add_network(&CreateNetworkConfigRequest {
        cidr: "192.168.20.0/24".to_string(),
        description: "LAN Tata Usaha & Akademik".to_string(),
        mikrotik_dhcp_server: "dhcp-lan-tu".to_string(),
        gateway_ip: "192.168.20.1".to_string(),
    });

    let demo_devices = vec![
        (
            RegisterDeviceRequest {
                mac_address: "A4:BB:6D:10:21:01".to_string(),
                static_ip: "192.168.10.11".to_string(),
                operator_name: "Budi Santoso, S.Kom".to_string(),
                department: "Fakultas Teknik".to_string(),
                location: "Gedung A — Ruang Lab 1".to_string(),
                device_type: DeviceType::Pc,
                network_block: "192.168.10.0/24".to_string(),
                notes: "Workstation Utama CAD & Simulasi".to_string(),
                probe_mode: "ping".to_string(),
                snmp_community: "public".to_string(),
                device_model: String::new(),
                ssh_username: String::new(),
                ssh_password: String::new(),
            },
            "high_pc",
        ),
        (
            RegisterDeviceRequest {
                mac_address: "D8:9E:F3:44:88:12".to_string(),
                static_ip: "192.168.10.12".to_string(),
                operator_name: "Dr. Siti Rahmawati".to_string(),
                department: "Fakultas Teknik".to_string(),
                location: "Gedung A — Ruang Dosen 204".to_string(),
                device_type: DeviceType::Laptop,
                network_block: "192.168.10.0/24".to_string(),
                notes: "Laptop Dinas Dosen (LAN Dock MikroTik)".to_string(),
                probe_mode: "ping".to_string(),
                snmp_community: "public".to_string(),
                device_model: String::new(),
                ssh_username: String::new(),
                ssh_password: String::new(),
            },
            "high_laptop",
        ),
        (
            RegisterDeviceRequest {
                mac_address: "3C:7C:3F:91:0A:23".to_string(),
                static_ip: "192.168.10.13".to_string(),
                operator_name: "Agus Pratama".to_string(),
                department: "Tata Usaha & Administrasi".to_string(),
                location: "Gedung B — Loket Akademik".to_string(),
                device_type: DeviceType::Pc,
                network_block: "192.168.10.0/24".to_string(),
                notes: "PC Pelayanan Mahasiswa".to_string(),
                probe_mode: "ping".to_string(),
                snmp_community: "public".to_string(),
                device_model: String::new(),
                ssh_username: String::new(),
                ssh_password: String::new(),
            },
            "medium_pc",
        ),
        (
            RegisterDeviceRequest {
                mac_address: "8C:EC:4B:72:5C:34".to_string(),
                static_ip: "192.168.20.14".to_string(),
                operator_name: "Dewi Lestari, M.T".to_string(),
                department: "Unit Penjaminan Mutu".to_string(),
                location: "Gedung B — Lantai 2".to_string(),
                device_type: DeviceType::Laptop,
                network_block: "192.168.20.0/24".to_string(),
                notes: "Laptop operasional audit mutu".to_string(),
                probe_mode: "ping".to_string(),
                snmp_community: "public".to_string(),
                device_model: String::new(),
                ssh_username: String::new(),
                ssh_password: String::new(),
            },
            "medium_laptop",
        ),
        (
            RegisterDeviceRequest {
                mac_address: "00:1B:44:11:3A:B7".to_string(),
                static_ip: "192.168.10.15".to_string(),
                operator_name: "Hendra Wijaya".to_string(),
                department: "Lembaga Penelitian & Pengabdian (LPPM)".to_string(),
                location: "Gedung C — Ruang Editing 2".to_string(),
                device_type: DeviceType::Pc,
                network_block: "192.168.10.0/24".to_string(),
                notes: "PC Rendering Video — suhu sering tinggi".to_string(),
                probe_mode: "ping".to_string(),
                snmp_community: "public".to_string(),
                device_model: String::new(),
                ssh_username: String::new(),
                ssh_password: String::new(),
            },
            "low_pc",
        ),
        (
            RegisterDeviceRequest {
                mac_address: "F0:2F:74:82:19:E6".to_string(),
                static_ip: "192.168.20.16".to_string(),
                operator_name: "Rina Kusuma".to_string(),
                department: "Tata Usaha & Administrasi".to_string(),
                location: "Gedung B — Ruang Arsip".to_string(),
                device_type: DeviceType::Pc,
                network_block: "192.168.20.0/24".to_string(),
                notes: "PC lama, sering restart mendadak".to_string(),
                probe_mode: "ping".to_string(),
                snmp_community: "public".to_string(),
                device_model: String::new(),
                ssh_username: String::new(),
                ssh_password: String::new(),
            },
            "emergency_pc",
        ),
    ];

    for (req, profile) in demo_devices {
        if db.register_device(&req).is_ok() {
            // Seed 6 historical points spaced 10 minutes apart so charts look rich immediately
            // Make medium_laptop appear OFF (last seen 15 min ago) to demonstrate ON/OFF status
            let offset_min = if profile == "medium_laptop" { 15 } else { 0 };
            for i in (0..6).rev() {
                let ts = Utc::now() - Duration::minutes(i * 10 + offset_min);
                let payload = build_profile_payload(
                    &req.mac_address,
                    &req.static_ip,
                    &req.network_block,
                    profile,
                    ts,
                    i as f32,
                );
                let _ = db.ingest_telemetry(payload);
            }
        }
    }

    // Seed 1 auto-discovered agent device waiting for Adopt (adopted = false)
    let pending_payload = build_profile_payload(
        "B4:2E:99:77:AA:09",
        "192.168.10.88",
        "192.168.10.0/24",
        "high_pc",
        Utc::now(),
        0.0,
    );
    let _ = db.ingest_telemetry(pending_payload);
}

pub fn build_simulated_telemetry(
    mac: &str,
    ip: &str,
    subnet: &str,
    device_type: &DeviceType,
) -> TelemetryPayload {
    match device_type {
        DeviceType::AccessPoint | DeviceType::SwitchManage | DeviceType::Router => {
            let ports = match device_type {
                DeviceType::Router => vec![22, 80, 8291],
                DeviceType::SwitchManage => vec![22, 80, 443],
                _ => vec![22, 80, 443],
            };
            build_infra_telemetry(mac, ip, subnet, device_type, "", "", "", true, Some(2.4), ports)
        }
        DeviceType::Laptop => build_profile_payload(mac, ip, subnet, "high_laptop", Utc::now(), 0.0),
        DeviceType::Pc => build_profile_payload(mac, ip, subnet, "high_pc", Utc::now(), 0.0),
    }
}

pub fn build_infra_telemetry(
    mac: &str,
    ip: &str,
    subnet: &str,
    device_type: &DeviceType,
    operator_name: &str,
    notes: &str,
    custom_model: &str,
    reachable: bool,
    latency_ms: Option<f32>,
    open_ports: Vec<u16>,
) -> TelemetryPayload {
    let ts = Utc::now();
    let lower_notes = format!("{} {} {}", operator_name, notes, custom_model).to_lowercase();
    let has_winbox = open_ports.contains(&8291);

    let (vendor, default_model, firmware, uplink_mbps, total_ports, active_clients, poe_w, wifi_ch, base_temp) =
        match device_type {
            DeviceType::AccessPoint => {
                if lower_notes.contains("tp-link") || lower_notes.contains("omada") || lower_notes.contains("eap") {
                    ("TP-Link Omada", "EAP650 AX3000", "v1.0.12", 1000u64, 0u32, 18u32, 9.4f32, "Ch 44 (5 GHz) / Ch 1 (2.4 GHz)", 49.0f32)
                } else if lower_notes.contains("ruijie") || lower_notes.contains("reyee") {
                    ("Ruijie Reyee", "RG-RAP2260(G)", "ReyeeOS 1.242", 1000, 0, 22, 10.2, "Ch 36 (5 GHz) / Ch 6 (2.4 GHz)", 48.0)
                } else if lower_notes.contains("uap-ac-pro") {
                    ("Ubiquiti UniFi", "UAP-AC-Pro", "6.6.77", 1000, 0, 24, 8.5, "Ch 36 (5 GHz) / Ch 11 (2.4 GHz)", 46.0)
                } else {
                    ("Ubiquiti UniFi", "UniFi U6-Pro", "6.6.77.15402", 1000, 0, 26, 8.8, "Ch 36 (5 GHz) / Ch 11 (2.4 GHz)", 46.0)
                }
            }
            DeviceType::SwitchManage => {
                if lower_notes.contains("linksys") {
                    ("Linksys", "LGS310MPC Managed Switch", "2.1.0.1", 1000, 10, 8, 28.0, "", 43.0)
                } else if lower_notes.contains("cisco") {
                    ("Cisco", "Catalyst 2960-X 24G", "IOS 15.2(7)E", 1000, 24, 19, 42.0, "", 44.0)
                } else if lower_notes.contains("tp-link") {
                    ("TP-Link JetStream", "TL-SG3428MP", "3.0.5", 1000, 28, 20, 68.5, "", 45.0)
                } else {
                    ("MikroTik", "CRS326-24G-2S+RM", "RouterOS 7.16.1", 1000, 26, 21, 0.0, "", 42.0)
                }
            }
            DeviceType::Router => {
                if lower_notes.contains("cisco") {
                    ("Cisco", "ISR 4331", "IOS-XE 17.6", 1000, 4, 120, 0.0, "", 45.0)
                } else {
                    ("MikroTik", "RB5009UG+S+IN", "RouterOS 7.16.2", 2500, 8, 145, 0.0, "", 44.0)
                }
            }
            _ => ("Generic", "Network Device", "-", 1000, 0, 0, 0.0, "", 45.0),
        };
    let model = if !custom_model.trim().is_empty() {
        custom_model.trim()
    } else {
        default_model
    };

    let lat = latency_ms.unwrap_or(if reachable { 2.0 } else { 999.0 });
    let net_score: u8 = if !reachable {
        15
    } else if lat > 150.0 {
        52
    } else if lat > 50.0 {
        76
    } else {
        95
    };

    let board_temp = if reachable { base_temp } else { 0.0 };
    let cpu_pct = if reachable { 18.0 } else { 0.0 };
    let mem_pct = if reachable { 34.0 } else { 0.0 };
    let voltage = if reachable { 24.1 } else { 0.0 };

    let uplink_label = if uplink_mbps >= 2500 {
        "2.5 Gbps (Multi-Gigabit)".to_string()
    } else if uplink_mbps >= 1000 {
        "1 Gbps (Gigabit)".to_string()
    } else {
        format!("{uplink_mbps} Mbps")
    };

    let ports_txt = if open_ports.is_empty() {
        "tidak ada port manajemen terbuka".to_string()
    } else {
        open_ports.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(", ")
    };

    let detail = if reachable {
        format!(
            "Probe Agentless OK: {} {} merespons ping {:.1} ms (port aktif: {}{}). Uplink {}.",
            vendor,
            model,
            lat,
            ports_txt,
            if has_winbox { " — MikroTik WinBox terdeteksi" } else { "" },
            uplink_label
        )
    } else {
        format!(
            "PERINGATAN: {} {} pada IP {} tidak merespons ICMP Ping (DOWN / Unreachable).",
            vendor, model, ip
        )
    };

    let conn_type = if matches!(device_type, DeviceType::AccessPoint) {
        "LAN".to_string()
    } else {
        "LAN".to_string()
    };

    TelemetryPayload {
        mac_address: mac.to_string(),
        reported_ip: ip.to_string(),
        subnet_cidr: subnet.to_string(),
        timestamp: ts,
        specs: HardwareSpecs {
            hostname: if operator_name.trim().is_empty() {
                format!("{}-{}", device_type.as_str().to_uppercase(), ip.replace('.', "-"))
            } else {
                operator_name.trim().to_string()
            },
            os_name: vendor.to_string(),
            os_version: firmware.to_string(),
            uptime_secs: if reachable { 259_200 } else { 0 },
            cpu: CpuSpec {
                model: format!("{vendor} {model} Embedded SoC"),
                vendor: vendor.to_string(),
                cores: 4,
                threads: 4,
                base_clock_mhz: 1200,
                max_clock_mhz: 1400,
                architecture: "ARM64 / Embedded".to_string(),
            },
            memory: MemorySpec {
                total_gb: 1.0,
                memory_type: "Embedded RAM".to_string(),
                speed_mhz: 0,
                slots_used: 1,
                slots_total: 1,
                modules: vec![],
            },
            gpus: vec![],
            motherboard: MotherboardSpec {
                manufacturer: vendor.to_string(),
                model: model.to_string(),
                serial_number: mac.replace(':', ""),
                bios_version: firmware.to_string(),
                bios_date: "-".to_string(),
            },
            storages: vec![],
        },
        cpu_diag: CpuDiag {
            temperature_c: board_temp,
            usage_percent: cpu_pct,
            clock_mhz: 1200,
            status: if reachable { "Normal".to_string() } else { "DOWN / Unreachable".to_string() },
            health_score: net_score,
        },
        gpu_diags: vec![],
        power_diag: PowerDiag {
            psu_status: if reachable { "Normal".to_string() } else { "Offline".to_string() },
            voltage_12v: if reachable { 12.02 } else { 0.0 },
            voltage_5v: if reachable { 5.01 } else { 0.0 },
            voltage_3v3: if reachable { 3.31 } else { 0.0 },
            vcore_v: 1.10,
            ac_online: reachable,
            voltage_fluctuation_pct: if reachable { 0.8 } else { 0.0 },
            detail: if reachable {
                if poe_w > 0.0 {
                    format!("Daya PoE aktif ({poe_w:.1} W) & voltase {voltage:.1}V stabil.")
                } else {
                    format!("Adaptor/PSU stabil ({voltage:.1}V).")
                }
            } else {
                "Perangkat tidak merespons (cek daya/PoE/kabel LAN).".to_string()
            },
            health_score: net_score,
        },
        storage_diags: vec![],
        active_partitions: vec![],
        battery_diag: None,
        memory_diag: MemoryDiag {
            usage_percent: mem_pct,
            used_gb: 0.34,
            available_gb: 0.66,
            memtest_status: if reachable { "Pass".to_string() } else { "Fail".to_string() },
            memtest_errors: 0,
            memtest_bandwidth_mbps: 0.0,
            memtest_detail: if reachable { "Memori perangkat jaringan stabil.".to_string() } else { "Tidak dapat dijangkau.".to_string() },
            health_score: net_score,
        },
        mobo_diag: MoboDiag {
            chipset_temp_c: board_temp,
            fan_rpm: 0,
            pnp_error_count: 0,
            bios_status: firmware.to_string(),
            auto_check_status: if reachable { "Normal".to_string() } else { "Critical".to_string() },
            detail: detail.clone(),
            health_score: net_score,
        },
        network_diag: Some(NetworkDiag {
            connection_type: conn_type,
            adapter_name: format!("{vendor} {model} Uplink"),
            interface_alias: "Uplink / Eth0".to_string(),
            driver_version: firmware.to_string(),
            driver_provider: vendor.to_string(),
            link_speed_mbps: uplink_mbps,
            speed_label: uplink_label.clone(),
            is_gigabit_link: uplink_mbps >= 1000,
            driver_supports_gigabit: uplink_mbps >= 1000,
            wifi_standard: if matches!(device_type, DeviceType::AccessPoint) {
                "WiFi 6 (802.11ax)".to_string()
            } else {
                String::new()
            },
            wifi_ssid: String::new(),
            wifi_band: wifi_ch.to_string(),
            wifi_signal_pct: if reachable { 95 } else { 0 },
            detail: detail.clone(),
        }),
        infra_diag: Some(InfraDiag {
            vendor: vendor.to_string(),
            model: model.to_string(),
            firmware_version: firmware.to_string(),
            ping_latency_ms: if reachable { Some(lat) } else { None },
            reachable,
            open_ports,
            uplink_speed_mbps: uplink_mbps,
            uplink_label,
            active_clients,
            total_ports,
            poe_watts: poe_w,
            wifi_channel: wifi_ch.to_string(),
            board_temp_c: board_temp,
            cpu_usage_pct: cpu_pct,
            memory_usage_pct: mem_pct,
            voltage_v: voltage,
            detail,
        }),
    }
}

fn build_profile_payload(
    mac: &str,
    ip: &str,
    subnet: &str,
    profile: &str,
    ts: chrono::DateTime<Utc>,
    jitter_step: f32,
) -> TelemetryPayload {
    let j = (jitter_step % 3.0) - 1.0;

    match profile {
        "high_laptop" => TelemetryPayload {
            mac_address: mac.to_string(),
            reported_ip: ip.to_string(),
            subnet_cidr: subnet.to_string(),
            timestamp: ts,
            specs: HardwareSpecs {
                hostname: "LT-DOSEN-IF204".to_string(),
                os_name: "Windows 11 Pro".to_string(),
                os_version: "23H2 (Build 22631)".to_string(),
                uptime_secs: 18_420,
                cpu: CpuSpec {
                    model: "Intel Core i7-1365U".to_string(),
                    vendor: "GenuineIntel".to_string(),
                    cores: 10,
                    threads: 12,
                    base_clock_mhz: 1800,
                    max_clock_mhz: 5200,
                    architecture: "x86_64".to_string(),
                },
                memory: MemorySpec {
                    total_gb: 16.0,
                    memory_type: "LPDDR5".to_string(),
                    speed_mhz: 5200,
                    slots_used: 2,
                    slots_total: 2,
                    modules: vec![
                        RamModule {
                            slot: "BANK 0".to_string(),
                            manufacturer: "SK Hynix".to_string(),
                            capacity_gb: 8.0,
                            speed_mhz: 5200,
                            memory_type: "LPDDR5".to_string(),
                            part_number: "H9JCNNNFA5MLYR".to_string(),
                        },
                        RamModule {
                            slot: "BANK 1".to_string(),
                            manufacturer: "SK Hynix".to_string(),
                            capacity_gb: 8.0,
                            speed_mhz: 5200,
                            memory_type: "LPDDR5".to_string(),
                            part_number: "H9JCNNNFA5MLYR".to_string(),
                        },
                    ],
                },
                gpus: vec![GpuSpec {
                    name: "Intel Iris Xe Graphics".to_string(),
                    vendor: "Intel Corporation".to_string(),
                    is_external: false,
                    vram_mb: 1024,
                    driver_version: "31.0.101.5186".to_string(),
                }],
                motherboard: MotherboardSpec {
                    manufacturer: "LENOVO".to_string(),
                    model: "ThinkPad T14 Gen 4 (21HD)".to_string(),
                    serial_number: "PF49X8K2".to_string(),
                    bios_version: "N3QET44W (1.44)".to_string(),
                    bios_date: "2024-09-12".to_string(),
                },
                storages: vec![StorageSpec {
                    name: "NVMe0".to_string(),
                    model: "Samsung PM9B1 512GB NVMe".to_string(),
                    media_type: "NVMe SSD".to_string(),
                    capacity_gb: 512.0,
                    interface: "PCIe Gen4 x4".to_string(),
                    serial_number: "S64JNX0W102344".to_string(),
                }],
            },
            cpu_diag: CpuDiag {
                temperature_c: 48.0 + j * 2.0,
                usage_percent: 22.0 + j * 4.0,
                clock_mhz: 2650,
                status: "Normal".to_string(),
                health_score: 94,
            },
            gpu_diags: vec![GpuDiag {
                name: "Intel Iris Xe Graphics".to_string(),
                is_external: false,
                temperature_c: 46.0 + j,
                usage_percent: 12.0,
                vram_used_mb: 320,
                vram_total_mb: 1024,
                vga_test_result: "Pass".to_string(),
                vga_test_detail: "Onboard DX12/Vulkan framebuffer & shader test lulus tanpa artefak.".to_string(),
                health_score: 95,
            }],
            power_diag: PowerDiag {
                psu_status: "Normal".to_string(),
                voltage_12v: 12.02,
                voltage_5v: 5.01,
                voltage_3v3: 3.31,
                vcore_v: 1.08,
                ac_online: true,
                voltage_fluctuation_pct: 0.6,
                detail: "Adaptor USB-C PD 65W stabil, tegangan rail normal.".to_string(),
                health_score: 96,
            },
            storage_diags: vec![StorageDiag {
                name: "Disk0 (NVMe0)".to_string(),
                model: "Samsung PM9B1 512GB NVMe".to_string(),
                media_type: "NVMe SSD".to_string(),
                smart_status: "Healthy".to_string(),
                temperature_c: 36.0,
                health_percent: 97,
                used_percent: 44.5,
                wear_level_pct: 3,
                reallocated_sectors: 0,
                detail: "SMART OK — 0 media errors, wear level 3%.".to_string(),
                capacity_gb: 512.0,
                interface: "PCIe Gen4 x4".to_string(),
                serial_number: "S64JNX0W102344".to_string(),
                partitions: vec![
                    PartitionDiag {
                        mount_point: "C:\\".to_string(),
                        volume_label: "Windows OS".to_string(),
                        file_system: "NTFS".to_string(),
                        disk_name: "Disk0 (NVMe0)".to_string(),
                        total_gb: 220.0,
                        used_gb: 112.2,
                        free_gb: 107.8,
                        used_percent: 51.0,
                    },
                    PartitionDiag {
                        mount_point: "D:\\".to_string(),
                        volume_label: "Data Dosen".to_string(),
                        file_system: "NTFS".to_string(),
                        disk_name: "Disk0 (NVMe0)".to_string(),
                        total_gb: 256.0,
                        used_gb: 99.8,
                        free_gb: 156.2,
                        used_percent: 39.0,
                    },
                ],
            }],
            active_partitions: vec![
                PartitionDiag {
                    mount_point: "C:\\".to_string(),
                    volume_label: "Windows OS".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (NVMe0)".to_string(),
                    total_gb: 220.0,
                    used_gb: 112.2,
                    free_gb: 107.8,
                    used_percent: 51.0,
                },
                PartitionDiag {
                    mount_point: "D:\\".to_string(),
                    volume_label: "Data Dosen".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (NVMe0)".to_string(),
                    total_gb: 256.0,
                    used_gb: 99.8,
                    free_gb: 156.2,
                    used_percent: 39.0,
                },
            ],
            battery_diag: Some(BatteryDiag {
                present: true,
                cycle_count: 84,
                design_capacity_mwh: 52_500,
                design_capacity_kwh: 0.0525,
                full_charge_capacity_mwh: 48_825,
                full_charge_capacity_kwh: 0.0488,
                charge_percent: 88,
                health_percent: 93,
                wear_level_pct: 7,
                status: "Charging (AC)".to_string(),
                detail: "Baterai sangat sehat: 48.83 Wh (0.0488 kWh) dari 52.50 Wh (0.0525 kWh) design, 84 cycle.".to_string(),
            }),
            memory_diag: MemoryDiag {
                usage_percent: 42.0 + j * 2.0,
                used_gb: 6.7,
                available_gb: 9.3,
                memtest_status: "Pass".to_string(),
                memtest_errors: 0,
                memtest_bandwidth_mbps: 28_450.0,
                memtest_detail: "Quick MemTest pattern 0xAA/0x55/Random lulus 0 error.".to_string(),
                health_score: 96,
            },
            mobo_diag: MoboDiag {
                chipset_temp_c: 42.0,
                fan_rpm: 2100,
                pnp_error_count: 0,
                bios_status: "UEFI Secure Boot Active".to_string(),
                auto_check_status: "Normal".to_string(),
                detail: "Semua perangkat PCIe/USB/ACPI aktif tanpa kode error.".to_string(),
                health_score: 95,
            },
            network_diag: Some(NetworkDiag {
                connection_type: "WiFi".to_string(),
                adapter_name: "Intel(R) Wi-Fi 6E AX211 160MHz".to_string(),
                interface_alias: "Wi-Fi".to_string(),
                driver_version: "23.60.1.2".to_string(),
                driver_provider: "Intel Corporation".to_string(),
                link_speed_mbps: 1201,
                speed_label: "1.20 Gbps (1201 Mbps)".to_string(),
                is_gigabit_link: true,
                driver_supports_gigabit: true,
                wifi_standard: "WiFi 6E (802.11ax)".to_string(),
                wifi_ssid: "KAMPUS-DOSEN-5G".to_string(),
                wifi_band: "5 GHz".to_string(),
                wifi_signal_pct: 92,
                detail: "Driver mendukung WiFi 6E (802.11ax) 160MHz, link aktif 1201 Mbps (sinyal 92%).".to_string(),
            }),
            infra_diag: None,
        },
        "medium_pc" => TelemetryPayload {
            mac_address: mac.to_string(),
            reported_ip: ip.to_string(),
            subnet_cidr: subnet.to_string(),
            timestamp: ts,
            specs: HardwareSpecs {
                hostname: "PC-LOKET-TU03".to_string(),
                os_name: "Windows 10 Pro".to_string(),
                os_version: "22H2 (Build 19045)".to_string(),
                uptime_secs: 86_400,
                cpu: CpuSpec {
                    model: "Intel Core i5-10400".to_string(),
                    vendor: "GenuineIntel".to_string(),
                    cores: 6,
                    threads: 12,
                    base_clock_mhz: 2900,
                    max_clock_mhz: 4300,
                    architecture: "x86_64".to_string(),
                },
                memory: MemorySpec {
                    total_gb: 8.0,
                    memory_type: "DDR4".to_string(),
                    speed_mhz: 2666,
                    slots_used: 1,
                    slots_total: 2,
                    modules: vec![RamModule {
                        slot: "DIMM_A1".to_string(),
                        manufacturer: "Kingston".to_string(),
                        capacity_gb: 8.0,
                        speed_mhz: 2666,
                        memory_type: "DDR4".to_string(),
                        part_number: "KVR26N19S8/8".to_string(),
                    }],
                },
                gpus: vec![GpuSpec {
                    name: "Intel UHD Graphics 630".to_string(),
                    vendor: "Intel Corporation".to_string(),
                    is_external: false,
                    vram_mb: 1024,
                    driver_version: "30.0.101.1660".to_string(),
                }],
                motherboard: MotherboardSpec {
                    manufacturer: "ASUSTeK COMPUTER INC.".to_string(),
                    model: "PRIME H410M-E".to_string(),
                    serial_number: "201176841200912".to_string(),
                    bios_version: "1603".to_string(),
                    bios_date: "2022-03-18".to_string(),
                },
                storages: vec![
                    StorageSpec {
                        name: "SSD0".to_string(),
                        model: "WD Green 240GB SATA SSD".to_string(),
                        media_type: "SATA SSD".to_string(),
                        capacity_gb: 240.0,
                        interface: "SATA III".to_string(),
                        serial_number: "WDS240G2G0A-9821".to_string(),
                    },
                    StorageSpec {
                        name: "HDD1".to_string(),
                        model: "Seagate Barracuda 1TB".to_string(),
                        media_type: "HDD".to_string(),
                        capacity_gb: 1000.0,
                        interface: "SATA III".to_string(),
                        serial_number: "Z9A4K221".to_string(),
                    },
                ],
            },
            cpu_diag: CpuDiag {
                temperature_c: 74.0 + j * 2.0,
                usage_percent: 58.0 + j * 5.0,
                clock_mhz: 3600,
                status: "Hangat".to_string(),
                health_score: 68,
            },
            gpu_diags: vec![GpuDiag {
                name: "Intel UHD Graphics 630".to_string(),
                is_external: false,
                temperature_c: 64.0 + j,
                usage_percent: 34.0,
                vram_used_mb: 512,
                vram_total_mb: 1024,
                vga_test_result: "Pass".to_string(),
                vga_test_detail: "Onboard VGA test lulus, suhu sedikit meningkat.".to_string(),
                health_score: 76,
            }],
            power_diag: PowerDiag {
                psu_status: "Normal".to_string(),
                voltage_12v: 11.78,
                voltage_5v: 4.91,
                voltage_3v3: 3.26,
                vcore_v: 1.22,
                ac_online: true,
                voltage_fluctuation_pct: 2.8,
                detail: "Tegangan masih dalam toleransi ATX (±5%) namun mulai sedikit turun di rail 12V.".to_string(),
                health_score: 72,
            },
            storage_diags: vec![
                StorageDiag {
                    name: "Disk0 (SSD0)".to_string(),
                    model: "WD Green 240GB SATA SSD".to_string(),
                    media_type: "SATA SSD".to_string(),
                    smart_status: "Healthy".to_string(),
                    temperature_c: 44.0,
                    health_percent: 74,
                    used_percent: 82.0,
                    wear_level_pct: 26,
                    reallocated_sectors: 0,
                    detail: "Wear level 26%, kapasitas C: hampir penuh (82%).".to_string(),
                    capacity_gb: 240.0,
                    interface: "SATA III".to_string(),
                    serial_number: "WDS240G2G0A-9821".to_string(),
                    partitions: vec![PartitionDiag {
                        mount_point: "C:\\".to_string(),
                        volume_label: "Sistem TU".to_string(),
                        file_system: "NTFS".to_string(),
                        disk_name: "Disk0 (SSD0)".to_string(),
                        total_gb: 223.0,
                        used_gb: 182.9,
                        free_gb: 40.1,
                        used_percent: 82.0,
                    }],
                },
                StorageDiag {
                    name: "Disk1 (HDD1)".to_string(),
                    model: "Seagate Barracuda 1TB".to_string(),
                    media_type: "HDD".to_string(),
                    smart_status: "Caution".to_string(),
                    temperature_c: 46.0,
                    health_percent: 62,
                    used_percent: 67.0,
                    wear_level_pct: 38,
                    reallocated_sectors: 12,
                    detail: "Terdeteksi 12 reallocated sectors pada HDD data.".to_string(),
                    capacity_gb: 1000.0,
                    interface: "SATA III".to_string(),
                    serial_number: "Z9A4K221".to_string(),
                    partitions: vec![
                        PartitionDiag {
                            mount_point: "D:\\".to_string(),
                            volume_label: "Arsip Akademik".to_string(),
                            file_system: "NTFS".to_string(),
                            disk_name: "Disk1 (HDD1)".to_string(),
                            total_gb: 500.0,
                            used_gb: 375.0,
                            free_gb: 125.0,
                            used_percent: 75.0,
                        },
                        PartitionDiag {
                            mount_point: "E:\\".to_string(),
                            volume_label: "Backup Mahasiswa".to_string(),
                            file_system: "NTFS".to_string(),
                            disk_name: "Disk1 (HDD1)".to_string(),
                            total_gb: 431.0,
                            used_gb: 245.7,
                            free_gb: 185.3,
                            used_percent: 57.0,
                        },
                    ],
                },
            ],
            active_partitions: vec![
                PartitionDiag {
                    mount_point: "C:\\".to_string(),
                    volume_label: "Sistem TU".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (SSD0)".to_string(),
                    total_gb: 223.0,
                    used_gb: 182.9,
                    free_gb: 40.1,
                    used_percent: 82.0,
                },
                PartitionDiag {
                    mount_point: "D:\\".to_string(),
                    volume_label: "Arsip Akademik".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk1 (HDD1)".to_string(),
                    total_gb: 500.0,
                    used_gb: 375.0,
                    free_gb: 125.0,
                    used_percent: 75.0,
                },
                PartitionDiag {
                    mount_point: "E:\\".to_string(),
                    volume_label: "Backup Mahasiswa".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk1 (HDD1)".to_string(),
                    total_gb: 431.0,
                    used_gb: 245.7,
                    free_gb: 185.3,
                    used_percent: 57.0,
                },
            ],
            battery_diag: None,
            memory_diag: MemoryDiag {
                usage_percent: 78.0 + j * 3.0,
                used_gb: 6.24,
                available_gb: 1.76,
                memtest_status: "Pass".to_string(),
                memtest_errors: 0,
                memtest_bandwidth_mbps: 14_200.0,
                memtest_detail: "MemTest lulus 0 error, penggunaan RAM cukup tinggi (78%).".to_string(),
                health_score: 72,
            },
            mobo_diag: MoboDiag {
                chipset_temp_c: 54.0,
                fan_rpm: 1650,
                pnp_error_count: 1,
                bios_status: "Legacy/UEFI OK".to_string(),
                auto_check_status: "Warning".to_string(),
                detail: "1 perangkat USB/SMBus tidak memiliki driver optimal.".to_string(),
                health_score: 74,
            },
            network_diag: Some(NetworkDiag {
                connection_type: "LAN".to_string(),
                adapter_name: "Realtek PCIe GbE Family Controller".to_string(),
                interface_alias: "Ethernet".to_string(),
                driver_version: "10.68.815.2023".to_string(),
                driver_provider: "Realtek".to_string(),
                link_speed_mbps: 100,
                speed_label: "100 Mbps (Fast Ethernet)".to_string(),
                is_gigabit_link: false,
                driver_supports_gigabit: true,
                wifi_standard: String::new(),
                wifi_ssid: String::new(),
                wifi_band: String::new(),
                wifi_signal_pct: 0,
                detail: "PERHATIAN: Driver & NIC mendukung Gigabit (1 Gbps), tetapi link aktif hanya 100 Mbps. Cek kabel LAN (Cat5e/Cat6) atau port switch.".to_string(),
            }),
            infra_diag: None,
        },
        "medium_laptop" => TelemetryPayload {
            mac_address: mac.to_string(),
            reported_ip: ip.to_string(),
            subnet_cidr: subnet.to_string(),
            timestamp: ts,
            specs: HardwareSpecs {
                hostname: "LT-UPM-DEWI".to_string(),
                os_name: "Windows 11 Pro".to_string(),
                os_version: "23H2 (Build 22631)".to_string(),
                uptime_secs: 42_110,
                cpu: CpuSpec {
                    model: "AMD Ryzen 5 5500U".to_string(),
                    vendor: "AuthenticAMD".to_string(),
                    cores: 6,
                    threads: 12,
                    base_clock_mhz: 2100,
                    max_clock_mhz: 4000,
                    architecture: "x86_64".to_string(),
                },
                memory: MemorySpec {
                    total_gb: 8.0,
                    memory_type: "DDR4".to_string(),
                    speed_mhz: 3200,
                    slots_used: 2,
                    slots_total: 2,
                    modules: vec![
                        RamModule {
                            slot: "DIMM 0".to_string(),
                            manufacturer: "Micron".to_string(),
                            capacity_gb: 4.0,
                            speed_mhz: 3200,
                            memory_type: "DDR4".to_string(),
                            part_number: "4ATF51264HZ".to_string(),
                        },
                        RamModule {
                            slot: "DIMM 1".to_string(),
                            manufacturer: "Micron".to_string(),
                            capacity_gb: 4.0,
                            speed_mhz: 3200,
                            memory_type: "DDR4".to_string(),
                            part_number: "4ATF51264HZ".to_string(),
                        },
                    ],
                },
                gpus: vec![GpuSpec {
                    name: "AMD Radeon Vega 7 Graphics".to_string(),
                    vendor: "AMD".to_string(),
                    is_external: false,
                    vram_mb: 512,
                    driver_version: "31.0.21912.14".to_string(),
                }],
                motherboard: MotherboardSpec {
                    manufacturer: "HP".to_string(),
                    model: "HP ProBook 445 G8 (8861)".to_string(),
                    serial_number: "5CD2189KLM".to_string(),
                    bios_version: "T78 Ver. 01.14.00".to_string(),
                    bios_date: "2023-08-15".to_string(),
                },
                storages: vec![StorageSpec {
                    name: "NVMe0".to_string(),
                    model: "Kioxia BG4 256GB NVMe".to_string(),
                    media_type: "NVMe SSD".to_string(),
                    capacity_gb: 256.0,
                    interface: "PCIe Gen3 x4".to_string(),
                    serial_number: "KIOX-991023".to_string(),
                }],
            },
            cpu_diag: CpuDiag {
                temperature_c: 68.0 + j * 2.0,
                usage_percent: 46.0,
                clock_mhz: 2900,
                status: "Normal".to_string(),
                health_score: 76,
            },
            gpu_diags: vec![GpuDiag {
                name: "AMD Radeon Vega 7 Graphics".to_string(),
                is_external: false,
                temperature_c: 62.0,
                usage_percent: 25.0,
                vram_used_mb: 290,
                vram_total_mb: 512,
                vga_test_result: "Pass".to_string(),
                vga_test_detail: "Onboard Radeon test normal.".to_string(),
                health_score: 80,
            }],
            power_diag: PowerDiag {
                psu_status: "Normal".to_string(),
                voltage_12v: 11.95,
                voltage_5v: 4.98,
                voltage_3v3: 3.30,
                vcore_v: 1.15,
                ac_online: true,
                voltage_fluctuation_pct: 1.4,
                detail: "Adaptor AC normal.".to_string(),
                health_score: 84,
            },
            storage_diags: vec![StorageDiag {
                name: "Disk0 (NVMe0)".to_string(),
                model: "Kioxia BG4 256GB NVMe".to_string(),
                media_type: "NVMe SSD".to_string(),
                smart_status: "Healthy".to_string(),
                temperature_c: 47.0,
                health_percent: 78,
                used_percent: 79.0,
                wear_level_pct: 22,
                reallocated_sectors: 0,
                detail: "SMART Healthy, wear level 22%.".to_string(),
                capacity_gb: 256.0,
                interface: "PCIe Gen3 x4".to_string(),
                serial_number: "KIOX-991023".to_string(),
                partitions: vec![PartitionDiag {
                    mount_point: "C:\\".to_string(),
                    volume_label: "OS Audit".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (NVMe0)".to_string(),
                    total_gb: 238.0,
                    used_gb: 188.0,
                    free_gb: 50.0,
                    used_percent: 79.0,
                }],
            }],
            active_partitions: vec![PartitionDiag {
                mount_point: "C:\\".to_string(),
                volume_label: "OS Audit".to_string(),
                file_system: "NTFS".to_string(),
                disk_name: "Disk0 (NVMe0)".to_string(),
                total_gb: 238.0,
                used_gb: 188.0,
                free_gb: 50.0,
                used_percent: 79.0,
            }],
            battery_diag: Some(BatteryDiag {
                present: true,
                cycle_count: 462,
                design_capacity_mwh: 45_000,
                design_capacity_kwh: 0.0450,
                full_charge_capacity_mwh: 26_100,
                full_charge_capacity_kwh: 0.0261,
                charge_percent: 64,
                health_percent: 58,
                wear_level_pct: 42,
                status: "Wear Warning".to_string(),
                detail: "Baterai sudah aus 42%: 26.10 Wh (0.0261 kWh) tersisa dari 45.00 Wh (0.0450 kWh) design, 462 cycle.".to_string(),
            }),
            memory_diag: MemoryDiag {
                usage_percent: 72.0,
                used_gb: 5.76,
                available_gb: 2.24,
                memtest_status: "Pass".to_string(),
                memtest_errors: 0,
                memtest_bandwidth_mbps: 18_300.0,
                memtest_detail: "MemTest lulus 0 error.".to_string(),
                health_score: 76,
            },
            mobo_diag: MoboDiag {
                chipset_temp_c: 52.0,
                fan_rpm: 2800,
                pnp_error_count: 0,
                bios_status: "UEFI Active".to_string(),
                auto_check_status: "Normal".to_string(),
                detail: "Motherboard normal, kipas bekerja agak kencang.".to_string(),
                health_score: 78,
            },
            network_diag: Some(NetworkDiag {
                connection_type: "WiFi".to_string(),
                adapter_name: "Realtek 8822CE Wireless LAN 802.11ac PCI-E NIC".to_string(),
                interface_alias: "Wi-Fi".to_string(),
                driver_version: "2024.10.138.3".to_string(),
                driver_provider: "Realtek Semiconductor Corp.".to_string(),
                link_speed_mbps: 433,
                speed_label: "433 Mbps".to_string(),
                is_gigabit_link: false,
                driver_supports_gigabit: false,
                wifi_standard: "WiFi 5 (802.11ac)".to_string(),
                wifi_ssid: "UPM-OFFICE-5G".to_string(),
                wifi_band: "5 GHz".to_string(),
                wifi_signal_pct: 74,
                detail: "Terhubung via WiFi 5 (802.11ac) 5 GHz pada kecepatan 433 Mbps (sinyal 74%).".to_string(),
            }),
            infra_diag: None,
        },
        "low_pc" => TelemetryPayload {
            mac_address: mac.to_string(),
            reported_ip: ip.to_string(),
            subnet_cidr: subnet.to_string(),
            timestamp: ts,
            specs: HardwareSpecs {
                hostname: "PC-MULTIMEDIA-02".to_string(),
                os_name: "Windows 11 Pro".to_string(),
                os_version: "22H2 (Build 22621)".to_string(),
                uptime_secs: 154_200,
                cpu: CpuSpec {
                    model: "Intel Core i7-9700K".to_string(),
                    vendor: "GenuineIntel".to_string(),
                    cores: 8,
                    threads: 8,
                    base_clock_mhz: 3600,
                    max_clock_mhz: 4900,
                    architecture: "x86_64".to_string(),
                },
                memory: MemorySpec {
                    total_gb: 16.0,
                    memory_type: "DDR4".to_string(),
                    speed_mhz: 2666,
                    slots_used: 2,
                    slots_total: 4,
                    modules: vec![
                        RamModule {
                            slot: "DIMM_A2".to_string(),
                            manufacturer: "Corsair".to_string(),
                            capacity_gb: 8.0,
                            speed_mhz: 2666,
                            memory_type: "DDR4".to_string(),
                            part_number: "CMK16GX4M2A2666C16".to_string(),
                        },
                        RamModule {
                            slot: "DIMM_B2".to_string(),
                            manufacturer: "Corsair".to_string(),
                            capacity_gb: 8.0,
                            speed_mhz: 2666,
                            memory_type: "DDR4".to_string(),
                            part_number: "CMK16GX4M2A2666C16".to_string(),
                        },
                    ],
                },
                gpus: vec![
                    GpuSpec {
                        name: "Intel UHD Graphics 630".to_string(),
                        vendor: "Intel".to_string(),
                        is_external: false,
                        vram_mb: 1024,
                        driver_version: "30.0.101.1660".to_string(),
                    },
                    GpuSpec {
                        name: "NVIDIA GeForce GTX 1660 Super".to_string(),
                        vendor: "NVIDIA".to_string(),
                        is_external: true,
                        vram_mb: 6144,
                        driver_version: "551.86".to_string(),
                    },
                ],
                motherboard: MotherboardSpec {
                    manufacturer: "Gigabyte Technology Co., Ltd.".to_string(),
                    model: "Z390 UD".to_string(),
                    serial_number: "SN1938400123".to_string(),
                    bios_version: "F10".to_string(),
                    bios_date: "2021-11-05".to_string(),
                },
                storages: vec![StorageSpec {
                    name: "SSD0".to_string(),
                    model: "Kingston A400 480GB".to_string(),
                    media_type: "SATA SSD".to_string(),
                    capacity_gb: 480.0,
                    interface: "SATA III".to_string(),
                    serial_number: "50026B76831029".to_string(),
                }],
            },
            cpu_diag: CpuDiag {
                temperature_c: 88.0 + j * 2.0,
                usage_percent: 82.0,
                clock_mhz: 3200,
                status: "Overheat / Throttling".to_string(),
                health_score: 36,
            },
            gpu_diags: vec![
                GpuDiag {
                    name: "Intel UHD Graphics 630".to_string(),
                    is_external: false,
                    temperature_c: 68.0,
                    usage_percent: 10.0,
                    vram_used_mb: 256,
                    vram_total_mb: 1024,
                    vga_test_result: "Pass".to_string(),
                    vga_test_detail: "Onboard VGA normal.".to_string(),
                    health_score: 75,
                },
                GpuDiag {
                    name: "NVIDIA GeForce GTX 1660 Super".to_string(),
                    is_external: true,
                    temperature_c: 86.0 + j,
                    usage_percent: 78.0,
                    vram_used_mb: 5120,
                    vram_total_mb: 6144,
                    vga_test_result: "Warning".to_string(),
                    vga_test_detail: "Thermal throttling terdeteksi saat VGA stress test (86°C).".to_string(),
                    health_score: 42,
                },
            ],
            power_diag: PowerDiag {
                psu_status: "Tidak Stabil".to_string(),
                voltage_12v: 11.42,
                voltage_5v: 4.78,
                voltage_3v3: 3.16,
                vcore_v: 1.31,
                ac_online: true,
                voltage_fluctuation_pct: 6.4,
                detail: "Fluktuasi tegangan PSU 6.4% (rail 12V drop ke 11.42V saat beban tinggi).".to_string(),
                health_score: 40,
            },
            storage_diags: vec![StorageDiag {
                name: "Disk0 (SSD0)".to_string(),
                model: "Kingston A400 480GB".to_string(),
                media_type: "SATA SSD".to_string(),
                smart_status: "Caution".to_string(),
                temperature_c: 54.0,
                health_percent: 45,
                used_percent: 91.0,
                wear_level_pct: 55,
                reallocated_sectors: 4,
                detail: "SSD wear level 55%, ruang kosong < 10%.".to_string(),
                capacity_gb: 480.0,
                interface: "SATA III".to_string(),
                serial_number: "50026B76831029".to_string(),
                partitions: vec![
                    PartitionDiag {
                        mount_point: "C:\\".to_string(),
                        volume_label: "Windows Render".to_string(),
                        file_system: "NTFS".to_string(),
                        disk_name: "Disk0 (SSD0)".to_string(),
                        total_gb: 200.0,
                        used_gb: 178.0,
                        free_gb: 22.0,
                        used_percent: 89.0,
                    },
                    PartitionDiag {
                        mount_point: "D:\\".to_string(),
                        volume_label: "Project Video".to_string(),
                        file_system: "NTFS".to_string(),
                        disk_name: "Disk0 (SSD0)".to_string(),
                        total_gb: 247.0,
                        used_gb: 229.7,
                        free_gb: 17.3,
                        used_percent: 93.0,
                    },
                ],
            }],
            active_partitions: vec![
                PartitionDiag {
                    mount_point: "C:\\".to_string(),
                    volume_label: "Windows Render".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (SSD0)".to_string(),
                    total_gb: 200.0,
                    used_gb: 178.0,
                    free_gb: 22.0,
                    used_percent: 89.0,
                },
                PartitionDiag {
                    mount_point: "D:\\".to_string(),
                    volume_label: "Project Video".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (SSD0)".to_string(),
                    total_gb: 247.0,
                    used_gb: 229.7,
                    free_gb: 17.3,
                    used_percent: 93.0,
                },
            ],
            battery_diag: None,
            memory_diag: MemoryDiag {
                usage_percent: 84.0,
                used_gb: 13.4,
                available_gb: 2.6,
                memtest_status: "Warning".to_string(),
                memtest_errors: 1,
                memtest_bandwidth_mbps: 16_800.0,
                memtest_detail: "Terdeteksi 1 soft-error pada pola stress test memori.".to_string(),
                health_score: 48,
            },
            mobo_diag: MoboDiag {
                chipset_temp_c: 68.0,
                fan_rpm: 950,
                pnp_error_count: 2,
                bios_status: "UEFI Active".to_string(),
                auto_check_status: "Warning".to_string(),
                detail: "Kipas casing melambat (950 RPM), chipset panas (68°C).".to_string(),
                health_score: 46,
            },
            network_diag: Some(NetworkDiag {
                connection_type: "LAN".to_string(),
                adapter_name: "Realtek PCIe GbE Family Controller".to_string(),
                interface_alias: "Ethernet".to_string(),
                driver_version: "10.64.524.2023".to_string(),
                driver_provider: "Realtek".to_string(),
                link_speed_mbps: 1000,
                speed_label: "1 Gbps (Gigabit)".to_string(),
                is_gigabit_link: true,
                driver_supports_gigabit: true,
                wifi_standard: String::new(),
                wifi_ssid: String::new(),
                wifi_band: String::new(),
                wifi_signal_pct: 0,
                detail: "Koneksi LAN optimal 1 Gbps (Gigabit) — driver & hardware Gigabit aktif penuh.".to_string(),
            }),
            infra_diag: None,
        },
        "emergency_pc" => TelemetryPayload {
            mac_address: mac.to_string(),
            reported_ip: ip.to_string(),
            subnet_cidr: subnet.to_string(),
            timestamp: ts,
            specs: HardwareSpecs {
                hostname: "PC-ARSIP-KEU06".to_string(),
                os_name: "Windows 10 Pro".to_string(),
                os_version: "21H2 (Build 19044)".to_string(),
                uptime_secs: 3_120,
                cpu: CpuSpec {
                    model: "Intel Core i3-7100".to_string(),
                    vendor: "GenuineIntel".to_string(),
                    cores: 2,
                    threads: 4,
                    base_clock_mhz: 3900,
                    max_clock_mhz: 3900,
                    architecture: "x86_64".to_string(),
                },
                memory: MemorySpec {
                    total_gb: 4.0,
                    memory_type: "DDR4".to_string(),
                    speed_mhz: 2133,
                    slots_used: 1,
                    slots_total: 2,
                    modules: vec![RamModule {
                        slot: "DIMM_A1".to_string(),
                        manufacturer: "V-GeN".to_string(),
                        capacity_gb: 4.0,
                        speed_mhz: 2133,
                        memory_type: "DDR4".to_string(),
                        part_number: "VGEN-4G-2133".to_string(),
                    }],
                },
                gpus: vec![GpuSpec {
                    name: "Intel HD Graphics 630".to_string(),
                    vendor: "Intel".to_string(),
                    is_external: false,
                    vram_mb: 512,
                    driver_version: "27.20.100.8681".to_string(),
                }],
                motherboard: MotherboardSpec {
                    manufacturer: "MSI".to_string(),
                    model: "H110M PRO-VD PLUS".to_string(),
                    serial_number: "MS7A15-00921".to_string(),
                    bios_version: "1.90".to_string(),
                    bios_date: "2018-06-22".to_string(),
                },
                storages: vec![StorageSpec {
                    name: "HDD0".to_string(),
                    model: "WDC WD5000AAKX 500GB".to_string(),
                    media_type: "HDD".to_string(),
                    capacity_gb: 500.0,
                    interface: "SATA III".to_string(),
                    serial_number: "WD-WCC2E81920".to_string(),
                }],
            },
            cpu_diag: CpuDiag {
                temperature_c: 94.0 + j,
                usage_percent: 96.0,
                clock_mhz: 2100,
                status: "KRITIS — Overheat".to_string(),
                health_score: 20,
            },
            gpu_diags: vec![GpuDiag {
                name: "Intel HD Graphics 630".to_string(),
                is_external: false,
                temperature_c: 82.0,
                usage_percent: 88.0,
                vram_used_mb: 490,
                vram_total_mb: 512,
                vga_test_result: "Fail".to_string(),
                vga_test_detail: "Driver display crash/TDR timeout saat VGA test.".to_string(),
                health_score: 28,
            }],
            power_diag: PowerDiag {
                psu_status: "Kritis / Drop".to_string(),
                voltage_12v: 10.92,
                voltage_5v: 4.52,
                voltage_3v3: 2.98,
                vcore_v: 1.42,
                ac_online: true,
                voltage_fluctuation_pct: 11.8,
                detail: "BAHAYA: Tegangan PSU drop jauh di bawah batas ATX (12V=10.92V). Risiko merusak motherboard & HDD!".to_string(),
                health_score: 18,
            },
            storage_diags: vec![StorageDiag {
                name: "Disk0 (HDD0)".to_string(),
                model: "WDC WD5000AAKX 500GB".to_string(),
                media_type: "HDD".to_string(),
                smart_status: "Critical".to_string(),
                temperature_c: 58.0,
                health_percent: 16,
                used_percent: 95.0,
                wear_level_pct: 84,
                reallocated_sectors: 248,
                detail: "SMART CRITICAL: 248 bad/reallocated sectors! Segera backup data.".to_string(),
                capacity_gb: 500.0,
                interface: "SATA III".to_string(),
                serial_number: "WD-WCC2E81920".to_string(),
                partitions: vec![
                    PartitionDiag {
                        mount_point: "C:\\".to_string(),
                        volume_label: "Windows Keuangan".to_string(),
                        file_system: "NTFS".to_string(),
                        disk_name: "Disk0 (HDD0)".to_string(),
                        total_gb: 160.0,
                        used_gb: 152.0,
                        free_gb: 8.0,
                        used_percent: 95.0,
                    },
                    PartitionDiag {
                        mount_point: "D:\\".to_string(),
                        volume_label: "Data Arsip".to_string(),
                        file_system: "NTFS".to_string(),
                        disk_name: "Disk0 (HDD0)".to_string(),
                        total_gb: 305.0,
                        used_gb: 289.8,
                        free_gb: 15.2,
                        used_percent: 95.0,
                    },
                ],
            }],
            active_partitions: vec![
                PartitionDiag {
                    mount_point: "C:\\".to_string(),
                    volume_label: "Windows Keuangan".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (HDD0)".to_string(),
                    total_gb: 160.0,
                    used_gb: 152.0,
                    free_gb: 8.0,
                    used_percent: 95.0,
                },
                PartitionDiag {
                    mount_point: "D:\\".to_string(),
                    volume_label: "Data Arsip".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (HDD0)".to_string(),
                    total_gb: 305.0,
                    used_gb: 289.8,
                    free_gb: 15.2,
                    used_percent: 95.0,
                },
            ],
            battery_diag: None,
            memory_diag: MemoryDiag {
                usage_percent: 95.0,
                used_gb: 3.8,
                available_gb: 0.2,
                memtest_status: "Fail".to_string(),
                memtest_errors: 14,
                memtest_bandwidth_mbps: 7_400.0,
                memtest_detail: "MemTest GAGAL: 14 error bit-flip terdeteksi pada modul DIMM_A1.".to_string(),
                health_score: 22,
            },
            mobo_diag: MoboDiag {
                chipset_temp_c: 79.0,
                fan_rpm: 0,
                pnp_error_count: 5,
                bios_status: "CMOS Battery Low".to_string(),
                auto_check_status: "Critical".to_string(),
                detail: "Kipas CPU/System terbaca 0 RPM, 5 error perangkat PnP, baterai CMOS lemah.".to_string(),
                health_score: 24,
            },
            network_diag: Some(NetworkDiag {
                connection_type: "LAN".to_string(),
                adapter_name: "Realtek PCIe FE Family Controller".to_string(),
                interface_alias: "Ethernet".to_string(),
                driver_version: "10.35.510.2019".to_string(),
                driver_provider: "Realtek".to_string(),
                link_speed_mbps: 100,
                speed_label: "100 Mbps (Fast Ethernet)".to_string(),
                is_gigabit_link: false,
                driver_supports_gigabit: false,
                wifi_standard: String::new(),
                wifi_ssid: String::new(),
                wifi_band: String::new(),
                wifi_signal_pct: 0,
                detail: "NIC/Driver hanya mendukung Fast Ethernet 100 Mbps (belum mendukung Gigabit 1 Gbps).".to_string(),
            }),
            infra_diag: None,
        },
        _ => TelemetryPayload {
            mac_address: mac.to_string(),
            reported_ip: ip.to_string(),
            subnet_cidr: subnet.to_string(),
            timestamp: ts,
            specs: HardwareSpecs {
                hostname: "WS-LAB1-01".to_string(),
                os_name: "Windows 11 Pro".to_string(),
                os_version: "23H2 (Build 22631)".to_string(),
                uptime_secs: 34_800,
                cpu: CpuSpec {
                    model: "Intel Core i7-13700".to_string(),
                    vendor: "GenuineIntel".to_string(),
                    cores: 16,
                    threads: 24,
                    base_clock_mhz: 2100,
                    max_clock_mhz: 5200,
                    architecture: "x86_64".to_string(),
                },
                memory: MemorySpec {
                    total_gb: 32.0,
                    memory_type: "DDR5".to_string(),
                    speed_mhz: 4800,
                    slots_used: 2,
                    slots_total: 4,
                    modules: vec![
                        RamModule {
                            slot: "DIMM_A2".to_string(),
                            manufacturer: "Kingston".to_string(),
                            capacity_gb: 16.0,
                            speed_mhz: 4800,
                            memory_type: "DDR5".to_string(),
                            part_number: "KF548C38BB-16".to_string(),
                        },
                        RamModule {
                            slot: "DIMM_B2".to_string(),
                            manufacturer: "Kingston".to_string(),
                            capacity_gb: 16.0,
                            speed_mhz: 4800,
                            memory_type: "DDR5".to_string(),
                            part_number: "KF548C38BB-16".to_string(),
                        },
                    ],
                },
                gpus: vec![
                    GpuSpec {
                        name: "Intel UHD Graphics 770".to_string(),
                        vendor: "Intel Corporation".to_string(),
                        is_external: false,
                        vram_mb: 1024,
                        driver_version: "31.0.101.5333".to_string(),
                    },
                    GpuSpec {
                        name: "NVIDIA GeForce RTX 4060".to_string(),
                        vendor: "NVIDIA".to_string(),
                        is_external: true,
                        vram_mb: 8192,
                        driver_version: "560.94".to_string(),
                    },
                ],
                motherboard: MotherboardSpec {
                    manufacturer: "ASUSTeK COMPUTER INC.".to_string(),
                    model: "TUF GAMING B760M-PLUS WIFI".to_string(),
                    serial_number: "23051908230144".to_string(),
                    bios_version: "1645".to_string(),
                    bios_date: "2024-06-10".to_string(),
                },
                storages: vec![
                    StorageSpec {
                        name: "NVMe0".to_string(),
                        model: "Samsung 980 PRO 1TB NVMe".to_string(),
                        media_type: "NVMe SSD".to_string(),
                        capacity_gb: 1000.0,
                        interface: "PCIe Gen4 x4".to_string(),
                        serial_number: "S5GXNX0R801122".to_string(),
                    },
                    StorageSpec {
                        name: "SSD1".to_string(),
                        model: "Crucial MX500 1TB".to_string(),
                        media_type: "SATA SSD".to_string(),
                        capacity_gb: 1000.0,
                        interface: "SATA III".to_string(),
                        serial_number: "CT1000MX500SSD1".to_string(),
                    },
                ],
            },
            cpu_diag: CpuDiag {
                temperature_c: 44.0 + j * 2.0,
                usage_percent: 18.0 + j * 3.0,
                clock_mhz: 3800,
                status: "Normal".to_string(),
                health_score: 96,
            },
            gpu_diags: vec![
                GpuDiag {
                    name: "Intel UHD Graphics 770".to_string(),
                    is_external: false,
                    temperature_c: 40.0,
                    usage_percent: 4.0,
                    vram_used_mb: 180,
                    vram_total_mb: 1024,
                    vga_test_result: "Pass".to_string(),
                    vga_test_detail: "Onboard display engine & QuickSync lulus.".to_string(),
                    health_score: 98,
                },
                GpuDiag {
                    name: "NVIDIA GeForce RTX 4060".to_string(),
                    is_external: true,
                    temperature_c: 49.0 + j,
                    usage_percent: 24.0,
                    vram_used_mb: 1840,
                    vram_total_mb: 8192,
                    vga_test_result: "Pass".to_string(),
                    vga_test_detail: "External GPU CUDA/DirectX stress & VRAM check lulus 100%.".to_string(),
                    health_score: 95,
                },
            ],
            power_diag: PowerDiag {
                psu_status: "Normal".to_string(),
                voltage_12v: 12.04,
                voltage_5v: 5.02,
                voltage_3v3: 3.32,
                vcore_v: 1.12,
                ac_online: true,
                voltage_fluctuation_pct: 0.5,
                detail: "PSU 650W 80+ Gold sangat stabil di seluruh rail tegangan.".to_string(),
                health_score: 97,
            },
            storage_diags: vec![
                StorageDiag {
                    name: "Disk0 (NVMe0)".to_string(),
                    model: "Samsung 980 PRO 1TB NVMe".to_string(),
                    media_type: "NVMe SSD".to_string(),
                    smart_status: "Healthy".to_string(),
                    temperature_c: 38.0,
                    health_percent: 98,
                    used_percent: 38.0,
                    wear_level_pct: 2,
                    reallocated_sectors: 0,
                    detail: "SMART Healthy — NVMe PCIe 4.0 optimal.".to_string(),
                    capacity_gb: 1000.0,
                    interface: "PCIe Gen4 x4".to_string(),
                    serial_number: "S5GXNX0R801122".to_string(),
                    partitions: vec![
                        PartitionDiag {
                            mount_point: "C:\\".to_string(),
                            volume_label: "Windows Workstation".to_string(),
                            file_system: "NTFS".to_string(),
                            disk_name: "Disk0 (NVMe0)".to_string(),
                            total_gb: 350.0,
                            used_gb: 147.0,
                            free_gb: 203.0,
                            used_percent: 42.0,
                        },
                        PartitionDiag {
                            mount_point: "D:\\".to_string(),
                            volume_label: "Software CAD".to_string(),
                            file_system: "NTFS".to_string(),
                            disk_name: "Disk0 (NVMe0)".to_string(),
                            total_gb: 580.0,
                            used_gb: 203.0,
                            free_gb: 377.0,
                            used_percent: 35.0,
                        },
                    ],
                },
                StorageDiag {
                    name: "Disk1 (SSD1)".to_string(),
                    model: "Crucial MX500 1TB".to_string(),
                    media_type: "SATA SSD".to_string(),
                    smart_status: "Healthy".to_string(),
                    temperature_c: 34.0,
                    health_percent: 95,
                    used_percent: 51.0,
                    wear_level_pct: 5,
                    reallocated_sectors: 0,
                    detail: "SMART Healthy — 0 bad sectors.".to_string(),
                    capacity_gb: 1000.0,
                    interface: "SATA III".to_string(),
                    serial_number: "CT1000MX500SSD1".to_string(),
                    partitions: vec![
                        PartitionDiag {
                            mount_point: "E:\\".to_string(),
                            volume_label: "Dataset Lab".to_string(),
                            file_system: "NTFS".to_string(),
                            disk_name: "Disk1 (SSD1)".to_string(),
                            total_gb: 500.0,
                            used_gb: 310.0,
                            free_gb: 190.0,
                            used_percent: 62.0,
                        },
                        PartitionDiag {
                            mount_point: "F:\\".to_string(),
                            volume_label: "Backup VM".to_string(),
                            file_system: "NTFS".to_string(),
                            disk_name: "Disk1 (SSD1)".to_string(),
                            total_gb: 431.0,
                            used_gb: 163.8,
                            free_gb: 267.2,
                            used_percent: 38.0,
                        },
                    ],
                },
            ],
            active_partitions: vec![
                PartitionDiag {
                    mount_point: "C:\\".to_string(),
                    volume_label: "Windows Workstation".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (NVMe0)".to_string(),
                    total_gb: 350.0,
                    used_gb: 147.0,
                    free_gb: 203.0,
                    used_percent: 42.0,
                },
                PartitionDiag {
                    mount_point: "D:\\".to_string(),
                    volume_label: "Software CAD".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk0 (NVMe0)".to_string(),
                    total_gb: 580.0,
                    used_gb: 203.0,
                    free_gb: 377.0,
                    used_percent: 35.0,
                },
                PartitionDiag {
                    mount_point: "E:\\".to_string(),
                    volume_label: "Dataset Lab".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk1 (SSD1)".to_string(),
                    total_gb: 500.0,
                    used_gb: 310.0,
                    free_gb: 190.0,
                    used_percent: 62.0,
                },
                PartitionDiag {
                    mount_point: "F:\\".to_string(),
                    volume_label: "Backup VM".to_string(),
                    file_system: "NTFS".to_string(),
                    disk_name: "Disk1 (SSD1)".to_string(),
                    total_gb: 431.0,
                    used_gb: 163.8,
                    free_gb: 267.2,
                    used_percent: 38.0,
                },
            ],
            battery_diag: None,
            memory_diag: MemoryDiag {
                usage_percent: 28.0 + j * 2.0,
                used_gb: 8.96,
                available_gb: 23.04,
                memtest_status: "Pass".to_string(),
                memtest_errors: 0,
                memtest_bandwidth_mbps: 36_200.0,
                memtest_detail: "MemTest Dual-Channel DDR5 lulus 0 error.".to_string(),
                health_score: 97,
            },
            mobo_diag: MoboDiag {
                chipset_temp_c: 41.0,
                fan_rpm: 1420,
                pnp_error_count: 0,
                bios_status: "UEFI Secure Boot Active".to_string(),
                auto_check_status: "Normal".to_string(),
                detail: "Motherboard sehat: sensor, fan, PCIe, dan VRM dalam kondisi prima.".to_string(),
                health_score: 96,
            },
            network_diag: Some(NetworkDiag {
                connection_type: "LAN".to_string(),
                adapter_name: "Intel(R) Ethernet Controller (3) I225-V".to_string(),
                interface_alias: "Ethernet".to_string(),
                driver_version: "2.1.4.2".to_string(),
                driver_provider: "Intel".to_string(),
                link_speed_mbps: 1000,
                speed_label: "1 Gbps (Gigabit)".to_string(),
                is_gigabit_link: true,
                driver_supports_gigabit: true,
                wifi_standard: String::new(),
                wifi_ssid: String::new(),
                wifi_band: String::new(),
                wifi_signal_pct: 0,
                detail: "Koneksi LAN optimal 1 Gbps (Gigabit) — driver Intel I225-V mendukung hingga 2.5 Gbps.".to_string(),
            }),
            infra_diag: None,
        },
    }
}
