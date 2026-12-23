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
    Write-Host "Menghapus DiagNode Agent secara bersih tanpa sisa..." -ForegroundColor Yellow
    try { Disable-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue | Out-Null } catch {}
    try { Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue | Out-Null } catch {}
    try { Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue } catch {}
    cmd /c "schtasks /End /TN `"$TaskName`" >nul 2>&1"
    cmd /c "schtasks /Delete /TN `"$TaskName`" /F >nul 2>&1"

    $svc = Get-Service -Name $TaskName -ErrorAction SilentlyContinue
    if ($svc) {
        Stop-Service -Name $TaskName -Force -ErrorAction SilentlyContinue
        cmd /c "sc.exe delete `"$TaskName`" >nul 2>&1"
    }

    for ($i = 0; $i -lt 6; $i++) {
        Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        cmd /c "taskkill /F /IM diagnode-agent.exe /T >nul 2>&1"
        if (-not (Get-Process -Name "diagnode-agent" -ErrorAction SilentlyContinue)) { break }
        Start-Sleep -Milliseconds 500
    }

    $AllDirs = @("C:\ProgramData\DiagNode", (Join-Path $env:LOCALAPPDATA "DiagNode")) | Select-Object -Unique
    foreach ($dir in $AllDirs) {
        if (Test-Path $dir) {
            for ($r = 0; $r -lt 6; $r++) {
                Remove-Item -Path $dir -Recurse -Force -ErrorAction SilentlyContinue
                if (-not (Test-Path $dir)) { break }
                Start-Sleep -Milliseconds 500
            }
        }
    }

    Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name $TaskName -ErrorAction SilentlyContinue
    Remove-ItemProperty -Path "HKLM:\Software\Microsoft\Windows\CurrentVersion\Run" -Name $TaskName -ErrorAction SilentlyContinue

    Write-Host "DiagNode Agent berhasil di-uninstall bersih tak tersisa." -ForegroundColor Green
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
