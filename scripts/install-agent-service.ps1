<#
.SYNOPSIS
    Pasang DiagNode Agent sebagai Background Task otomatis di Windows (Startup / Logon)
.DESCRIPTION
    Menyalin diagnode-agent.exe ke C:\ProgramData\DiagNode\ dan mendaftarkan
    Scheduled Task "DiagNodeAgent" agar berjalan otomatis di background.
    Jalankan PowerShell sebagai Administrator.
#>
param(
    [string]$ServerUrl = "http://10.10.10.58:3000",
    [string]$Subnet    = "10.10.10.0/24",
    [int]$Interval     = 15,
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"
$TaskName    = "DiagNodeAgent"
$InstallDir  = "C:\ProgramData\DiagNode"
$TargetExe   = Join-Path $InstallDir "diagnode-agent.exe"
$LocalExe    = Join-Path $PSScriptRoot "diagnode-agent.exe"
$SourceExe   = if (Test-Path $LocalExe) {
    $LocalExe
} else {
    $ProjectRoot = Split-Path -Parent $PSScriptRoot
    if ($ProjectRoot) { Join-Path $ProjectRoot "target\release\diagnode-agent.exe" } else { $LocalExe }
}

if ($Uninstall) {
    Write-Host "Menghapus background task $TaskName..." -ForegroundColor Yellow
    Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue
    Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue | Stop-Process -Force
    Remove-Item $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "DiagNode Agent berhasil di-uninstall." -ForegroundColor Green
    exit 0
}

if (-not (Test-Path $SourceExe)) {
    Write-Host "Mem-build diagnode-agent.exe terlebih dahulu..." -ForegroundColor Yellow
    Push-Location $ProjectRoot
    cargo build --release -p diagnode-agent
    Pop-Location
}

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue | Stop-Process -Force
Copy-Item $SourceExe $TargetExe -Force

$ArgsStr = "--server $ServerUrl --subnet $Subnet --interval $Interval"
$Action  = New-ScheduledTaskAction -Execute $TargetExe -Argument $ArgsStr -WorkingDirectory $InstallDir
$Trigger = New-ScheduledTaskTrigger -AtStartup
$Settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -ExecutionTimeLimit (New-TimeSpan -Days 0)
$Principal = New-ScheduledTaskPrincipal -UserId "SYSTEM" -LogonType ServiceAccount -RunLevel Highest

Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Settings $Settings -Principal $Principal -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName

Write-Host "==========================================================" -ForegroundColor Green
Write-Host " DiagNode Agent terpasang & berjalan di background!" -ForegroundColor Green
Write-Host " Lokasi : $TargetExe"
Write-Host " Target : $ServerUrl (Subnet $Subnet)"
Write-Host " Untuk menghapus: .\install-agent-service.ps1 -Uninstall"
Write-Host "==========================================================" -ForegroundColor Green
