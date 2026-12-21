<#
.SYNOPSIS
    DiagNode Agent — Script Trial untuk PC Lokal (IP 10.10.10.13)
.DESCRIPTION
    Otomatis mem-build diagnode-agent.exe (jika belum ada) lalu menjalankannya
    agar PC ini langsung terdeteksi di server DiagNode dan siap di-Adopt.
#>
param(
    [string]$ServerUrl = "http://127.0.0.1:3000",
    [string]$Subnet    = "10.10.10.0/24",
    [int]$Interval     = 15
)

$ErrorActionPreference = "Stop"
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$AgentExe    = Join-Path $ProjectRoot "target\release\diagnode-agent.exe"

Write-Host "==========================================================" -ForegroundColor Cyan
Write-Host " DiagNode Agent — Mode Trial" -ForegroundColor Cyan
Write-Host " Server   : $ServerUrl"
Write-Host " Subnet   : $Subnet"
Write-Host " Interval : $Interval detik"
Write-Host "==========================================================" -ForegroundColor Cyan

if (-not (Test-Path $AgentExe)) {
    Write-Host "[1/2] Binary diagnode-agent.exe belum ada. Menjalankan cargo build --release..." -ForegroundColor Yellow
    Push-Location $ProjectRoot
    cargo build --release -p diagnode-agent
    if ($LASTEXITCODE -ne 0) {
        Pop-Location
        Write-Error "Gagal build diagnode-agent. Pastikan Rust (cargo) sudah terinstall."
        exit 1
    }
    Pop-Location
}

Write-Host "[2/2] Menjalankan diagnode-agent.exe (tekan Ctrl+C untuk berhenti)..." -ForegroundColor Green
& $AgentExe --server $ServerUrl --subnet $Subnet --interval $Interval --allow-any-subnet
