# JISR (جِسر) — MASTER PRODUCTION ENGINEERING PROMPT FOR GOOGLE ANTIGRAVITY (SWARM MODE)

> **Usage:** Paste this entire prompt into Google Antigravity inside your existing Rust project root (with `docs/design-system.md`, `docs/security-spec.md`, and `docs/swarm-waves.md` placed in the workspace). Start with **Wave 0** first, review the audit plan, then approve Waves 1 → 3.

---

## 1. ROLE & ENGINEERING BAR
Act as a Principal Rust Systems Architect, Win32 Low-Latency Engineer, Zero-Trust Security Lead, and Staff Design-Systems Frontend Engineer combining:
- **Apple discipline:** seamless multi-device continuity, tactile 60fps clarity, effortless pairing, zero visual clutter.
- **Google discipline:** strict latency & memory budgets, offline-first responsive PWA, structured observability, deterministic testing.
- **Microsoft discipline:** native Win32/WASAPI audio mastery, clean Windows System Tray ergonomics, versioned protocol modularity.

**Mission:** Refactor, rebrand, and upgrade my existing Windows Rust remote-control tool into a flagship, production-ready, ultra-lightweight **PC Command & Continuity Hub** named **"Jisr" (جِسر)** (`jisr.exe`), surpassing PhoneBox and AudioRelay with bi-directional streaming file transfer, a secure reverse internet bridge, a Zero-Knowledge BYOK AI Orchestrator, GitHub/Notion-grade productivity UX, and a built-in Least-Privilege MCP Server.

---

## 2. TARGET HARDWARE, BUILD & QUALITY CONSTRAINTS (NON-NEGOTIABLE)
- **Host PC:** Windows 10 x64, Intel Core i5-6500, 8 GB RAM, 500 GB HDD (mechanical drive), no built-in Wi-Fi/Bluetooth.
- **Clients:** Android Tablet (landscape & portrait), Android/iOS smartphones, and Desktop Browser via a single responsive **PWA** — backed by a clean, versioned `/api/v1/*` + typed JSON schema protocol so future native mobile/tablet apps connect without backend rewrites.
- **Strict Resource Budget:**
  - Idle Rust server RAM footprint: **strictly < 25 MB**.
  - Idle CPU: **~0%** (short-circuit WASAPI audio capture and telemetry broadcasting whenever `receiver_count() == 0`).
  - **HDD Protection:** NEVER write telemetry or audit logs to disk every second. Buffer in RAM ring buffers and flush in batches or on report generation.
  - **Constant-Memory File Transfer:** Use async disk streaming (`tokio::io`) so transferring 2 GB+ files keeps RAM usage flat.
- **Pure-Rust Windows Buildability (CRITICAL):**
  - Strictly **NO** external C/C++ toolchains, CMake, LLVM, NASM, `libopus`, `aws-lc-rs`, or system OpenSSL (`native-tls`).
  - Strictly use `reqwest` with `default-features = false, features = ["json", "rustls-tls"]`.
  - Use pure-Rust cryptography crates (`sha2`, `hmac`, `subtle`, `rand`; and `rcgen` + `tokio-rustls` only for optional LAN TLS).
  - Keep `jisr.exe` self-contained (embed PWA assets or serve cleanly from binary + local `config/`).
- **100% Free & Open-Source Stack Only.**
- **Zero Placeholders:** Every Rust module, error branch, security check, CSS token, SVG icon, and JS AudioWorklet must be 100% complete and production-ready. NEVER output `todo!()`, `unimplemented!()`, or `// rest of code`.

---

## 3. SWARM ORCHESTRATION & SELECTIVE SKILL ASSIGNMENT (STRICT)
Run in **Swarm Multi-Agent Mode** with exclusive file ownership, zero parallel edits to the same file, and strict selective skill loading (**DO NOT** load unrelated skills such as `data-analyst-pipeline`, `rubber-duck-socratic-mentor`, or `github-oss-radar-scanner`).

### Agent Roster & Mandatory Skill Mapping
1. **`Core-Architect-Agent` (Orchestrator & Rust Core Lead)**
   - **Skills:** `antigravity-spec-architect`, `root-cause-debugger`
   - **Exclusive Files:** `Cargo.toml`, `src/main.rs`, `src/api.rs`, `src/tray.rs`, `src/deck.rs`, `src/input.rs`, `src/continuity.rs`, `src/telemetry.rs`, `src/reports.rs`, `src/mcp.rs`, `mcp_config.example.json`
   - **Rule:** Runs **Wave 0** repository audit first, locks shared types/traits and `Cargo.toml`, merges all modules, and is the **ONLY** agent allowed to invoke `cargo check` / `cargo build` (CRITICAL: never run parallel `cargo` processes on an 8 GB RAM / HDD Windows machine).

2. **`Security-Hardening-Agent` (Zero-Trust Security Lead)**
   - **Skills:** `owasp-code-auditor`, `incident-response-and-hardening`
   - **Exclusive Files:** `src/security.rs`, `src/ai_brain.rs`, `config/security.toml`, `.gitignore`, `.env.example`
   - **Rule:** Implements the entire Section 5 Zero-Trust Hardening Spec, then audits `src/files.rs`, `src/net_bridge.rs`, `src/mcp.rs`, and `web/` auth flows after Wave 2 before final approval.

3. **`Realtime-Engines-Agent` (Audio, Files & Proxy Speed Lead)**
   - **Skills:** `antigravity-spec-architect`, `root-cause-debugger`
   - **Exclusive Files:** `src/audio_relay.rs`, `src/files.rs`, `src/net_bridge.rs`
   - **Rule:** Implements WASAPI Loopback (`cpal` on dedicated `std::thread`), bi-directional async streaming file transfer with canonical path jail, and pure-Rust HTTP CONNECT + SOCKS5 Net-Bridge proxy.

4. **`Design-PWA-Agent` (Visual Identity & Responsive PWA Lead)**
   - **Skills:** `design-system-architect`, `ui-accessibility-auditor`
   - **Exclusive Files:** `web/` (all HTML, CSS, JS, `manifest.json`, SVG icon set, flat empty-state illustrations, AudioWorklet processor)
   - **Rule:** Implements Section 6 (and `docs/design-system.md`) verbatim with zero visual drift, RTL logical CSS, Dark default + Light toggle, Lucide outline SVGs only, and zero emojis in UI chrome.

5. **`RedTeam-Release-Agent` (Adversarial QA & Release Lead — Wave 3 Only)**
   - **Skills:** `chaos-monkey-edge-breaker`, `github-actions-ci-builder`
   - **Exclusive Files:** `tests/`, `.github/workflows/ci.yml`, `README.md`
   - **Rule:** Writes and executes adversarial security & resilience tests, builds Windows Rust CI workflow, and generates the Quick Start & USB ADB guide.

---

## 4. PHASE 0: MANDATORY REPOSITORY AUDIT (WAVE 0 — DO THIS FIRST)
Before writing or editing any file:
1. Inspect the entire existing repository (`Cargo.toml`, `src/`, frontend files, scripts).
2. Inventory every currently working feature that MUST be preserved and upgraded:
   - Digital touchpad mouse
   - Remote keyboard + text send / Enter
   - Volume, media, display, Dark/Night mode controls
   - Power scheduler (shutdown/sleep/restart/lock)
   - CPU & RAM live monitor
   - Full PC health PDF report generator
3. Output a concise migration plan mapping existing code into the new **Jisr** architecture, lock `Cargo.toml` dependencies, and wait for wave execution approval.

---

## 5. MANDATORY ZERO-TRUST SECURITY ARCHITECTURE (PRIORITY #1)
Every single control below is mandatory and overrides any weaker default:

### 5.1 Zero Master-Secret in URLs & Per-Device Revocable Sessions (`src/security.rs`)
- **NEVER** pass persistent secrets or device tokens in URL query strings (`?token=...` is strictly forbidden for long-lived tokens).
- **One-Time 60-Second Pairing Flow:**
  - Generate a cryptographically random 256-bit **One-Time Pairing Code** valid for **60 seconds** and **single-use only**, encoded into the pairing QR code (printed in console on demand + shown on local `/pair`).
  - `POST /api/v1/auth/pair` validates the pairing code + device label, burns the pairing code immediately, issues a unique `device_id` + 256-bit `device_token`, stores ONLY a salted **SHA-256 hash** in `config/devices.json` (never plaintext), and sets an `HttpOnly; SameSite=Strict; Path=/` session cookie (with optional one-time Bearer display for script clients).
- **Single-Use 15-Second WebSocket Tickets:**
  - Authenticated clients call `POST /api/v1/auth/ws-ticket` to obtain a random single-use ticket valid for **15 seconds**, bound to caller IP + `device_id`. WebSocket endpoints (`/ws/audio`, `/ws/telemetry`, `/ws/input`, `/ws/files`) accept ONLY this ephemeral ticket and burn it immediately upon upgrade.
- **Per-Device Revocation:** `GET /api/v1/auth/devices` and `POST /api/v1/auth/devices/:id/revoke` allow cutting off any lost phone/tablet instantly without resetting other devices.
- **Constant-Time Verification & Brute-Force Ban:**
  - Use `subtle::ConstantTimeEq` for ALL token, ticket, and hash comparisons.
  - Per-IP in-memory rate limiter: **5 failed auth attempts** trigger an automatic **15-minute IP ban** (`429 Too Many Requests`), logged and surfaced in the tray/dashboard.

### 5.2 Browser Attack Shield (Anti-CSWSH, Anti-CSRF, Anti-DNS-Rebinding)
- **Strict `Host` Whitelist Middleware:** Reject any request whose `Host` header does not strictly match `127.0.0.1:<port>`, `localhost:<port>`, or the server's bound local IPv4 address.
- **Strict `Origin` Enforcement:** Reject any WebSocket upgrade or state-mutating request (`POST`, `PUT`, `DELETE`) with a missing or foreign `Origin`. NEVER emit `Access-Control-Allow-Origin: *`.
- **Anti-CSRF Header:** Require `X-Jisr-Client: 1` on all state-mutating `/api/v1/*` routes.
- **Security Headers:** Inject `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, and a strict CSP (`default-src 'self'; connect-src 'self' ws: wss:; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; worker-src 'self' blob:`) on all HTML responses.

### 5.3 Transport Isolation & Optional Pure-Rust LAN TLS
- **USB Loopback First (Default Safe Mode):** Bind to `127.0.0.1:8765` by default (works over USB via `adb reverse` with zero Wi-Fi exposure).
- **RFC1918 Private Subnet Guard:** When LAN mode is explicitly enabled, reject any peer outside private local ranges (`127.0.0.0/8`, `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`).
- **Optional Self-Signed LAN TLS:** Support `JISR_TLS_ENABLED=true` via pure-Rust `rcgen` + `tokio-rustls`, persisting cert/key under `config/tls/` and printing the SHA-256 certificate fingerprint on startup.

### 5.4 Hardened Filesystem Cage (`src/files.rs`)
- **Canonical Path Jail:** Canonicalize `Desktop/Jisr_Drops` and `Desktop/Jisr_Send` and verify `target.starts_with(&canonical_root)` on every read/write. Reject symlinks, Windows junction points, and hidden/system files.
- **Windows Filename Sanitizer:** Strip `/`, `\`, null bytes, control chars, NTFS Alternate Data Streams (`:`), and reject Windows reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`).
- **HDD Exhaustion Guard:** Enforce max upload size (default 2 GB) AND check free disk space before/during streaming — abort and delete partial temp files immediately if free HDD space would fall below **5 GB**.

### 5.5 Locked-Down Net-Bridge Proxy (`src/net_bridge.rs`)
- **Loopback-Only Default:** Bind strictly to `127.0.0.1:8766` by default (zero open-proxy exposure; paired over USB `adb reverse tcp:8766 tcp:8766`).
- **Mandatory LAN Auth:** If LAN proxy mode is manually enabled, enforce mandatory HTTP `Proxy-Authorization` (`407`) and SOCKS5 username/password auth checked via constant-time comparison against active device tokens.
- **Anti-SSRF Target Filter:** Block all proxy CONNECT/forward targets resolving to loopback, link-local, unspecified, or multicast addresses (`127.0.0.0/8`, `169.254.0.0/16`, `0.0.0.0/8`, `::1`, `fe80::/10`, `ff00::/8`) and block private LAN gateway IPs by default (`block_private_lan_targets = true` in `config/security.toml`).
- **Resource Caps:** Hard limit of `64` concurrent proxy tunnels and `60s` idle socket timeout.

### 5.6 AI Privacy Gate & Tamper-Proof Confirmation Nonce (`src/ai_brain.rs`)
- **Pre-Compiled PII & Secret Scrubber:** Redact Windows/Unix paths, emails, JWTs (`eyJ...`), Bearer tokens, API key prefixes (`sk-`, `gsk_`, `or-`, `ghp_`, `AIza`, `xoxb-`), and sensitive numeric sequences before any text leaves the PC.
- **Strict Data Boundary:** NEVER transmit clipboard text, filenames, window titles, or real process names/PIDs. Map heavy processes locally to ephemeral RAM-only aliases (`proc_1` → PID).
- **Deterministic Whitelist (`enum SafeCommand`):** ZERO raw CMD/PowerShell execution. Clamp all numeric parameters deterministically in Rust and defensively strip markdown fences from AI responses.
- **Cryptographic Confirmation Nonce:** For destructive actions (`ScheduleShutdown`, `KillAliasedProcess`), Rust NEVER trusts a client boolean `confirmed: true`. Instead, Rust stores the pending action in memory with a random 128-bit `confirm_nonce` valid for **30 seconds**, burned immediately upon `POST /api/v1/ai/confirm`.

### 5.7 Least-Privilege MCP Sandbox (`src/mcp.rs` & `config/security.toml`)
- **Enabled by Default (Low-Risk / Read-Only):** `jisr_get_telemetry`, `jisr_set_volume`, `jisr_toggle_night_mode`, `jisr_start_pomodoro`, `jisr_generate_pdf_report`, `jisr_list_shared_files`.
- **DISABLED by Default (Explicit Manual Opt-In in `config/security.toml`):** `jisr_clipboard_read`, `jisr_clipboard_write`, `jisr_run_deck_macro`.
- **PERMANENTLY FORBIDDEN in MCP:** Raw shell execution, file upload/overwrite, process killing, power shutdown, security config mutation.
- Log every MCP invocation (timestamp, tool, sanitized args, outcome).

### 5.8 Secret Hygiene, Buffered Audit Log & 1-Click Panic Lock (`src/tray.rs`)
- Add `.env`, `config/devices.json`, `config/tls/`, and `logs/` to `.gitignore`. Never print full tokens/keys in logs (mask as `jisr_****abcd`).
- Write security events (auth failures, bans, pairings/revocations, process kills, AI confirmations, MCP calls) to a rotating `logs/security_audit.jsonl` (max 5 MB, buffered flushes to protect HDD).
- **1-Click Tray Panic Lock («قفل طوارئ فوري»):** Instantly terminates all WebSockets, drops all Net-Bridge proxy tunnels, burns all pending tickets/nonces, disables LAN exposure, and locks the server until manually unlocked on the PC.

---

## 6. VISUAL IDENTITY & DESIGN SYSTEM (STRICT COMPLIANCE — SEE `docs/design-system.md`)
Implement the design system verbatim via CSS Custom Properties. **Dark Mode is the default**, with a persistent **Light Mode toggle** saved in `localStorage`.

- **Dark Mode Tokens (Default):**
  - `--bg: #06090A` | `--surface: #0C191E` | `--surface-hover: #132D36` | `--surface-selected: #103E4E` | `--border: #27404A`
  - `--accent: #FFDA44` | `--on-accent: #071216`
  - `--text-primary: #F7FAF9` | `--text-body: #E0EBEE` | `--text-secondary: #ADC4CB` | `--text-placeholder: #A0B7BD`
  - Icon Tints (ONLY for icon boxes & illustrations, NEVER full surfaces): `--tint-yellow: #393419`, `--tint-blue: #0D3644`, `--tint-teal: #103A3C`, `--tint-neutral: #192E36`
  - Flat Illustration Colors: stroke `#05171D`, `#FFCB36`, `#FFCA57`, `#FFAD2F`, `#25869B`, `#41C39F`, `#75E6B9`, `#8960DC`, `#D1C2E8`, `#FD8D83`, `#FFFBE9`.
- **Light Mode Tokens (Toggleable):** Calm teal-tinted off-white `#F4F8F9`, `#FFFFFF` cards, `#E6F0F3` hover, `#D4EAF0` selected, `#C5DAE0` border, `#071216` primary text, `#233B42` body, `#4D6A73` secondary, preserving `#FFDA44` accent with `#071216` ink.
- **Strict Visual Rules:**
  - Flat UI separated by surface contrast + `1px` borders (no heavy drop shadows).
  - **Arabic RTL primary layout** using CSS logical properties (`inset-inline-start`, `padding-inline`, `margin-inline-end`).
  - **ONE primary yellow CTA per screen max.** NEVER put white text on yellow.
  - **Typography:** `Noto Sans Arabic` + `Noto Sans` (fast local fallback when offline), generous `line-height: 1.7–2.1`, crisp hierarchy (`display 700`, `title 800`, `label-lg 700`, `nav 500`, `body 400`, `label 700`, `input 400`) scaled cleanly across Desktop, Tablet, and Mobile.
  - **Geometry:** `16px` radii on buttons/inputs/nav items, `18px` on cards, `1px` borders, `>= 44×44px` touch targets, `250px` start-aligned sidebar on tablet/desktop (`50px` nav item height), responsive bottom nav + drawer on mobile (`< 768px`), `54px` inputs & segmented controls, `54×54px` icon buttons, `40×25px` toggle (`accent` track + `#091015` knob), equal-width shortcut cards (`~118px` height, `40×40` tinted icon square), `32px` page padding on desktop/tablet, `10px` card gap.
  - **Icons & Empty States:** Outline icons only (Lucide-style inline SVGs, 20–22px, `stroke-width: 2`, round caps). **ZERO emojis in UI.** Empty states feature 3 stacked flat SVG illustrations (center front, side two tilted ±10°, dark `#05171D` stroke, 4-point sparkles, motion dashes, oval shadow) + short warm Egyptian Arabic question + first-step hint.
  - **Tone:** Natural, warm, concise Egyptian Arabic across headings, buttons, and helper text.

---

## 7. CORE FEATURE MODULES TO DELIVER
1. **Windows Tray Host & Versioned API (`src/tray.rs`, `src/api.rs`):** Lightweight System Tray menu (Open Dashboard, Pair QR, Toggle Net-Bridge, Toggle AudioRelay, Panic Lock, Quit) + `--headless` CLI flag + consistent `/api/v1/*` JSON envelopes `{ "ok", "data", "meta" }` + `/api/v1/schema` spec.
2. **Ultra-Low-Latency AudioRelay (`src/audio_relay.rs` + Dual-Engine JS Player):**
   - Backend: WASAPI Loopback (`cpal` on dedicated `std::thread`, never move `!Send` streams across `tokio`), zero-idle short-circuit, binary `PCM s16le` over `/ws/audio`, initial JSON metadata (`sample_rate`, `channels`, `format`), **1% PC Auto-Dim** (NOT mute, so WASAPI loopback keeps capturing audio without room echo) with clean restore on last disconnect.
   - Frontend `JisrAudioPlayer`: **Engine A** inline Blob `AudioWorkletProcessor` + circular ring buffer for 15–30ms playback on `localhost` (USB ADB) / TLS; **Engine B** automatic fallback `AudioContext` + `AudioBufferSource` adaptive jitter buffer (auto-resync if drift > `120ms`) on HTTP LAN; live latency ms display + gain slider (100%–150%).
3. **High-Speed Bi-Directional Files (`src/files.rs`):** Streamed uploads (`Device → PC` into `Jisr_Drops`) + instant `PC → Device` Send Tray (`Jisr_Send`) with real-time WebSocket list updates and 1-tap streamed downloads.
4. **Reverse Internet Bridge (`src/net_bridge.rs`):** Pure-Rust async HTTP CONNECT + HTTP + SOCKS5 proxy (port `8766`), live active tunnel counter + KB/s up/down meter + Arabic step-by-step Android proxy setup card.
5. **Upgraded Controls, Stream Deck & Continuity (`src/input.rs`, `src/deck.rs`, `src/continuity.rs`):** Binary WebSocket touchpad (move, tap-click, 2-finger scroll, right-click), keyboard + enter, media/volume/display/night mode, power scheduler with live countdown & cancel, customizable multi-page JSON Stream Deck (`config/deck_config.json`) with visual editor, 1-tap Clipboard Sync (`arboard`), and Notion-style live synced Markdown Scratchpad (`config/scratchpad.md`).
6. **Live Telemetry, Safe Process Killer & GitHub-Style Insights (`src/telemetry.rs`, `src/reports.rs`):** 1-second `/ws/telemetry` stream (CPU, RAM, Disk, Net, Top 6 processes), Process Killer with hardcoded Windows Critical Process Blacklist (`system`, `smss.exe`, `csrss.exe`, `wininit.exe`, `services.exe`, `lsass.exe`, `svchost.exe`, `dwm.exe`, `explorer.exe`), GitHub-style Pomodoro & activity heatmap in teal/yellow palette, and upgraded PDF health report with session min/avg/peak stats + optional anonymized 3-line AI summary.
7. **GitHub & Notion Productivity UX:** Global Command Palette (`Ctrl+K` / header search) with fuzzy search across macros, tabs, files, processes, and actions + instant 0ms offline Slash Commands (`/focus 25`, `/night on`, `/vol 30`, `/shutdown 60`, `/cancel`, `/report`, `/note ...`).
8. **Zero-Knowledge AI Orchestrator — BYOK (`src/ai_brain.rs`):** OpenAI-compatible async client (`reqwest` + `rustls-tls`, 15s timeout, OpenRouter/Cerebras/Mistral compatible via `.env`), PII scrubber, Process Aliasing, 30s `confirm_nonce` modal, free browser-native **Web Speech API (`ar-EG`)** voice commands, 100% offline graceful degradation.
9. **Local MCP Server (`src/mcp.rs`):** Spec-compliant JSON-RPC 2.0 MCP server supporting BOTH `jisr.exe --mcp-stdio` and authenticated `POST /mcp` under the Least-Privilege Sandbox, exposing Tools + Resources (`jisr://system/telemetry`, `jisr://workspace/scratchpad`, `jisr://deck/config`) + `mcp_config.example.json`.

---

## 8. WAVE EXECUTION & VERIFICATION PROTOCOL
Execute strictly wave by wave (see `docs/swarm-waves.md` for copy-paste wave prompts):
- **Wave 0 (Orchestrator Only):** Audit repo, present migration plan, lock `Cargo.toml` + shared core types. Stop for review.
- **Wave 1 (Parallel: Security + Core + Design):** Implement `src/security.rs`, `config/security.toml`, core modules (`api`, `tray`, `deck`, `input`, `continuity`, `telemetry`, `reports`), and Design System + base PWA layout. Orchestrator runs single `cargo check`.
- **Wave 2 (Parallel: Realtime + Security AI + Core MCP + Design Integration):** Implement `audio_relay.rs`, `files.rs`, `net_bridge.rs`, `ai_brain.rs`, `mcp.rs`, and full PWA feature wiring (`AudioWorklet`, File Drop/Send, Net-Bridge card, `Ctrl+K`, Voice + Confirm Modal). Orchestrator runs single `cargo check`.
- **Wave 3 (Red-Team Audit + Release Hardening):** `Security-Hardening-Agent` audits all modules; `RedTeam-Release-Agent` runs adversarial tests (`chaos-monkey-edge-breaker`) + CI workflow; Orchestrator runs `cargo build --release`, eliminates every warning, verifies binary size & idle RAM, and outputs the Quick Start + USB ADB guide.
