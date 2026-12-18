@echo off
title Jisr (Rust Native) - Auto Tablet ^& USB Setup
echo ============================================================
echo   Jisr // PC Command ^& Continuity Hub (Rust Native) - Setup
echo ============================================================
echo.
set "EXE=%~dp0jisr.exe"
if not exist "%EXE%" (
  echo [!] jisr.exe not found yet. Building release binary with Cargo...
  cd /d "%~dp0"
  cargo build --release
  copy /y "%~dp0target\release\jisr.exe" "%EXE%" >nul
)

echo [1/3] Loopback-First Security Notice:
echo       - USB / ADB Reverse mode (127.0.0.1:8765) requires NO inbound firewall rule.
echo       - Use LAN Wi-Fi Firewall rule ONLY if you enable LAN mode inside Jisr settings.
choice /C YN /N /M "Add optional LAN Wi-Fi Firewall Rule (TCP 8765 - Private)? [Y/N]: "
if errorlevel 2 goto skip_fw
powershell -NoProfile -Command "Start-Process powershell -Verb RunAs -Wait -ArgumentList '-NoProfile -Command \"if (-not (Get-NetFirewallRule -DisplayName ''Jisr Control Hub (TCP 8765)'' -ErrorAction SilentlyContinue)) { New-NetFirewallRule -DisplayName ''Jisr Control Hub (TCP 8765)'' -Direction Inbound -Protocol TCP -LocalPort 8765 -Profile Private -Action Allow | Out-Null }; Write-Host ''Firewall rule ready!''\"'"
:skip_fw

echo.
echo [2/3] Enabling automatic background startup with Windows and starting Jisr daemon...
start "" "%EXE%" --enable-autostart --daemon
timeout /t 1 /nobreak >nul

echo [3/3] Opening Jisr Desktop Console...
start "" "%EXE%"
echo.
echo Done! Open "Pairing / Devices" in Jisr or run scripts\usb-zero-latency.ps1 for USB ADB mode.
pause
