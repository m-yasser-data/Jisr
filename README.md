# Jisr (جِسر) — Zero-Trust Windows PC Command, Audio Hub & Continuity Hub (v1.1)

**Jisr (جِسر)** is a single-binary, Pure-Rust Zero-Trust local control center for **Windows** that bridges your PC and Android tablet or phone over USB (`adb reverse`) or optional RFC1918 LAN/TLS without cloud relays or C/C++ build dependencies.

**جِسر (Jisr)** هو مركز تحكم محلي أحادي الملف مبني بالكامل بلغة **Rust** لنظام **Windows**، يربط الحاسوب بالتابلت أو الهاتف عبر المتصفح (PWA) بزمن استجابة منخفض جداً عبر كابل USB أو الشبكة المحلية الاختيارية من دون خدمات سحابية أو اعتماديات C/C++.

---

## Architecture Highlights (v1.1)

- **Pure-Rust Stack & Zero Banned Crates:** Built on `tokio`, `axum`, `tokio-rustls` (`ring`), `rcgen`, `cpal`, and `windows-sys` with zero `openssl-sys`, `native-tls`, `aws-lc-rs`, or `libopus`.
- **Precision Dual-Theme Design System (Dark & Light):** Semantic CSS tokens (`#0B0E14` Obsidian Dark / `#F4F6F9` Cool Alabaster Light), WCAG AA contrast, Arabic RTL (`Cairo` / system font), and 44px+ touch targets for 10–11" tablets.
- **Confirmed Power Controls & Smart Guards:** `Shutdown`, `Restart`, `Sleep`, `Hibernate`, and `Lock` protected by single-use HMAC `confirm_nonce`, explicit Win32 `SeShutdownPrivilege` handling, Idle/CPU Quiet guards, and Windows Event `1074/1075` sync.
- **Jisr Audio Hub (PC -> Tablet):** Dedicated `jisr-audio-relay` WASAPI loopback thread with capture device selection, `Low / Balanced / Stable` adaptive drift presets, Pure-Rust **IMA-ADPCM (4:1)** Wi-Fi codec + raw **PCM** USB mode, `Keep / 1% Dim / Mute` speaker restoration, live VU/bitrate HUD, and Wake Lock + Media Session support.
- **Zero-Ghost-Mic Virtual Microphone (Tablet -> PC):** Dedicated `jisr-mic-uplink` thread streaming mono browser `AudioWorklet` capture (`16 / 24 / 48 kHz`) with Pure-Rust linear resampling, Gain (`0.5x–3.0x`), RMS Noise Gate, Push-to-Talk (`PTT`) & Live modes, `Feedback Loop Guard`, and instant stream termination on disconnect or Panic Lock.
- **RAM-Only Smart Clipboard, Share Drop & Voice-to-Cursor:** 20-item RAM ring buffer with automatic secret scrubbing (`sk-`, `ghp_`, `AIza`, `Bearer`, `JWT`, password patterns), 5-minute Privacy Pause, `POST /api/continuity/share-drop` for MacroDroid (strict `http://`/`https://` scheme allowlist), and `ar-EG`/`en-US` Voice-to-Cursor guarded against system/shell windows.
- **Streaming File Cage, Net-Bridge Proxy, BYOK AI & MCP:** Bounded-RAM file cage (`Jisr_Drops` / `Jisr_Send`), SSRF-hardened HTTP/SOCKS5 proxy, Zero-Knowledge AI orchestrator (`proc_N` aliasing), and least-privilege MCP (`--mcp-stdio` & `POST /mcp`).

---

## Quick Start (USB `adb reverse` — Recommended)

### 1. Start Jisr on Windows

```powershell
# Interactive console + system tray
.\target\release\jisr.exe

# Background daemon + tray icon
.\target\release\jisr.exe --daemon
```

### 2. Enable USB Tunnel on Android Tablet

Enable **USB Debugging** on the tablet and ensure `adb` is in Windows `PATH`:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\usb-zero-latency.ps1
```

Or manually:

```powershell
adb reverse tcp:8765 tcp:8765
adb reverse tcp:8766 tcp:8766
```

Open **`http://127.0.0.1:8765`** on the tablet browser (`127.0.0.1` grants Secure Context automatically for `AudioWorklet` and Microphone access).

---

## Tablet Mic Uplink Setup (Free VB-Cable Guide)

To use your tablet as a live Windows microphone in Discord, Zoom, OBS, or Teams:

1. Download and install the free **VB-Audio Virtual Cable** driver on Windows (`VBCABLE_Setup_x64.exe` as Administrator, then reboot if prompted).
2. In Jisr **اللمس والوسائط -> مايك التابلت الافتراضي (Mic Uplink)**:
   - Select **`CABLE Input (VB-Audio Virtual Cable)`** as the PC output device.
   - Keep **Audio Hub** capture set to your normal speakers (e.g., `Speakers (Realtek)`) — Jisr's **Feedback Loop Guard** blocks selecting the same virtual cable for both simultaneously.
3. In Discord / Zoom / Windows Sound Settings, choose **`CABLE Output (VB-Audio Virtual Cable)`** as your Input Microphone.
4. Use **`فحص ذاتي`** to test mic levels, adjust **Noise Gate** & **Gain**, and hold **Push-to-Talk** (or toggle **Live**) whenever needed.

---

## MacroDroid Share Drop Integration

Send shared links or snippets directly from Android via MacroDroid HTTP POST:

- **Endpoint:** `POST http://127.0.0.1:8765/api/continuity/share-drop`
- **Headers:** `X-Jisr-Client: 1`, `Cookie: jisr_session=<token>`, `Content-Type: application/json`
- **Body:** `{"content":"https://example.com","open_if_url":true}`
- Non-HTTP schemes (`file://`, `javascript:`, `cmd://`, `data:`) are strictly rejected (`400 UNSAFE_URI_SCHEME`).

---

## Security Architecture (16 Red-Team Verified Pillars)

1. **Auth & Pairing:** 60s single-use 256-bit QR pairing, salted SHA-256 device tokens in `devices.json`, `HttpOnly; SameSite=Strict` cookies, `local_console_token` loopback separation.
2. **Rate Limit & Constant-Time Auth:** 15-min IP ban (`429`) after 5 failures, `subtle::ConstantTimeEq`.
3. **Perimeter Shields:** Host allowlist, Origin enforcement, `X-Jisr-Client: 1` CSRF guard, strict CSP/X-Frame-Options/nosniff headers.
4. **WebSocket Tickets:** 15s single-use IP+device-bound tickets (`/api/v1/auth/ws-ticket`).
5. **Process & Voice Safety:** 9 critical Windows processes + interactive shells blocked from kill and Voice-to-Cursor injection.
6. **Filesystem Cage:** NTFS ADS, traversal, hidden/system files, junctions, and Windows reserved device names blocked; 5 GB free disk floor.
7. **Anti-SSRF Proxy:** Blocks loopback, link-local (`169.254.0.0/16`), RFC1918 LAN targets, and HTTP header injection.
8. **Zero-Knowledge AI Brain:** Pre-compiled secret scrubber, `proc_N` process aliasing, 30s HMAC `confirm_nonce`.
9. **Least-Privilege MCP:** 6 safe read/control tools by default; clean stdout JSON-RPC 2.0 in `--mcp-stdio`.
10. **1-Click Panic Lock:** Terminates WS connections, Net-Bridge tunnels, Audio Hub, Mic Uplink, RAM clipboard ring, pairing codes, and nonces (`503 PANIC_LOCKED`).
11. **Confirmed Power Nonce & Privilege Check:** `confirm_nonce` + `SeShutdownPrivilege` + structured Win32 errors.
12. **RAM-Only Clipboard Scrubber & 5m Privacy Pause:** Zero HDD persistence; blocks leaked secrets before WS broadcast.
13. **Share Drop Scheme Guard:** Strict `http://`/`https://` and plain text validation.
14. **Voice-to-Cursor Guard:** Blocked on Panic Lock and protected/shell foreground processes.
15. **Pure-Rust Audio DSP:** Bit-exact IMA-ADPCM 4:1 codec + linear sample-rate resampler.
16. **Zero-Ghost-Mic & Feedback Loop Guard:** Default OFF mic state, zero audio disk writes, and mutual exclusion against audio loopback loops.

---

## Build, Test & Verification

```powershell
# 1. Verify Zero Banned Crates (must return empty)
Select-String -Path Cargo.toml,Cargo.lock -Pattern "aws-lc-rs|native-tls|openssl-sys|libopus"

# 2. Verify Frontend JavaScript Syntax
node --check web/app.js
node --check web/audio-worklet.js

# 3. Run Full Red-Team & Integration Test Suite
cargo test --target x86_64-pc-windows-msvc

# 4. Build Release Binary (Pure-Rust, LTO Thin, Stripped)
cargo build --release --target x86_64-pc-windows-msvc
```

---

## License

Licensed under the [MIT License](LICENSE).
