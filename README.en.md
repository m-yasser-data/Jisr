<p align="center" dir="ltr"><a href="README.md">العربية</a> · <strong>English</strong></p>
<p align="center"><img src="web/icon.svg" width="88" alt="Jisr logo"></p>

# Jisr | جِسر v1.2.0

**Local-First Zero-Trust PC Command Center & Tablet Stream Deck**

Turn a phone or tablet into a second control surface for Windows. Switch windows, listen to PC audio and dictate into the focused text field from your browser. A local Rust server serves the Arabic interface built with plain HTML, CSS and JavaScript.

Connect directly over USB or a private network. PC controls work without a cloud account. External AI providers are optional.

**Jisr is an open-source project released under the MIT License.** You can [browse the source code](https://github.com/m-yasser-data/Jisr), use it, modify it and redistribute it under the terms of the [license](LICENSE).

## Get started in three steps

### 1. Start Jisr on Windows

If the package is unavailable, [build from source](#development-and-releases). Otherwise download `jisr-v1.2.0-windows-x86_64.zip` and `SHA256SUMS.txt` from [Releases](https://github.com/m-yasser-data/jisr/releases). Check the archive in PowerShell before extracting it.

```powershell
Get-FileHash -Algorithm SHA256 .\jisr-v1.2.0-windows-x86_64.zip
```

Compare the result with the ZIP entry in the checksum file. Extract the package to a private, writable folder, run `jisr.exe` and select **ربط الهاتف** (Pair phone) in the PC sidebar.

### 2. Connect and pair

**Android USB (recommended).** Install Android SDK Platform-Tools on the PC. Enable USB debugging on the phone, connect the cable and approve the fingerprint of your trusted PC. Run these commands in PowerShell.

```powershell
adb devices
adb reverse tcp:8765 tcp:8765
```

Check that your phone appears as `device`. Open `http://127.0.0.1:8765` in its browser. USB requires no inbound firewall rule. Repeat the reverse command if the tunnel drops after reconnecting. Port `8766` is only for the optional internet proxy.

**Private LAN.** Connect both devices to the same trusted network, enable LAN on the PC and open the displayed network URL. Use HTTPS and verify the PC certificate before trusting it. If Windows blocks the connection, allow the control port only on the private network profile.

Scan the QR code or enter the single-use pairing code within **60 seconds**. Choose **remember for 30 days** only on your own devices.

### 3. Set up optional audio and AI features

- **Tablet microphone.** Install VB-CABLE on Windows and check the system readiness card. Enable mic streaming and select CABLE Output as the input in your calling app. PC audio playback works without the virtual cable.
- **AI assistant.** Open provider settings on the local PC console. Select a primary provider and supply your key if required. Choose a different fallback provider or run Ollama locally.

## Features in v1.2.0

### Shortcuts and PC controls

- Filter the touch-friendly Stream Deck by system, study or media. Customize the [deck configuration](config/deck_config.json).
- Control volume, playback and power. Schedule shutdown with optional idle or CPU activity conditions.
- Check connection and virtual cable readiness, and copy ADB or firewall commands with one tap.

### Audio, dictation and continuity

- Stream PC audio using PCM or IMA-ADPCM. Background playback controls use the Media Session API where browser and battery policies permit.
- **Voice-to-Cursor** sends Egyptian Arabic or US English dictation to the focused field. Direct microphone capture requires a secure context such as USB loopback or HTTPS. You can also dictate through the tablet keyboard.
- Transfer files through designated folders, share links, use the Markdown scratchpad and pause clipboard synchronization when handling private data.

### Bring your own AI key

Choose NVIDIA NIM, OpenRouter, Groq, Cerebras, Ollama or a custom provider. Jisr can switch to a configured fallback if the primary request fails.

The assistant can use live performance metrics to suggest actions. Plans contain **one to five steps**. Jisr checks actions against an allowlist and requests confirmation for sensitive operations.

### Performance history

The in-memory ring buffer holds the latest **3,600 samples**. Export JSON for analysis or CSV for spreadsheets. The CSV exporter handles formula-like values to reduce the risk of formula injection.

## Security and privacy

- Jisr binds to loopback by default and checks request origins and CSRF headers. Use **Panic Lock** on the PC console to cut off access if you suspect a paired device is compromised.
- A closed Rust enum, `SafeCommand`, restricts assistant actions and prevents arbitrary shell commands. The proxy blocks sensitive internal destinations by default to mitigate SSRF. Review the [security policy](config/security.toml) before changing defaults.
- External providers, including fallback providers, may receive scrubbed prompts and performance context. Browser or keyboard speech recognition may also use third-party services.
- Provider keys are stored locally in JSON without application-level encryption. Protect `.env`, `ai_providers.json`, `console.cap` and TLS keys. Share only clean release archives.

## Development and releases

Use Windows x64, stable Rust with the MSVC target, Visual Studio Build Tools and Node.js 22. Run the following from the repository root.

```powershell
node --check web/app.js
node --check web/audio-worklet.js
node tests/ui_ux_contract.mjs
cargo test --target x86_64-pc-windows-msvc --locked
cargo build --release --target x86_64-pc-windows-msvc --locked
.\target\x86_64-pc-windows-msvc\release\jisr.exe
```

Run from the project root to use the supplied `config` directory. Manual runs of [Windows release](https://github.com/m-yasser-data/jisr/actions/workflows/release.yml) upload test artifacts only. Pushing a tag such as `v1.2.0` publishes the executable, ZIP and SHA-256 checksums after the checks pass.

[MIT license](LICENSE)
