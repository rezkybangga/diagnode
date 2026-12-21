# DiagNode — Sistem Pemantauan & Diagnostik Hardware Instansi Real-time

Aplikasi pemantauan kondisi dan spesifikasi lengkap PC / Laptop dalam satu jaringan instansi (fakultas, unit kerja, lembaga) berbasis **Rust (Axum)**, **SQLite**, **Real-time Hardware Agent**, dan **Dashboard Web Light Theme bergaya NobleUI Demo 1**.

## Fitur Utama

1. **Registrasi Awal Perangkat (MAC Permanen + Static IP LAN MikroTik)**
   - Pendaftaran nama operator / human pemakai, fakultas/unit kerja, lokasi ruangan, tipe perangkat (PC/Laptop), **MAC Address permanen**, dan **Static IP LAN**.
   - Validasi blok IP / subnet (CIDR, misal `192.168.10.0/24`) dan deteksi otomatis ketidaksesuaian IP (*IP Mismatch*).
   - **Generator Script MikroTik Static DHCP Lease** (`/ip dhcp-server lease add ...`) yang siap salin atau unduh (`.rsc`).

2. **Spesifikasi Hardware Lengkap**
   - **CPU**: Model, vendor, core/thread, base/max clock, arsitektur.
   - **RAM**: Total kapasitas, tipe (DDR3/DDR4/DDR5/LPDDR5), kecepatan (MHz), detail per slot/keping.
   - **GPU / VGA**: Mendeteksi VGA **Internal/Onboard** dan **Eksternal/Dedicated**, VRAM, versi driver.
   - **Motherboard**: Manufacturer, model, serial number, versi & tanggal BIOS.
   - **Storage**: NVMe SSD / SATA SSD / HDD, kapasitas, interface, serial number.

3. **Diagnostik Kondisi Per Komponen Real-time**
   - **Suhu & Beban CPU** (°C, %, clock real-time).
   - **VGA Test (Onboard & Eksternal)**: Suhu, beban, VRAM terpakai, hasil pengujian Pass/Warning/Fail.
   - **Kelistrikan / Power Supply (PSU)**: Status kestabilan tegangan (`Normal`, `Tidak Stabil`, `Drop`, `Kritis`), rail `+12V`, `+5V`, `+3.3V`, `VCore`, serta persentase fluktuasi (mendukung sensor WMI / LibreHardwareMonitor).
   - **Kesehatan Hardisk / SSD (S.M.A.R.T.)**: Persentase kesehatan, wear level, suhu, bad/reallocated sectors.
   - **Baterai Laptop**: Cycle count, **Design Capacity** (Wh & kWh bawaan awal), **Full Charge Capacity** (Wh & kWh saat ini), persentase kesehatan & wear level.
   - **MemTest Real-time**: Uji baca/tulis pola bit 16 MB secara langsung, jumlah bit error, dan memory bandwidth (MB/s).
   - **Cek Otomatis Motherboard**: Suhu chipset, putaran kipas (RPM), deteksi error perangkat PnP/bus, status BIOS/UEFI.

4. **Skor Kesehatan Menyeluruh & Ulasan Otomatis**
   - **80–100%**: `High Performance` — Perangkat Aman
   - **50–79%**: `Medium Performance` — Perlu Monitoring
   - **30–49%**: `Low Performance` — Perlu Perawatan / Servis
   - **0–29%**: `Darurat` — Segera Tindakan / Backup & Penggantian Part

---

## Struktur Proyek

```text
diagnode/
├── Cargo.toml
├── crates/
│   ├── diagnode-shared/   # Model data bersama, normalisasi MAC, validasi CIDR & mesin skor kesehatan
│   ├── diagnode-server/   # Backend Rust Axum + SQLite (bundled) + SSE Real-time + MikroTik script
│   └── diagnode-agent/    # Agent klien Rust untuk Windows/Linux (WMI/CIM, SMART, Battery, MemTest)
└── web/                   # Dashboard Web Light Theme (NobleUI Demo 1 style + ApexCharts + Feather Icons)
    ├── index.html
    └── assets/
        ├── css/noble-light.css
        └── js/app.js
```

---

## Cara Menjalankan

### Prasyarat
- Install Rust toolchain (`rustup` / `cargo`) dari [https://rustup.rs](https://rustup.rs) (di Windows sertakan MSVC C++ Build Tools).
- Tidak perlu install SQLite terpisah karena `rusqlite` menggunakan fitur `bundled`.

### 1. Jalankan Server & Dashboard Web
```powershell
cd d:\diagnode
cargo run --release -p diagnode-server
```
Buka browser ke: **http://localhost:3000**

#### Akun Login Admin Default
- **Username:** `admin`
- **Password:** `Admin@123`
- **Role:** `admin`

Dari menu **Manajemen User** (khusus Admin), Anda dapat menambah akun baru dengan role **Admin** atau **Teknisi**, mengubah role/status akun, reset password, serta menghapus user.

> Secara default, jika database `diagnode.db` masih kosong, server akan mengisi 6 perangkat contoh (PC & Laptop dari kategori High, Medium, Low, hingga Darurat) agar tampilan dashboard langsung dapat dilihat. Untuk memulai dari database kosong, set environment variable `DIAGNODE_NO_SEED=1`.

### 2. Jalankan Agent di PC / Laptop Klien
1. Daftarkan terlebih dahulu **Nama Operator**, **MAC Address (permanen)**, dan **Static IP** perangkat melalui menu **Registrasi Perangkat** di dashboard.
2. Jalankan agent di PC/Laptop klien:
```powershell
cargo run --release -p diagnode-agent -- --server http://<IP-SERVER>:3000 --subnet 192.168.10.0/24 --interval 15
```
Untuk pengujian cepat di mesin lokal (meskipun IP belum berada di blok `192.168.10.0/24`), tambahkan `--allow-any-subnet`:
```powershell
cargo run --release -p diagnode-agent -- --server http://127.0.0.1:3000 --subnet 192.168.10.0/24 --allow-any-subnet --interval 10
```

> **Tips Sensor Voltase PSU di Windows:** Untuk pembacaan tegangan rail `+12V`, `+5V`, `+3.3V`, dan `VCore` secara akurat dari chip Super I/O motherboard, jalankan **LibreHardwareMonitor** di background (dengan WMI aktif); `diagnode-agent` akan otomatis membaca sensornya melalui `root/LibreHardwareMonitor`.
