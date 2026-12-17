# JISR (جِسر) — SWARM EXECUTION PLAYBOOK (QUOTA-OPTIMIZED)

## Active Skills Required (Keep ONLY these 8 skills active; archive the rest in `_skills_vault`)
1. `antigravity-spec-architect`
2. `root-cause-debugger`
3. `owasp-code-auditor`
4. `incident-response-and-hardening`
5. `design-system-architect`
6. `ui-accessibility-auditor`
7. `chaos-monkey-edge-breaker`
8. `github-actions-ci-builder` (Wave 3 only)

> **Excluded Skills (Do NOT enable during build):** `data-analyst-pipeline`, `rubber-duck-socratic-mentor`, `github-oss-radar-scanner`.

---

## Step-by-Step Copy-Paste Commands for Antigravity

### Step 0 — Backup First (Run in your local terminal)
```powershell
git add .
git commit -m "backup before jisr swarm upgrade"
```

### Step 1 — Launch Wave 0 (Paste `START_HERE_PROMPT.md` + append this line)
```text
Execute WAVE 0 ONLY (`Core-Architect-Agent` with `antigravity-spec-architect`): audit the existing repository, verify all existing working features, define the Jisr module layout and pure-Rust `Cargo.toml`, and STOP for my approval before modifying code.
```

### Step 2 — Launch Wave 1 (After approving Wave 0)
```text
Wave 0 approved. Execute WAVE 1 in Swarm parallel mode:
- `Security-Hardening-Agent` (`owasp-code-auditor`, `incident-response-and-hardening`): build `src/security.rs`, `config/security.toml`, `.env.example`, `.gitignore`.
- `Core-Architect-Agent` (`antigravity-spec-architect`, `root-cause-debugger`): build `src/api.rs`, `src/tray.rs`, `src/deck.rs`, `src/input.rs`, `src/continuity.rs`, `src/telemetry.rs`, `src/reports.rs`.
- `Design-PWA-Agent` (`design-system-architect`, `ui-accessibility-auditor`): build the Design System CSS tokens (Dark default + Light toggle from `docs/design-system.md`), RTL shell, Lucide outline SVGs, flat empty-state SVGs, and base views.
At the end of Wave 1, ONLY `Core-Architect-Agent` wires modules and runs a single `cargo check`. Fix any errors, then STOP and report.
```

### Step 3 — Launch Wave 2 (After Wave 1 passes `cargo check`)
```text
Wave 1 verified. Execute WAVE 2 in Swarm parallel mode:
- `Realtime-Engines-Agent` (`antigravity-spec-architect`, `root-cause-debugger`): build `src/audio_relay.rs` (WASAPI Loopback + 1% Auto-Dim), `src/files.rs` (streaming bi-directional + path jail + 5 GB HDD guard), and `src/net_bridge.rs` (pure-Rust HTTP CONNECT/SOCKS5 proxy + anti-SSRF).
- `Security-Hardening-Agent` (`owasp-code-auditor`, `incident-response-and-hardening`): build `src/ai_brain.rs` (Zero-Knowledge PII scrubber, process aliasing, 30s `confirm_nonce`) and audit `files.rs` & `net_bridge.rs`.
- `Core-Architect-Agent` builds `src/mcp.rs` + `mcp_config.example.json` while `Design-PWA-Agent` wires Dual-Engine `JisrAudioPlayer` (`AudioWorklet` + Fallback), File Drop/Send UI, Net-Bridge Android guide, `Ctrl+K` Command Palette, Slash Commands, Voice (`ar-EG`), and Confirmation Modal.
At the end of Wave 2, ONLY `Core-Architect-Agent` runs a single `cargo check`. Fix any errors, then STOP and report.
```

### Step 4 — Launch Wave 3 (Security Audit, Red-Team QA & Release)
```text
Wave 2 verified. Execute WAVE 3:
- `Security-Hardening-Agent` (`owasp-code-auditor`, `incident-response-and-hardening`): run full OWASP & Zero-Trust audit across backend and frontend against `docs/security-spec.md`, fixing every finding.
- `RedTeam-Release-Agent` (`chaos-monkey-edge-breaker`, `github-actions-ci-builder`): write and execute adversarial security & resilience integration tests (`tests/`), create `.github/workflows/ci.yml`, and write a clean `README.md` with USB `adb reverse` instructions.
- `Core-Architect-Agent` runs final `cargo build --release`, eliminates every compiler warning, and prints the release binary size + verification summary.
```
