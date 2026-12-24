use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::{DateTime, Duration, Utc};
use diagnode_shared::{
    evaluate_overall_health, ip_in_cidr, normalize_mac, AdoptDeviceRequest, AgentRecoveryTask,
    AgentShieldInstructions, BulkAdoptRequest, CreateNetworkConfigRequest, CreateSiteGroupRequest,
    CreateUserRequest, DashboardStats, DeviceLogEntry, DeviceRecord, DeviceShieldRequest,
    DeviceType, GlobalLogEntry, HealthCategory, LoginResponse, NetworkConfig,
    OverallHealthSummary, RegisterDeviceRequest, ShieldConfig, SiteGroup, TelemetryHistoryPoint,
    TelemetryPayload, UpdateDeviceRequest, UpdateShieldConfigRequest, UpdateUserRequest, UserInfo,
    UserRole,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &str) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS network_blocks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                cidr TEXT NOT NULL UNIQUE,
                description TEXT NOT NULL,
                mikrotik_dhcp_server TEXT NOT NULL DEFAULT 'dhcp1',
                gateway_ip TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS sites (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                category TEXT NOT NULL DEFAULT 'Fakultas',
                code TEXT NOT NULL DEFAULT '',
                description TEXT NOT NULL DEFAULT '',
                default_subnet TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS devices (
                id TEXT PRIMARY KEY,
                mac_address TEXT NOT NULL UNIQUE,
                static_ip TEXT NOT NULL,
                last_reported_ip TEXT,
                operator_name TEXT NOT NULL,
                department TEXT NOT NULL,
                location TEXT NOT NULL,
                device_type TEXT NOT NULL,
                network_block TEXT NOT NULL,
                notes TEXT NOT NULL DEFAULT '',
                adopted INTEGER NOT NULL DEFAULT 1,
                last_seen TEXT,
                created_at TEXT NOT NULL,
                latest_telemetry_json TEXT,
                latest_health_json TEXT
            );

            CREATE TABLE IF NOT EXISTS telemetry_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                device_mac TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                overall_score INTEGER NOT NULL,
                cpu_temp_c REAL NOT NULL,
                cpu_usage_pct REAL NOT NULL,
                memory_usage_pct REAL NOT NULL,
                gpu_temp_c REAL NOT NULL,
                power_health INTEGER NOT NULL,
                storage_health INTEGER NOT NULL,
                FOREIGN KEY (device_mac) REFERENCES devices(mac_address) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_history_mac_ts
                ON telemetry_history(device_mac, timestamp DESC);

            CREATE TABLE IF NOT EXISTS device_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                device_mac TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                level TEXT NOT NULL,
                category TEXT NOT NULL,
                message TEXT NOT NULL,
                FOREIGN KEY (device_mac) REFERENCES devices(mac_address) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_logs_mac_ts
                ON device_logs(device_mac, id DESC);

            CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                username TEXT NOT NULL UNIQUE,
                full_name TEXT NOT NULL,
                password_hash TEXT NOT NULL,
                role TEXT NOT NULL CHECK(role IN ('admin', 'teknisi')),
                active INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                last_login TEXT
            );

            CREATE TABLE IF NOT EXISTS sessions (
                token TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                created_at TEXT NOT NULL,
                expires_at TEXT NOT NULL,
                FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS forgotten_devices (
                mac_address TEXT PRIMARY KEY,
                forgotten_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS shield_config (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                custom_blacklist TEXT NOT NULL DEFAULT '',
                custom_whitelist TEXT NOT NULL DEFAULT ''
            );
            INSERT OR IGNORE INTO shield_config (id, custom_blacklist, custom_whitelist) VALUES (1, '', '');
            ",
        )?;

        // Safe migrations for existing SQLite databases
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN adopted INTEGER NOT NULL DEFAULT 1",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN probe_mode TEXT NOT NULL DEFAULT 'ping'",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN snmp_community TEXT NOT NULL DEFAULT 'public'",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN down_mute_note TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN device_model TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN ssh_username TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN ssh_password TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN auto_reboot_enabled INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN auto_reboot_interval_days INTEGER NOT NULL DEFAULT 7",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN last_auto_reboot_at TEXT",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN auto_reboot_time TEXT NOT NULL DEFAULT '03:00'",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN status_changed_at TEXT",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN shield_adblock INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN shield_defender_guard INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN pending_scan INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE devices ADD COLUMN pending_recovery_json TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE users ADD COLUMN avatar_url TEXT NOT NULL DEFAULT ''",
            [],
        );

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn list_sites(&self) -> rusqlite::Result<Vec<SiteGroup>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, category, code, description, default_subnet FROM sites ORDER BY category ASC, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SiteGroup {
                id: row.get(0)?,
                name: row.get(1)?,
                category: row.get(2)?,
                code: row.get(3)?,
                description: row.get(4)?,
                default_subnet: row.get(5)?,
            })
        })?;
        rows.collect()
    }

    pub fn add_site(&self, req: &CreateSiteGroupRequest) -> Result<SiteGroup, String> {
        let name = req.name.trim();
        if name.is_empty() {
            return Err("Nama Site / Group wajib diisi".to_string());
        }
        let category = if req.category.trim().is_empty() {
            "Fakultas"
        } else {
            req.category.trim()
        };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO sites (name, category, code, description, default_subnet) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                name,
                category,
                req.code.trim(),
                req.description.trim(),
                req.default_subnet.trim()
            ],
        )
        .map_err(|e| format!("Gagal menambah Site / Group (nama mungkin sudah ada): {e}"))?;
        let id = conn.last_insert_rowid();
        Ok(SiteGroup {
            id,
            name: name.to_string(),
            category: category.to_string(),
            code: req.code.trim().to_string(),
            description: req.description.trim().to_string(),
            default_subnet: req.default_subnet.trim().to_string(),
        })
    }

    pub fn delete_site(&self, id: i64) -> rusqlite::Result<usize> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM sites WHERE id = ?1", params![id])
    }

    pub fn is_empty(&self) -> rusqlite::Result<bool> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM devices", [], |r| r.get(0))?;
        Ok(count == 0)
    }

    pub fn list_networks(&self) -> rusqlite::Result<Vec<NetworkConfig>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, cidr, description, mikrotik_dhcp_server, gateway_ip FROM network_blocks ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(NetworkConfig {
                id: row.get(0)?,
                cidr: row.get(1)?,
                description: row.get(2)?,
                mikrotik_dhcp_server: row.get(3)?,
                gateway_ip: row.get(4)?,
            })
        })?;
        rows.collect()
    }

    pub fn add_network(&self, req: &CreateNetworkConfigRequest) -> rusqlite::Result<NetworkConfig> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO network_blocks (cidr, description, mikrotik_dhcp_server, gateway_ip) VALUES (?1, ?2, ?3, ?4)",
            params![
                req.cidr.trim(),
                req.description.trim(),
                req.mikrotik_dhcp_server.trim(),
                req.gateway_ip.trim()
            ],
        )?;
        let id = conn.last_insert_rowid();
        Ok(NetworkConfig {
            id,
            cidr: req.cidr.trim().to_string(),
            description: req.description.trim().to_string(),
            mikrotik_dhcp_server: req.mikrotik_dhcp_server.trim().to_string(),
            gateway_ip: req.gateway_ip.trim().to_string(),
        })
    }

    pub fn delete_network(&self, id: i64) -> rusqlite::Result<usize> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM network_blocks WHERE id = ?1", params![id])
    }

    pub fn register_device(&self, req: &RegisterDeviceRequest) -> Result<DeviceRecord, String> {
        let mac = normalize_mac(&req.mac_address);
        if mac.len() != 17 {
            return Err("Format MAC Address tidak valid (contoh: AA:BB:CC:DD:EE:FF)".to_string());
        }
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();

        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "DELETE FROM forgotten_devices WHERE mac_address = ?1",
            params![mac],
        );
        let probe_mode = if req.probe_mode.trim().is_empty() {
            "ping"
        } else {
            req.probe_mode.trim()
        };
        let snmp_comm = if req.snmp_community.trim().is_empty() {
            "public"
        } else {
            req.snmp_community.trim()
        };
        let auto_days = req.auto_reboot_interval_days.clamp(1, 365);
        let auto_time = if req.auto_reboot_time.trim().is_empty() {
            "03:00"
        } else {
            req.auto_reboot_time.trim()
        };
        conn.execute(
            "INSERT INTO devices (
                id, mac_address, static_ip, operator_name, department, location,
                device_type, network_block, notes, probe_mode, snmp_community, device_model,
                ssh_username, ssh_password, auto_reboot_enabled, auto_reboot_interval_days, auto_reboot_time, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                id,
                mac,
                req.static_ip.trim(),
                req.operator_name.trim(),
                req.department.trim(),
                req.location.trim(),
                req.device_type.as_str(),
                req.network_block.trim(),
                req.notes.trim(),
                probe_mode,
                snmp_comm,
                req.device_model.trim(),
                req.ssh_username.trim(),
                req.ssh_password.trim(),
                if req.auto_reboot_enabled { 1 } else { 0 },
                auto_days as i64,
                auto_time,
                now.to_rfc3339()
            ],
        )
        .map_err(|e| format!("Gagal mendaftarkan perangkat (MAC mungkin sudah terdaftar): {e}"))?;

        drop(conn);
        self.get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan setelah registrasi".to_string())
    }

    pub fn update_device(
        &self,
        mac_raw: &str,
        req: &UpdateDeviceRequest,
    ) -> Result<DeviceRecord, String> {
        let mac = normalize_mac(mac_raw);
        let existing = self
            .get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())?;

        let static_ip = req
            .static_ip
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.static_ip);
        let operator_name = req
            .operator_name
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.operator_name);
        let department = req
            .department
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.department);
        let location = req
            .location
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.location);
        let device_type = req
            .device_type
            .as_ref()
            .unwrap_or(&existing.device_type)
            .as_str();
        let network_block = req
            .network_block
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.network_block);
        let notes = req
            .notes
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.notes);
        let probe_mode = req
            .probe_mode
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&existing.probe_mode);
        let snmp_community = req
            .snmp_community
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&existing.snmp_community);
        let device_model = req
            .device_model
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.device_model);
        let ssh_username = req
            .ssh_username
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.ssh_username);
        let ssh_password = match req.ssh_password.as_deref() {
            Some(p) if !p.is_empty() => p,
            _ => &existing.ssh_password,
        };
        let auto_reboot_enabled = req
            .auto_reboot_enabled
            .unwrap_or(existing.auto_reboot_enabled);
        let auto_reboot_interval_days = req
            .auto_reboot_interval_days
            .unwrap_or(existing.auto_reboot_interval_days)
            .clamp(1, 365);
        let auto_reboot_time = req
            .auto_reboot_time
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&existing.auto_reboot_time);

        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE devices SET
                static_ip = ?1,
                operator_name = ?2,
                department = ?3,
                location = ?4,
                device_type = ?5,
                network_block = ?6,
                notes = ?7,
                probe_mode = ?8,
                snmp_community = ?9,
                device_model = ?10,
                ssh_username = ?11,
                ssh_password = ?12,
                auto_reboot_enabled = ?13,
                auto_reboot_interval_days = ?14,
                auto_reboot_time = ?15
             WHERE mac_address = ?16",
            params![
                static_ip,
                operator_name,
                department,
                location,
                device_type,
                network_block,
                notes,
                probe_mode,
                snmp_community,
                device_model,
                ssh_username,
                ssh_password,
                if auto_reboot_enabled { 1 } else { 0 },
                auto_reboot_interval_days as i64,
                auto_reboot_time,
                mac
            ],
        )
        .map_err(|e| format!("Gagal memperbarui perangkat: {e}"))?;

        drop(conn);
        self.get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())
    }

    pub fn mark_auto_rebooted(&self, mac_raw: &str) -> rusqlite::Result<usize> {
        let mac = normalize_mac(mac_raw);
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE devices SET last_auto_reboot_at = ?1 WHERE mac_address = ?2",
            params![now, mac],
        )
    }

    pub fn delete_device(&self, mac_raw: &str) -> rusqlite::Result<usize> {
        let mac = normalize_mac(mac_raw);
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM devices WHERE mac_address = ?1", params![mac])
    }

    /// Forget (unbind) a device: remove from monitoring list and ignore future heartbeats from its MAC
    /// until explicitly re-registered.
    pub fn set_down_mute_note(&self, mac_raw: &str, note: &str) -> Result<DeviceRecord, String> {
        let mac = normalize_mac(mac_raw);
        let trimmed = note.trim();
        {
            let conn = self.conn.lock().unwrap();
            let updated = conn
                .execute(
                    "UPDATE devices SET down_mute_note = ?1 WHERE mac_address = ?2",
                    params![trimmed, mac],
                )
                .map_err(|e| e.to_string())?;
            if updated == 0 {
                return Err("Perangkat tidak ditemukan".to_string());
            }
        }
        let _ = self.append_device_log(
            &mac,
            "INFO",
            "AGENT",
            &format!("Notifikasi DOWN dihentikan dengan catatan: {}", trimmed),
        );
        self.get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())
    }

    pub fn forget_device(&self, mac_raw: &str) -> rusqlite::Result<usize> {
        let mac = normalize_mac(mac_raw);
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        let deleted = conn.execute("DELETE FROM devices WHERE mac_address = ?1", params![mac])?;
        if deleted > 0 {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO forgotten_devices (mac_address, forgotten_at) VALUES (?1, ?2)",
                params![mac, now],
            );
        }
        Ok(deleted)
    }

    pub fn is_forgotten(&self, mac_raw: &str) -> bool {
        let mac = normalize_mac(mac_raw);
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT 1 FROM forgotten_devices WHERE mac_address = ?1",
            params![mac],
            |_| Ok(true),
        )
        .unwrap_or(false)
    }

    pub fn adopt_device(
        &self,
        mac_raw: &str,
        req: &AdoptDeviceRequest,
    ) -> Result<DeviceRecord, String> {
        let mac = normalize_mac(mac_raw);
        let existing = self
            .get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())?;
        if existing.adopted {
            return Err("Perangkat ini sudah di-adopt sebelumnya.".to_string());
        }
        if req.operator_name.trim().is_empty() {
            return Err("Nama operator wajib diisi saat proses Adopt.".to_string());
        }
        if req.department.trim().is_empty() {
            return Err("Site / Group (Fakultas/Unit Kerja/Lembaga) wajib dipilih.".to_string());
        }

        {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                "UPDATE devices SET
                    adopted = 1,
                    operator_name = ?1,
                    department = ?2,
                    location = ?3,
                    static_ip = ?4,
                    device_type = ?5,
                    network_block = ?6,
                    notes = ?7
                 WHERE mac_address = ?8",
                params![
                    req.operator_name.trim(),
                    req.department.trim(),
                    req.location.trim(),
                    req.static_ip.trim(),
                    req.device_type.as_str(),
                    req.network_block.trim(),
                    req.notes.trim(),
                    mac
                ],
            )
            .map_err(|e| format!("Gagal melakukan adopt perangkat: {e}"))?;
        }

        self.get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan setelah adopt".to_string())
    }

    pub fn ingest_telemetry(
        &self,
        mut payload: TelemetryPayload,
    ) -> Result<(DeviceRecord, OverallHealthSummary), String> {
        let mac = normalize_mac(&payload.mac_address);
        if mac.len() != 17 {
            return Err("MAC Address agent tidak valid".to_string());
        }
        if self.is_forgotten(&mac) {
            return Err(format!(
                "Perangkat {} telah di-Forget (unbind) dari server dan tidak lagi dimonitor.",
                mac
            ));
        }
        payload.mac_address = mac.clone();

        // Auto-discover ONLY real agent devices (PC/Laptop/Server) that are not yet registered -> Pending Adopt (adopted = 0)
        let existing = self.get_device_by_mac(&mac).map_err(|e| e.to_string())?;
        let was_online = existing.as_ref().map(|d| d.online);
        if existing.is_none() {
            if payload.infra_diag.is_some()
                || payload.specs.hostname.trim().is_empty()
                || payload.specs.os_name.trim().is_empty()
            {
                return Err(format!(
                    "Perangkat {} belum terdaftar dan tidak mengirim telemetry agent PC/Server yang valid.",
                    mac
                ));
            }
            let id = Uuid::new_v4().to_string();
            let now = Utc::now();
            let auto_type = if payload.battery_diag.as_ref().map(|b| b.present).unwrap_or(false) {
                DeviceType::Laptop
            } else {
                DeviceType::Pc
            };
            let conn = self.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO devices (
                    id, mac_address, static_ip, last_reported_ip, operator_name, department,
                    location, device_type, network_block, notes, adopted, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11)",
                params![
                    id,
                    mac,
                    payload.reported_ip.trim(),
                    payload.reported_ip.trim(),
                    format!("Agent Baru ({})", payload.specs.hostname),
                    "Belum Ditetapkan",
                    "-",
                    auto_type.as_str(),
                    payload.subnet_cidr.trim(),
                    "Terdeteksi otomatis oleh DiagNode Agent — menunggu Adopt",
                    now.to_rfc3339()
                ],
            )
            .map_err(|e| format!("Gagal auto-discover perangkat baru: {e}"))?;
        }

        let health = evaluate_overall_health(&payload);
        let telemetry_json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let health_json = serde_json::to_string(&health).map_err(|e| e.to_string())?;
        let ts = payload.timestamp.to_rfc3339();

        let gpu_temp = payload
            .gpu_diags
            .iter()
            .map(|g| g.temperature_c)
            .fold(0.0_f32, f32::max);

        let is_up_now = payload
            .infra_diag
            .as_ref()
            .map(|i| i.reachable)
            .unwrap_or(true);

        let conn = self.conn.lock().unwrap();
        let status_changed = match was_online {
            Some(prev) if prev != is_up_now => true,
            None => true,
            _ => false,
        };
        if is_up_now {
            if status_changed {
                conn.execute(
                    "UPDATE devices SET
                        last_reported_ip = ?1,
                        last_seen = ?2,
                        latest_telemetry_json = ?3,
                        latest_health_json = ?4,
                        down_mute_note = '',
                        status_changed_at = ?2
                     WHERE mac_address = ?5",
                    params![payload.reported_ip, ts, telemetry_json, health_json, mac],
                )
                .map_err(|e| format!("Gagal menyimpan telemetry: {e}"))?;
            } else {
                conn.execute(
                    "UPDATE devices SET
                        last_reported_ip = ?1,
                        last_seen = ?2,
                        latest_telemetry_json = ?3,
                        latest_health_json = ?4,
                        down_mute_note = '',
                        status_changed_at = COALESCE(status_changed_at, ?2)
                     WHERE mac_address = ?5",
                    params![payload.reported_ip, ts, telemetry_json, health_json, mac],
                )
                .map_err(|e| format!("Gagal menyimpan telemetry: {e}"))?;
            }
        } else if status_changed {
            conn.execute(
                "UPDATE devices SET
                    last_reported_ip = ?1,
                    last_seen = ?2,
                    latest_telemetry_json = ?3,
                    latest_health_json = ?4,
                    status_changed_at = ?2
                 WHERE mac_address = ?5",
                params![payload.reported_ip, ts, telemetry_json, health_json, mac],
            )
            .map_err(|e| format!("Gagal menyimpan telemetry: {e}"))?;
        } else {
            conn.execute(
                "UPDATE devices SET
                    last_reported_ip = ?1,
                    last_seen = ?2,
                    latest_telemetry_json = ?3,
                    latest_health_json = ?4,
                    status_changed_at = COALESCE(status_changed_at, ?2)
                 WHERE mac_address = ?5",
                params![payload.reported_ip, ts, telemetry_json, health_json, mac],
            )
            .map_err(|e| format!("Gagal menyimpan telemetry: {e}"))?;
        }

        conn.execute(
            "INSERT INTO telemetry_history (
                device_mac, timestamp, overall_score, cpu_temp_c, cpu_usage_pct,
                memory_usage_pct, gpu_temp_c, power_health, storage_health
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                mac,
                ts,
                health.score as i64,
                payload.cpu_diag.temperature_c as f64,
                payload.cpu_diag.usage_percent as f64,
                payload.memory_diag.usage_percent as f64,
                gpu_temp as f64,
                health.component_scores.power as i64,
                health.component_scores.storage as i64
            ],
        )
        .map_err(|e| format!("Gagal menyimpan histori telemetry: {e}"))?;

        // Retain last 200 history points per device to keep SQLite compact
        let _ = conn.execute(
            "DELETE FROM telemetry_history WHERE device_mac = ?1 AND id NOT IN (
                SELECT id FROM telemetry_history WHERE device_mac = ?1 ORDER BY timestamp DESC LIMIT 200
            )",
            params![mac],
        );

        drop(conn);

        // Log explicit UP <-> DOWN state transitions with exact live timestamp
        if let Some(prev_up) = was_online {
            if prev_up && !is_up_now {
                let _ = self.append_device_log(
                    &mac,
                    "ERROR",
                    "TRANSITION",
                    &format!(
                        "PUTUS (DOWN) pada IP {} — perangkat tidak merespons Ping/SNMP.",
                        payload.reported_ip
                    ),
                );
            } else if !prev_up && is_up_now {
                let _ = self.append_device_log(
                    &mac,
                    "INFO",
                    "TRANSITION",
                    &format!(
                        "KEMBALI UP pada IP {} — koneksi pulih & merespons normal.",
                        payload.reported_ip
                    ),
                );
            }
        }

        // Record structured Agent / Infra diagnostic activity logs
        let level = if !is_up_now || health.score < 30 {
            "ERROR"
        } else if health.score < 80 {
            "WARN"
        } else {
            "INFO"
        };
        if let Some(inf) = &payload.infra_diag {
            let _ = self.append_device_log(
                &mac,
                level,
                "PING",
                &format!(
                    "{} ({} {}) — {}",
                    if inf.reachable { "UP" } else { "DOWN" },
                    inf.vendor,
                    inf.model,
                    inf.detail
                ),
            );
        } else {
            let _ = self.append_device_log(
                &mac,
                level,
                if health.score < 50 { "HEALTH" } else { "AGENT" },
                &format!(
                    "Heartbeat diterima dari IP {} — Skor Kesehatan {}% ({})",
                    payload.reported_ip, health.score, health.label
                ),
            );
            let _ = self.append_device_log(
                &mac,
                if payload.cpu_diag.temperature_c >= 80.0 || payload.power_diag.health_score < 60 {
                    "WARN"
                } else {
                    "INFO"
                },
                "HARDWARE",
                &format!(
                    "Cek Hardware: CPU {:.1}°C ({:.0}%), RAM {:.0}% (MemTest: {}, {} err), PSU {} (12V={:.2}V), Storage {} disk / {} partisi, Mobo {} ({} PnP err)",
                    payload.cpu_diag.temperature_c,
                    payload.cpu_diag.usage_percent,
                    payload.memory_diag.usage_percent,
                    payload.memory_diag.memtest_status,
                    payload.memory_diag.memtest_errors,
                    payload.power_diag.psu_status,
                    payload.power_diag.voltage_12v,
                    payload.storage_diags.len(),
                    payload.active_partitions.len(),
                    payload.mobo_diag.auto_check_status,
                    payload.mobo_diag.pnp_error_count
                ),
            );
            let net_msg = if let Some(n) = &payload.network_diag {
                format!(
                    "Cek Software & Jaringan: OS {} {} (Uptime {} mnt), {} {} ({}), Driver {}",
                    payload.specs.os_name,
                    payload.specs.os_version,
                    payload.specs.uptime_secs / 60,
                    n.connection_type,
                    n.speed_label,
                    if n.connection_type == "WiFi" { &n.wifi_standard } else { &n.adapter_name },
                    n.driver_version
                )
            } else {
                format!(
                    "Cek Software: OS {} {} (Uptime {} mnt), Hostname {}",
                    payload.specs.os_name,
                    payload.specs.os_version,
                    payload.specs.uptime_secs / 60,
                    payload.specs.hostname
                )
            };
            let _ = self.append_device_log(&mac, "INFO", "SOFTWARE", &net_msg);
            if let Some(sec) = &payload.security_diag {
                if sec.threats_detected > 0 {
                    let top_info = sec
                        .threat_logs
                        .first()
                        .map(|t| format!(" | {} ({}) -> {}", t.threat_name, t.severity, t.file_path))
                        .unwrap_or_default();
                    let _ = self.append_device_log(
                        &mac,
                        "ERROR",
                        "SECURITY",
                        &format!(
                            "Ancaman Virus/Malware terdeteksi ({} ancaman){} — {}",
                            sec.threats_detected, top_info, sec.detail
                        ),
                    );
                } else if !sec.realtime_protection && sec.defender_enabled {
                    let _ = self.append_device_log(
                        &mac,
                        "WARN",
                        "SECURITY",
                        &format!("Real-Time Protection nonaktif: {}", sec.detail),
                    );
                }
            }
        }

        let updated = self
            .get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())?;

        Ok((updated, health))
    }

    pub fn append_device_log(
        &self,
        mac_raw: &str,
        level: &str,
        category: &str,
        message: &str,
    ) -> rusqlite::Result<()> {
        let mac = normalize_mac(mac_raw);
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO device_logs (device_mac, timestamp, level, category, message)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![mac, now, level, category, message],
        )?;
        let _ = conn.execute(
            "DELETE FROM device_logs WHERE device_mac = ?1 AND id NOT IN (
                SELECT id FROM device_logs WHERE device_mac = ?1 ORDER BY id DESC LIMIT 150
            )",
            params![mac],
        );
        Ok(())
    }

    pub fn get_device_logs(
        &self,
        mac_raw: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<DeviceLogEntry>> {
        let mac = normalize_mac(mac_raw);
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, device_mac, timestamp, level, category, message
             FROM device_logs
             WHERE device_mac = ?1
             ORDER BY id DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![mac, limit as i64], |row| {
            let ts_str: String = row.get(2)?;
            let timestamp = DateTime::parse_from_rfc3339(&ts_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            Ok(DeviceLogEntry {
                id: row.get(0)?,
                device_mac: row.get(1)?,
                timestamp,
                level: row.get(3)?,
                category: row.get(4)?,
                message: row.get(5)?,
            })
        })?;
        rows.collect()
    }

    pub fn list_global_logs(&self, limit: usize) -> rusqlite::Result<Vec<GlobalLogEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT l.id, l.device_mac, d.operator_name, COALESCE(d.last_reported_ip, d.static_ip),
                    d.device_type, d.department, l.timestamp, l.level, l.category, l.message
             FROM device_logs l
             JOIN devices d ON d.mac_address = l.device_mac
             ORDER BY l.id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let ts_str: String = row.get(6)?;
            let timestamp = DateTime::parse_from_rfc3339(&ts_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            let dtype_str: String = row.get(4)?;
            Ok(GlobalLogEntry {
                id: row.get(0)?,
                device_mac: row.get(1)?,
                device_name: row.get(2)?,
                device_ip: row.get(3)?,
                device_type: DeviceType::from_str_lossy(&dtype_str),
                department: row.get(5)?,
                timestamp,
                level: row.get(7)?,
                category: row.get(8)?,
                message: row.get(9)?,
            })
        })?;
        rows.collect()
    }

    pub fn bulk_adopt_devices(&self, req: &BulkAdoptRequest) -> Result<Vec<DeviceRecord>, String> {
        if req.department.trim().is_empty() {
            return Err("Site / Group wajib dipilih untuk Adopt Massal.".to_string());
        }
        if req.items.is_empty() {
            return Err("Pilih minimal 1 perangkat untuk di-Adopt.".to_string());
        }
        let probe_mode = if req.probe_mode.trim().is_empty() {
            "ping"
        } else {
            req.probe_mode.trim()
        };
        let snmp_comm = if req.snmp_community.trim().is_empty() {
            "public"
        } else {
            req.snmp_community.trim()
        };

        let mut results = Vec::new();
        for item in &req.items {
            let mac = normalize_mac(&item.mac_address);
            if mac.len() != 17 {
                continue;
            }
            let chosen_model = if !req.force_model.trim().is_empty() {
                req.force_model.trim().to_string()
            } else {
                item.model.trim().to_string()
            };
            let loc = if !item.location.trim().is_empty() {
                item.location.trim().to_string()
            } else if !req.default_location.trim().is_empty() {
                req.default_location.trim().to_string()
            } else {
                "-".to_string()
            };
            let name = if item.name.trim().is_empty() {
                format!("{}-{}", req.device_type.as_str().to_uppercase(), item.ip)
            } else {
                item.name.trim().to_string()
            };

            if let Ok(Some(_)) = self.get_device_by_mac(&mac) {
                let upd = UpdateDeviceRequest {
                    static_ip: Some(item.ip.trim().to_string()),
                    operator_name: Some(name),
                    department: Some(req.department.trim().to_string()),
                    location: Some(loc),
                    device_type: Some(req.device_type.clone()),
                    network_block: Some(req.network_block.trim().to_string()),
                    notes: Some(chosen_model.clone()),
                    probe_mode: Some(probe_mode.to_string()),
                    snmp_community: Some(snmp_comm.to_string()),
                    device_model: Some(chosen_model),
                    ssh_username: if !req.ssh_username.trim().is_empty() {
                        Some(req.ssh_username.trim().to_string())
                    } else {
                        None
                    },
                    ssh_password: if !req.ssh_password.is_empty() {
                        Some(req.ssh_password.clone())
                    } else {
                        None
                    },
                    auto_reboot_enabled: None,
                    auto_reboot_interval_days: None,
                    auto_reboot_time: None,
                };
                if let Ok(dev) = self.update_device(&mac, &upd) {
                    results.push(dev);
                }
            } else {
                let reg = RegisterDeviceRequest {
                    mac_address: mac,
                    static_ip: item.ip.trim().to_string(),
                    operator_name: name,
                    department: req.department.trim().to_string(),
                    location: loc,
                    device_type: req.device_type.clone(),
                    network_block: req.network_block.trim().to_string(),
                    notes: chosen_model.clone(),
                    probe_mode: probe_mode.to_string(),
                    snmp_community: snmp_comm.to_string(),
                    device_model: chosen_model,
                    ssh_username: req.ssh_username.trim().to_string(),
                    ssh_password: req.ssh_password.clone(),
                    auto_reboot_enabled: false,
                    auto_reboot_interval_days: 7,
                    auto_reboot_time: "03:00".to_string(),
                };
                if let Ok(dev) = self.register_device(&reg) {
                    results.push(dev);
                }
            }
        }
        Ok(results)
    }

    pub fn get_device_by_mac(&self, mac_raw: &str) -> rusqlite::Result<Option<DeviceRecord>> {
        let mac = normalize_mac(mac_raw);
        let networks = self.list_networks()?;
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, mac_address, static_ip, last_reported_ip, operator_name, department,
                    location, device_type, network_block, notes, adopted, last_seen, created_at,
                    latest_telemetry_json, latest_health_json, probe_mode, snmp_community, down_mute_note, device_model,
                    ssh_username, ssh_password, auto_reboot_enabled, auto_reboot_interval_days, last_auto_reboot_at, auto_reboot_time,
                    status_changed_at, shield_adblock, shield_defender_guard, pending_scan, pending_recovery_json
             FROM devices WHERE mac_address = ?1",
        )?;
        stmt.query_row(params![mac], |row| Self::map_device_row(row, &networks))
            .optional()
    }

    pub fn list_devices(&self) -> rusqlite::Result<Vec<DeviceRecord>> {
        let networks = self.list_networks()?;
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, mac_address, static_ip, last_reported_ip, operator_name, department,
                    location, device_type, network_block, notes, adopted, last_seen, created_at,
                    latest_telemetry_json, latest_health_json, probe_mode, snmp_community, down_mute_note, device_model,
                    ssh_username, ssh_password, auto_reboot_enabled, auto_reboot_interval_days, last_auto_reboot_at, auto_reboot_time,
                    status_changed_at, shield_adblock, shield_defender_guard, pending_scan, pending_recovery_json
             FROM devices ORDER BY adopted ASC, department ASC, operator_name ASC",
        )?;
        let rows = stmt.query_map([], |row| Self::map_device_row(row, &networks))?;
        rows.collect()
    }

    pub fn get_device_history(
        &self,
        mac_raw: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<TelemetryHistoryPoint>> {
        let mac = normalize_mac(mac_raw);
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT timestamp, overall_score, cpu_temp_c, cpu_usage_pct,
                    memory_usage_pct, gpu_temp_c, power_health, storage_health
             FROM telemetry_history
             WHERE device_mac = ?1
             ORDER BY timestamp DESC
             LIMIT ?2",
        )?;
        let mut points: Vec<TelemetryHistoryPoint> = stmt
            .query_map(params![mac, limit as i64], |row| {
                let ts_str: String = row.get(0)?;
                let timestamp = DateTime::parse_from_rfc3339(&ts_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());
                Ok(TelemetryHistoryPoint {
                    timestamp,
                    overall_score: row.get::<_, i64>(1)? as u8,
                    cpu_temp_c: row.get::<_, f64>(2)? as f32,
                    cpu_usage_pct: row.get::<_, f64>(3)? as f32,
                    memory_usage_pct: row.get::<_, f64>(4)? as f32,
                    gpu_temp_c: row.get::<_, f64>(5)? as f32,
                    power_health: row.get::<_, i64>(6)? as u8,
                    storage_health: row.get::<_, i64>(7)? as u8,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        points.reverse();
        Ok(points)
    }

    pub fn compute_stats(&self) -> rusqlite::Result<DashboardStats> {
        let devices = self.list_devices()?;
        let total_devices = devices.len();
        let online_devices = devices.iter().filter(|d| d.online).count();
        let offline_devices = total_devices.saturating_sub(online_devices);

        let mut high = 0usize;
        let mut medium = 0usize;
        let mut low = 0usize;
        let mut emergency = 0usize;
        let mut pending = 0usize;
        let mut score_sum = 0.0_f32;
        let mut score_cnt = 0usize;
        let mut temp_sum = 0.0_f32;
        let mut temp_cnt = 0usize;
        let mut ip_mismatch_count = 0usize;

        for d in &devices {
            if d.ip_mismatch {
                ip_mismatch_count += 1;
            }
            if let Some(h) = &d.overall_health {
                score_sum += h.score as f32;
                score_cnt += 1;
                match h.category {
                    HealthCategory::HighPerformance => high += 1,
                    HealthCategory::MediumPerformance => medium += 1,
                    HealthCategory::LowPerformance => low += 1,
                    HealthCategory::Emergency => emergency += 1,
                }
            } else {
                pending += 1;
            }
            if let Some(t) = &d.latest_telemetry {
                temp_sum += t.cpu_diag.temperature_c;
                temp_cnt += 1;
            }
        }

        Ok(DashboardStats {
            total_devices,
            online_devices,
            offline_devices,
            high_performance_count: high,
            medium_performance_count: medium,
            low_performance_count: low,
            emergency_count: emergency,
            unregistered_or_pending: pending,
            average_health_score: if score_cnt > 0 {
                (score_sum / score_cnt as f32 * 10.0).round() / 10.0
            } else {
                0.0
            },
            average_cpu_temp: if temp_cnt > 0 {
                (temp_sum / temp_cnt as f32 * 10.0).round() / 10.0
            } else {
                0.0
            },
            ip_mismatch_count,
            server_cpu_pct: 0.0,
            server_ram_pct: 0.0,
        })
    }

    pub fn generate_mikrotik_leases(&self) -> rusqlite::Result<String> {
        let devices = self.list_devices()?;
        let networks = self.list_networks()?;
        let default_server = networks
            .first()
            .map(|n| n.mikrotik_dhcp_server.as_str())
            .unwrap_or("dhcp1");

        let mut script = String::from(
            "# ==========================================================\n\
             # DiagNode — MikroTik RouterOS Static DHCP Lease Script\n\
             # Copy & paste ke Terminal WinBox / SSH MikroTik\n\
             # ==========================================================\n\
             /ip dhcp-server lease\n",
        );

        for d in &devices {
            let dhcp_server = networks
                .iter()
                .find(|n| n.cidr == d.network_block)
                .map(|n| n.mikrotik_dhcp_server.as_str())
                .unwrap_or(default_server);
            let comment = format!(
                "{} | {} | {} ({})",
                d.operator_name,
                d.department,
                d.location,
                d.device_type.as_str().to_uppercase()
            )
            .replace('"', "'");

            script.push_str(&format!(
                "add address={} mac-address={} server={} comment=\"{}\"\n",
                d.static_ip, d.mac_address, dhcp_server, comment
            ));
        }
        Ok(script)
    }

    fn map_device_row(
        row: &rusqlite::Row<'_>,
        networks: &[NetworkConfig],
    ) -> rusqlite::Result<DeviceRecord> {
        let id: String = row.get(0)?;
        let mac_address: String = row.get(1)?;
        let static_ip: String = row.get(2)?;
        let last_reported_ip: Option<String> = row.get(3)?;
        let operator_name: String = row.get(4)?;
        let department: String = row.get(5)?;
        let location: String = row.get(6)?;
        let device_type_str: String = row.get(7)?;
        let network_block: String = row.get(8)?;
        let notes: String = row.get(9)?;
        let adopted_i: i64 = row.get(10)?;
        let last_seen_str: Option<String> = row.get(11)?;
        let created_at_str: String = row.get(12)?;
        let telemetry_json: Option<String> = row.get(13)?;
        let health_json: Option<String> = row.get(14)?;
        let probe_mode: String = row.get::<_, Option<String>>(15)?.unwrap_or_else(|| "ping".to_string());
        let snmp_community: String = row.get::<_, Option<String>>(16)?.unwrap_or_else(|| "public".to_string());
        let down_mute_note: String = row.get::<_, Option<String>>(17)?.unwrap_or_default();
        let device_model: String = row.get::<_, Option<String>>(18)?.unwrap_or_default();
        let ssh_username: String = row.get::<_, Option<String>>(19)?.unwrap_or_default();
        let ssh_password: String = row.get::<_, Option<String>>(20)?.unwrap_or_default();
        let auto_reboot_enabled: bool = row.get::<_, Option<i64>>(21)?.unwrap_or(0) != 0;
        let auto_reboot_interval_days: u32 = row.get::<_, Option<i64>>(22)?.unwrap_or(7).clamp(1, 365) as u32;
        let last_auto_reboot_at: Option<DateTime<Utc>> = row
            .get::<_, Option<String>>(23)?
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|dt| dt.with_timezone(&Utc)));
        let auto_reboot_time: String = row
            .get::<_, Option<String>>(24)?
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "03:00".to_string());
        let status_changed_at: Option<DateTime<Utc>> = row
            .get::<_, Option<String>>(25)?
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|dt| dt.with_timezone(&Utc)));
        let shield_adblock: bool = row.get::<_, Option<i64>>(26)?.unwrap_or(0) != 0;
        let shield_defender_guard: bool = row.get::<_, Option<i64>>(27)?.unwrap_or(0) != 0;
        let pending_scan: bool = row.get::<_, Option<i64>>(28)?.unwrap_or(0) != 0;
        let pending_recovery_json: String = row.get::<_, Option<String>>(29)?.unwrap_or_default();
        let pending_recovery_action: String = serde_json::from_str::<AgentRecoveryTask>(&pending_recovery_json)
            .ok()
            .map(|t| t.action)
            .unwrap_or_default();

        let last_seen = last_seen_str.and_then(|s| {
            DateTime::parse_from_rfc3339(&s)
                .ok()
                .map(|dt| dt.with_timezone(&Utc))
        });
        let created_at = DateTime::parse_from_rfc3339(&created_at_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());

        let device_type = DeviceType::from_str_lossy(&device_type_str);
        let latest_telemetry: Option<TelemetryPayload> =
            telemetry_json.and_then(|s| serde_json::from_str(&s).ok());
        let overall_health: Option<OverallHealthSummary> =
            health_json.and_then(|s| serde_json::from_str(&s).ok());

        // Real-time UP/DOWN:
        // - Network infra (AP/Switch/Router): follows real Ping/SNMP reachable result from 15s auto-poller
        // - PC/Laptop: UP if agent heartbeat received within last 60 seconds
        let online = if device_type.is_network_infra() {
            let recent = last_seen
                .map(|ts| Utc::now() - ts < Duration::seconds(90))
                .unwrap_or(false);
            let reachable = latest_telemetry
                .as_ref()
                .and_then(|t| t.infra_diag.as_ref())
                .map(|i| i.reachable)
                .unwrap_or(false);
            recent && reachable
        } else {
            last_seen
                .map(|ts| Utc::now() - ts < Duration::seconds(60))
                .unwrap_or(false)
        };

        let ip_to_check = last_reported_ip.as_deref().unwrap_or(&static_ip);
        let ip_mismatch = last_reported_ip
            .as_deref()
            .map(|rep| !rep.is_empty() && rep != static_ip)
            .unwrap_or(false);

        let in_allowed_subnet = if networks.is_empty() {
            ip_in_cidr(ip_to_check, &network_block)
        } else {
            networks.iter().any(|n| ip_in_cidr(ip_to_check, &n.cidr))
                || ip_in_cidr(ip_to_check, &network_block)
        };

        Ok(DeviceRecord {
            id,
            mac_address,
            static_ip,
            last_reported_ip,
            ip_mismatch,
            in_allowed_subnet,
            operator_name,
            department,
            location,
            device_type,
            network_block,
            notes,
            probe_mode,
            snmp_community,
            device_model,
            ssh_username,
            ssh_password,
            auto_reboot_enabled,
            auto_reboot_interval_days,
            auto_reboot_time,
            last_auto_reboot_at,
            shield_adblock,
            shield_defender_guard,
            pending_scan,
            pending_recovery_action,
            down_mute_note,
            adopted: adopted_i != 0,
            online,
            last_seen,
            status_changed_at,
            created_at,
            overall_health,
            latest_telemetry,
        })
    }

    // ========================================================================
    // DiagNode Shield (Ad-Blocker, Malware Domain Blocklist & Defender Guard)
    // ========================================================================

    pub fn builtin_shield_domains() -> &'static [&'static str] {
        &[
            // Major Ad & Pop-up Networks
            "doubleclick.net",
            "ad.doubleclick.net",
            "googleads.g.doubleclick.net",
            "pagead2.googlesyndication.com",
            "tpc.googlesyndication.com",
            "googlesyndication.com",
            "adservice.google.com",
            "adservice.google.co.id",
            "ads.youtube.com",
            "ads.google.com",
            "adclick.g.doubleclick.net",
            "pubads.g.doubleclick.net",
            "securepubads.g.doubleclick.net",
            "ads.facebook.com",
            "an.facebook.com",
            "ads-api.twitter.com",
            "ads.twitter.com",
            "ads.tiktok.com",
            "ads-sg.tiktok.com",
            "analytics.tiktok.com",
            "ads.yahoo.com",
            "advertising.com",
            "adnxs.com",
            "ib.adnxs.com",
            "taboola.com",
            "cdn.taboola.com",
            "trc.taboola.com",
            "outbrain.com",
            "widgets.outbrain.com",
            "mgid.com",
            "servicer.mgid.com",
            "jsc.mgid.com",
            "popads.net",
            "c1.popads.net",
            "c2.popads.net",
            "popcash.net",
            "propellerads.com",
            "adsterra.com",
            "effectivegatecpm.com",
            "highcpmrevenuegate.com",
            "exoclick.com",
            "syndication.exoclick.com",
            "juicyads.com",
            "trafficjunky.net",
            "revcontent.com",
            "criteo.com",
            "criteo.net",
            "casalemedia.com",
            "rubiconproject.com",
            "openx.net",
            "pubmatic.com",
            "smartadserver.com",
            "media.net",
            "zedo.com",
            "bidswitch.net",
            "adform.net",
            "adroll.com",
            "amazon-adsystem.com",
            "aax.amazon-adsystem.com",
            // Trackers & Malvertising / Cryptominers
            "coinhive.com",
            "coin-hive.com",
            "authedmine.com",
            "cryptoloot.pro",
            "minero.cc",
            "jsecoin.com",
            "webminepool.com",
            "2mdn.net",
            "scorecardresearch.com",
            "quantserve.com",
            "hotjar.com",
            "mouseflow.com",
            "clickadu.com",
            "hilltopads.net",
            "monetag.com",
            "richpush.co",
            "pushame.com",
            "pushwelcome.com",
            "notifpush.com",
        ]
    }

    fn sanitize_domain_list(items: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for raw in items {
            let d = raw
                .trim()
                .trim_start_matches("http://")
                .trim_start_matches("https://")
                .split('/')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if d.len() >= 3
                && d.contains('.')
                && d.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                && !out.contains(&d)
            {
                out.push(d);
            }
        }
        out
    }

    pub fn get_shield_config(&self) -> rusqlite::Result<ShieldConfig> {
        let conn = self.conn.lock().unwrap();
        let (bl_str, wl_str): (String, String) = conn
            .query_row(
                "SELECT custom_blacklist, custom_whitelist FROM shield_config WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or_default();
        let custom_blacklist: Vec<String> = bl_str
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        let custom_whitelist: Vec<String> = wl_str
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        Ok(ShieldConfig {
            custom_blacklist,
            custom_whitelist,
            builtin_count: Self::builtin_shield_domains().len(),
        })
    }

    pub fn update_shield_config(
        &self,
        req: &UpdateShieldConfigRequest,
    ) -> Result<ShieldConfig, String> {
        let bl = Self::sanitize_domain_list(&req.custom_blacklist);
        let wl = Self::sanitize_domain_list(&req.custom_whitelist);
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO shield_config (id, custom_blacklist, custom_whitelist) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET custom_blacklist = excluded.custom_blacklist, custom_whitelist = excluded.custom_whitelist",
            params![bl.join("\n"), wl.join("\n")],
        )
        .map_err(|e| format!("Gagal menyimpan konfigurasi Shield: {e}"))?;
        drop(conn);
        self.get_shield_config().map_err(|e| e.to_string())
    }

    pub fn set_device_shield(
        &self,
        mac_raw: &str,
        req: &DeviceShieldRequest,
    ) -> Result<DeviceRecord, String> {
        let mac = normalize_mac(mac_raw);
        let existing = self
            .get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())?;
        let adblock = req.shield_adblock.unwrap_or(existing.shield_adblock);
        let def_guard = req
            .shield_defender_guard
            .unwrap_or(existing.shield_defender_guard);
        {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                "UPDATE devices SET shield_adblock = ?1, shield_defender_guard = ?2 WHERE mac_address = ?3",
                params![if adblock { 1 } else { 0 }, if def_guard { 1 } else { 0 }, mac],
            )
            .map_err(|e| format!("Gagal mengubah kebijakan Shield: {e}"))?;
        }
        let _ = self.append_device_log(
            &mac,
            "INFO",
            "SECURITY",
            &format!(
                "Kebijakan DiagNode Shield diperbarui: Ad-Blocker={}, Defender Guard={}",
                if adblock { "AKTIF" } else { "NONAKTIF" },
                if def_guard { "AKTIF" } else { "NONAKTIF" }
            ),
        );
        self.get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())
    }

    pub fn apply_shield_all_pcs(&self, req: &DeviceShieldRequest) -> Result<usize, String> {
        let conn = self.conn.lock().unwrap();
        let mut updated = 0usize;
        if let Some(ad) = req.shield_adblock {
            updated = conn
                .execute(
                    "UPDATE devices SET shield_adblock = ?1 WHERE device_type IN ('pc', 'laptop')",
                    params![if ad { 1 } else { 0 }],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(dg) = req.shield_defender_guard {
            let n = conn
                .execute(
                    "UPDATE devices SET shield_defender_guard = ?1 WHERE device_type IN ('pc', 'laptop')",
                    params![if dg { 1 } else { 0 }],
                )
                .map_err(|e| e.to_string())?;
            updated = updated.max(n);
        }
        Ok(updated)
    }

    pub fn request_device_scan(&self, mac_raw: &str) -> Result<DeviceRecord, String> {
        let mac = normalize_mac(mac_raw);
        {
            let conn = self.conn.lock().unwrap();
            let n = conn
                .execute(
                    "UPDATE devices SET pending_scan = 1 WHERE mac_address = ?1",
                    params![mac],
                )
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("Perangkat tidak ditemukan".to_string());
            }
        }
        let _ = self.append_device_log(
            &mac,
            "INFO",
            "SECURITY",
            "Perintah Remote Quick Scan Antivirus (Windows Defender) dijadwalkan untuk dieksekusi Agent.",
        );
        self.get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())
    }

    pub fn request_device_recovery(
        &self,
        mac_raw: &str,
        task: &AgentRecoveryTask,
    ) -> Result<DeviceRecord, String> {
        let mac = normalize_mac(mac_raw);
        let valid_action = matches!(
            task.action.as_str(),
            "scan" | "restore_recycle" | "restore_shadow" | "deep_recovery"
        );
        if !valid_action {
            return Err("Aksi recovery tidak valid.".to_string());
        }
        let json_str = serde_json::to_string(task).map_err(|e| e.to_string())?;
        {
            let conn = self.conn.lock().unwrap();
            let n = conn
                .execute(
                    "UPDATE devices SET pending_recovery_json = ?1 WHERE mac_address = ?2",
                    params![json_str, mac],
                )
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("Perangkat tidak ditemukan".to_string());
            }
        }
        let _ = self.append_device_log(
            &mac,
            "INFO",
            "RECOVERY",
            &format!(
                "Perintah Data Recovery ('{}') dijadwalkan untuk dieksekusi Agent (auto virus scan: {}).",
                task.action,
                if task.auto_virus_scan { "YA" } else { "TIDAK" }
            ),
        );
        self.get_device_by_mac(&mac)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Perangkat tidak ditemukan".to_string())
    }

    pub fn consume_agent_recovery_task(&self, mac_raw: &str) -> Option<AgentRecoveryTask> {
        let mac = normalize_mac(mac_raw);
        let conn = self.conn.lock().unwrap();
        let raw: String = conn
            .query_row(
                "SELECT COALESCE(pending_recovery_json, '') FROM devices WHERE mac_address = ?1",
                params![mac],
                |r| r.get(0),
            )
            .ok()?;
        if raw.trim().is_empty() {
            return None;
        }
        let _ = conn.execute(
            "UPDATE devices SET pending_recovery_json = '' WHERE mac_address = ?1",
            params![mac],
        );
        serde_json::from_str::<AgentRecoveryTask>(&raw).ok()
    }

    pub fn build_and_consume_agent_shield(&self, mac_raw: &str) -> AgentShieldInstructions {
        let mac = normalize_mac(mac_raw);
        let Ok(Some(dev)) = self.get_device_by_mac(&mac) else {
            return AgentShieldInstructions::default();
        };
        if dev.pending_scan {
            let conn = self.conn.lock().unwrap();
            let _ = conn.execute(
                "UPDATE devices SET pending_scan = 0 WHERE mac_address = ?1",
                params![mac],
            );
        }
        let cfg = self.get_shield_config().unwrap_or_default();
        let wl: std::collections::HashSet<String> = cfg
            .custom_whitelist
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();

        let blocked_domains = if dev.shield_adblock {
            let mut set = Vec::new();
            for &d in Self::builtin_shield_domains() {
                if !wl.contains(d) {
                    set.push(d.to_string());
                }
            }
            for d in &cfg.custom_blacklist {
                let low = d.to_ascii_lowercase();
                if !wl.contains(&low) && !set.contains(&low) {
                    set.push(low);
                }
            }
            set
        } else {
            Vec::new()
        };

        AgentShieldInstructions {
            adblock_enabled: dev.shield_adblock,
            defender_guard: dev.shield_defender_guard,
            trigger_quick_scan: dev.pending_scan,
            blocked_domains,
        }
    }

    // ========================================================================
    // Authentication & User Management (Admin / Teknisi)
    // ========================================================================

    fn hash_password(password: &str) -> Result<String, String> {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| format!("Gagal melakukan hash password: {e}"))
    }

    fn verify_password(password: &str, hash: &str) -> bool {
        let Ok(parsed) = PasswordHash::new(hash) else {
            return false;
        };
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    }

    pub fn ensure_default_admin(&self) -> Result<bool, String> {
        let count: i64 = {
            let conn = self.conn.lock().unwrap();
            conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
                .map_err(|e| e.to_string())?
        };
        if count == 0 {
            self.create_user(&CreateUserRequest {
                username: "admin".to_string(),
                full_name: "Administrator Instansi".to_string(),
                password: "Admin@123".to_string(),
                role: UserRole::Admin,
                avatar_url: String::new(),
            })?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn authenticate(&self, username: &str, password: &str) -> Result<LoginResponse, String> {
        let uname = username.trim().to_ascii_lowercase();
        let row_opt: Option<(String, String, String, String, String, i64, String, Option<String>, String)> = {
            let conn = self.conn.lock().unwrap();
            conn.query_row(
                "SELECT id, username, full_name, password_hash, role, active, created_at, last_login, avatar_url
                 FROM users WHERE LOWER(username) = ?1",
                params![uname],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?
        };

        let Some((id, db_username, full_name, hash, role_str, active_i, created_str, _, avatar_url)) = row_opt else {
            return Err("Username atau password salah".to_string());
        };

        if active_i == 0 {
            return Err("Akun ini sedang dinonaktifkan. Hubungi Admin.".to_string());
        }

        if !Self::verify_password(password, &hash) {
            return Err("Username atau password salah".to_string());
        }

        let now = Utc::now();
        let expires = now + Duration::hours(24);
        let token = format!("{}-{}", Uuid::new_v4(), Uuid::new_v4());

        {
            let conn = self.conn.lock().unwrap();
            let _ = conn.execute(
                "DELETE FROM sessions WHERE expires_at < ?1",
                params![now.to_rfc3339()],
            );
            conn.execute(
                "INSERT INTO sessions (token, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
                params![token, id, now.to_rfc3339(), expires.to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            let _ = conn.execute(
                "UPDATE users SET last_login = ?1 WHERE id = ?2",
                params![now.to_rfc3339(), id],
            );
        }

        let created_at = DateTime::parse_from_rfc3339(&created_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or(now);

        Ok(LoginResponse {
            token,
            user: UserInfo {
                id,
                username: db_username,
                full_name,
                role: UserRole::from_str_lossy(&role_str),
                active: true,
                avatar_url,
                created_at,
                last_login: Some(now),
            },
        })
    }

    pub fn validate_token(&self, token: &str) -> Option<UserInfo> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT u.id, u.username, u.full_name, u.role, u.active, u.created_at, u.last_login, u.avatar_url
             FROM sessions s
             JOIN users u ON u.id = s.user_id
             WHERE s.token = ?1 AND s.expires_at > ?2 AND u.active = 1",
            params![token.trim(), now],
            Self::map_user_row,
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn logout(&self, token: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM sessions WHERE token = ?1", params![token.trim()]);
    }

    pub fn list_users(&self) -> rusqlite::Result<Vec<UserInfo>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, username, full_name, role, active, created_at, last_login, avatar_url
             FROM users ORDER BY role ASC, full_name ASC",
        )?;
        let rows = stmt.query_map([], Self::map_user_row)?;
        rows.collect()
    }

    pub fn get_user_by_id(&self, id: &str) -> rusqlite::Result<Option<UserInfo>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, username, full_name, role, active, created_at, last_login, avatar_url
             FROM users WHERE id = ?1",
        )?;
        stmt.query_row(params![id], Self::map_user_row).optional()
    }

    pub fn create_user(&self, req: &CreateUserRequest) -> Result<UserInfo, String> {
        let username = req.username.trim().to_ascii_lowercase();
        let full_name = req.full_name.trim();
        if username.len() < 3 {
            return Err("Username minimal 3 karakter".to_string());
        }
        if username.contains(' ') {
            return Err("Username tidak boleh mengandung spasi".to_string());
        }
        if full_name.is_empty() {
            return Err("Nama lengkap wajib diisi".to_string());
        }
        if req.password.len() < 6 {
            return Err("Password minimal 6 karakter".to_string());
        }

        let hash = Self::hash_password(&req.password)?;
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();

        {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO users (id, username, full_name, password_hash, role, active, avatar_url, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7)",
                params![id, username, full_name, hash, req.role.as_str(), req.avatar_url.trim(), now.to_rfc3339()],
            )
            .map_err(|e| format!("Gagal menambah user (username mungkin sudah digunakan): {e}"))?;
        }

        self.get_user_by_id(&id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "User tidak ditemukan setelah dibuat".to_string())
    }

    pub fn update_user(&self, id: &str, req: &UpdateUserRequest) -> Result<UserInfo, String> {
        let existing = self
            .get_user_by_id(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "User tidak ditemukan".to_string())?;

        let full_name = req
            .full_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&existing.full_name);
        let role = req.role.as_ref().unwrap_or(&existing.role);
        let active = req.active.unwrap_or(existing.active);
        let avatar_url = req
            .avatar_url
            .as_deref()
            .map(str::trim)
            .unwrap_or(&existing.avatar_url);

        // Prevent demoting or deactivating the last active admin
        if existing.role == UserRole::Admin && (role != &UserRole::Admin || !active) {
            let active_admins: i64 = {
                let conn = self.conn.lock().unwrap();
                conn.query_row(
                    "SELECT COUNT(*) FROM users WHERE role = 'admin' AND active = 1 AND id != ?1",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?
            };
            if active_admins == 0 {
                return Err("Tidak dapat menonaktifkan/mengubah role Admin terakhir yang aktif.".to_string());
            }
        }

        let new_hash = match req.password.as_deref().map(str::trim) {
            Some(pw) if !pw.is_empty() => {
                if pw.len() < 6 {
                    return Err("Password baru minimal 6 karakter".to_string());
                }
                Some(Self::hash_password(pw)?)
            }
            _ => None,
        };

        {
            let conn = self.conn.lock().unwrap();
            if let Some(hash) = new_hash {
                conn.execute(
                    "UPDATE users SET full_name = ?1, role = ?2, active = ?3, avatar_url = ?4, password_hash = ?5 WHERE id = ?6",
                    params![full_name, role.as_str(), if active { 1 } else { 0 }, avatar_url, hash, id],
                )
                .map_err(|e| e.to_string())?;
            } else {
                conn.execute(
                    "UPDATE users SET full_name = ?1, role = ?2, active = ?3, avatar_url = ?4 WHERE id = ?5",
                    params![full_name, role.as_str(), if active { 1 } else { 0 }, avatar_url, id],
                )
                .map_err(|e| e.to_string())?;
            }

            if !active {
                let _ = conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![id]);
            }
        }

        self.get_user_by_id(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "User tidak ditemukan".to_string())
    }

    pub fn delete_user(&self, id: &str, current_user_id: &str) -> Result<(), String> {
        if id == current_user_id {
            return Err("Anda tidak dapat menghapus akun Anda sendiri.".to_string());
        }
        let target = self
            .get_user_by_id(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "User tidak ditemukan".to_string())?;

        if target.role == UserRole::Admin {
            let other_admins: i64 = {
                let conn = self.conn.lock().unwrap();
                conn.query_row(
                    "SELECT COUNT(*) FROM users WHERE role = 'admin' AND id != ?1",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?
            };
            if other_admins == 0 {
                return Err("Tidak dapat menghapus Admin terakhir.".to_string());
            }
        }

        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM users WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn map_user_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<UserInfo> {
        let id: String = row.get(0)?;
        let username: String = row.get(1)?;
        let full_name: String = row.get(2)?;
        let role_str: String = row.get(3)?;
        let active_i: i64 = row.get(4)?;
        let created_str: String = row.get(5)?;
        let last_login_str: Option<String> = row.get(6)?;
        let avatar_url: String = row.get::<_, Option<String>>(7)?.unwrap_or_default();

        let created_at = DateTime::parse_from_rfc3339(&created_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        let last_login = last_login_str.and_then(|s| {
            DateTime::parse_from_rfc3339(&s)
                .ok()
                .map(|dt| dt.with_timezone(&Utc))
        });

        Ok(UserInfo {
            id,
            username,
            full_name,
            role: UserRole::from_str_lossy(&role_str),
            active: active_i != 0,
            avatar_url,
            created_at,
            last_login,
        })
    }
}
