<#
.SYNOPSIS
    Jisr (جِسر) — Zero-Latency USB Bridge Script (ADB Reverse)
.DESCRIPTION
    Tunnels Jisr Control/AudioRelay (8765) and Net-Bridge Proxy (8766)
    directly over USB to your connected Android Tablet/Phone.
    Benefits: 15-30ms AudioRelay via AudioWorklet (localhost SecureContext),
    zero Wi-Fi exposure, and zero-root internet sharing.
#>

$ErrorActionPreference = "Stop"

$ControlPort = 8765
$ProxyPort = 8766

Write-Host "=== Jisr USB Zero-Latency Bridge ===" -ForegroundColor Yellow

if (-not (Get-Command adb -ErrorAction SilentlyContinue)) {
    Write-Host "[ERROR] 'adb' was not found in PATH." -ForegroundColor Red
    Write-Host "Download Android Platform-Tools (free) and add the folder to Windows PATH." -ForegroundColor Cyan
    exit 1
}

$devices = (adb devices) | Select-String "`tdevice$"
if (-not $devices) {
    Write-Host "[WARN] No authorized Android device detected via USB." -ForegroundColor Red
    Write-Host "1. Connect your tablet/phone via USB cable." -ForegroundColor Gray
    Write-Host "2. Enable USB Debugging in Developer Options and accept the RSA prompt." -ForegroundColor Gray
    exit 1
}

Write-Host "[OK] Device detected. Setting up USB tunnels..." -ForegroundColor Green
adb reverse "tcp:$ControlPort" "tcp:$ControlPort"
adb reverse "tcp:$ProxyPort" "tcp:$ProxyPort"

Write-Host ""
Write-Host "[READY] USB Tunnels Active:" -ForegroundColor Green
Write-Host "  - Jisr Dashboard & AudioRelay : http://127.0.0.1:$ControlPort" -ForegroundColor Yellow
Write-Host "  - Jisr Reverse Internet Proxy : 127.0.0.1:$ProxyPort (Set in Android Wi-Fi/USB Proxy)" -ForegroundColor Cyan
Write-Host ""
Write-Host "Open http://127.0.0.1:$ControlPort on your tablet Chrome browser and tap 'Add to Home Screen'." -ForegroundColor White
