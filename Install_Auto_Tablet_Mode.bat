@echo off
title MIQAT (Rust Native) - Auto Tablet Setup
echo ============================================================
echo   MIQAT // Obsidian Power Glass (Rust Native) - Tablet Setup
echo ============================================================
echo.
set "EXE=%~dp0miqat.exe"
if not exist "%EXE%" (
  echo [!] miqat.exe not found yet. Building release binary with Cargo...
  cd /d "%~dp0"
  cargo build --release
  copy /y "%~dp0target\release\miqat.exe" "%EXE%" >nul
)

echo [1/3] Adding Windows Firewall rule for Tablet LAN (TCP 8765 - Private)...
powershell -NoProfile -Command "Start-Process powershell -Verb RunAs -Wait -ArgumentList '-NoProfile -Command \"if (-not (Get-NetFirewallRule -DisplayName ''MIQAT Tablet Remote (TCP 8765)'' -ErrorAction SilentlyContinue)) { New-NetFirewallRule -DisplayName ''MIQAT Tablet Remote (TCP 8765)'' -Direction Inbound -Protocol TCP -LocalPort 8765 -Profile Private -Action Allow | Out-Null }; Write-Host ''Firewall rule ready!''\"'"

echo.
echo [2/3] Enabling automatic background startup with Windows and starting Rust daemon...
start "" "%EXE%" --enable-autostart --daemon
timeout /t 1 /nobreak >nul

echo [3/3] Opening MIQAT Desktop Console...
start "" "%EXE%"
echo.
echo Done! Scan the QR code shown on screen from your tablet.
pause
