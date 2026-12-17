# JISR (جِسر) — ZERO-TRUST SECURITY SPECIFICATION & RED-TEAM CHECKLIST

## Threat Model Summary
Jisr controls host keyboard/mouse input, system audio, clipboard, file transfers, power states, an outbound network proxy, an AI orchestrator, and an MCP server. Any vulnerability equals **Full Host Compromise**. Therefore, Jisr enforces strict defense-in-depth with zero bloat and pure-Rust cryptography.

## Mandatory Controls Matrix
1. **Authentication & Sessions (`src/security.rs`)**
   - No persistent secrets in URLs (`?token=` forbidden for device/master tokens).
   - 256-bit One-Time Pairing Code (60s TTL, single-use, QR-encoded).
   - Per-device 256-bit tokens stored strictly as salted SHA-256 hashes in `config/devices.json`.
   - Browser sessions use `HttpOnly; SameSite=Strict; Path=/` cookies.
   - Single-use 15-second IP+device-bound WebSocket tickets via `POST /api/v1/auth/ws-ticket`.
   - Individual device listing & 1-click revocation.
   - `subtle::ConstantTimeEq` for all secret/hash comparisons.
   - In-memory per-IP rate limiter: 5 auth failures → 15-minute ban (`429`).

2. **Browser & Network Attack Shield**
   - Strict `Host` header whitelist (eliminates DNS Rebinding).
   - Strict `Origin` validation on all WebSocket upgrades and state-mutating HTTP methods (eliminates CSWSH & CSRF). No wildcard CORS (`*`).
   - Required `X-Jisr-Client: 1` header on state-changing `/api/v1/*` routes.
   - Security headers: `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, strict CSP.
   - Default loopback-only binding (`127.0.0.1`), RFC1918 private subnet check when LAN mode is enabled, optional pure-Rust TLS (`rcgen` + `tokio-rustls`).

3. **Filesystem Cage (`src/files.rs`)**
   - Canonical root enforcement (`target.starts_with(&canonical_root)`).
   - Reject symlinks, Windows junction points, hidden/system files.
   - Reject `/`, `\`, null bytes, control chars, NTFS ADS (`:`), and Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`).
   - Streamed writes with configurable max file size (default 2 GB) and **5 GB minimum free HDD guard**.

4. **Net-Bridge Proxy (`src/net_bridge.rs`)**
   - Default `127.0.0.1:8766` (USB `adb reverse` safe mode).
   - Mandatory HTTP `407` / SOCKS5 auth when LAN mode is enabled.
   - Anti-SSRF destination filter blocking loopback, link-local (`169.254.0.0/16`), multicast, unspecified, IPv6 local, and private LAN gateway targets by default.
   - Hard cap of 64 concurrent tunnels + 60s idle timeouts.

5. **AI Privacy Gate & MCP Least-Privilege Sandbox (`src/ai_brain.rs`, `src/mcp.rs`)**
   - Pre-compiled regex scrubber redacting paths, emails, JWTs, Bearer tokens, and API keys (`sk-`, `gsk_`, `or-`, `ghp_`, `AIza`, `xoxb-`).
   - Ephemeral RAM-only Process Aliasing (`proc_1` → PID).
   - Strict `enum SafeCommand` whitelist; ZERO raw shell execution.
   - Server-issued 128-bit `confirm_nonce` (30s TTL, single-use) for `ScheduleShutdown` and `KillAliasedProcess`.
   - MCP high-risk tools (`jisr_clipboard_read`, `jisr_clipboard_write`, `jisr_run_deck_macro`) DISABLED by default in `config/security.toml`. Destructive tools permanently excluded from MCP.

6. **Auditability & Emergency Stop**
   - Rotating buffered `logs/security_audit.jsonl` (max 5 MB).
   - 1-click System Tray Panic Lock («قفل طوارئ فوري»).

## Red-Team Verification Checklist (Must Pass in Wave 3)
- [ ] Reusing a burned WebSocket ticket returns `401 Unauthorized`.
- [ ] Expired pairing code (>60s) or reused pairing code returns `401 Unauthorized`.
- [ ] Cross-origin `fetch()` or `new WebSocket()` from a foreign `Origin` returns `403 Forbidden`.
- [ ] Request with spoofed `Host: evil.com` returns `403 Forbidden`.
- [ ] 6 consecutive invalid auth attempts trigger `429 Too Many Requests` and audit log entry.
- [ ] Upload/download attempting `../../Windows/win.ini`, `CON.txt`, or `safe.txt:ads` returns `400 Bad Request`.
- [ ] Proxy `CONNECT 127.0.0.1:8765` or `CONNECT 169.254.169.254:80` is blocked (`403`).
- [ ] AI prompt injection attempting shell commands or skipping `confirm_nonce` is rejected.
- [ ] MCP calls to disabled clipboard/macro tools return permission-denied error by default.
- [ ] Tray Panic Lock immediately drops all active WebSocket/proxy connections.
