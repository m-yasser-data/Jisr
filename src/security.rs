//! Jisr (جِسر) Zero-Trust Security Foundation:
//! - JISR_CONFIG_DIR / config/security.toml policy + JISR_* env overrides
//! - Ephemeral per-launch 256-bit local_console_token (USB adb reverse privilege separation)
//! - 60s single-use 256-bit QR pairing code in RAM + salted SHA-256 device store (config/devices.json)
//! - 15s single-use IP+device-bound WebSocket tickets + subtle::ConstantTimeEq
//! - In-memory 5-fail/15-min IP ban rate limiter (429)
//! - Strict Host/Origin/X-Jisr-Client: 1/CSP headers + RFC1918 LAN subnet guard
//! - Pure-Rust TLS (rcgen + tokio-rustls with ring)
//! - Buffered rotating audit log (logs/security_audit.jsonl, max 5 MB)
//! - Panic Lock + Win32 HKCU autostart

use axum::http::{header, HeaderMap};
use chrono::{DateTime, Duration as ChronoDuration, SecondsFormat, Utc};
use qrcode::{Color, EcLevel, QrCode};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::fs;
use std::io::{BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::{broadcast, watch};
use tokio_rustls::TlsAcceptor;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};

pub const HEADER_NOSNIFF: &str = "nosniff";
pub const HEADER_FRAME_DENY: &str = "DENY";
pub const HEADER_REFERRER_NO: &str = "no-referrer";
pub const HEADER_CACHE_NO_STORE: &str = "no-store";
pub const HEADER_CSP_POLICY: &str = "default-src 'self'; connect-src 'self' ws: wss:; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; worker-src 'self' blob:";

const AUTOSTART_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const AUTOSTART_VALUE_NAME: &str = "JisrContinuityHub";
const MAX_TRUSTED_DEVICES: usize = 24;
const MAX_WS_TICKETS: usize = 256;
const MAX_IP_TRACKER_ENTRIES: usize = 512;
const MAX_AUDIT_RING_LINES: usize = 512;

#[derive(Debug, Clone)]
pub enum AuthError {
    Unauthorized,
    Forbidden(String),
    RateLimited { retry_after_secs: u64 },
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuthError::Unauthorized => write!(f, "Unauthorized"),
            AuthError::Forbidden(reason) => write!(f, "Forbidden: {reason}"),
            AuthError::RateLimited { retry_after_secs } => {
                write!(f, "Rate limited; retry after {retry_after_secs}s")
            }
        }
    }
}

fn is_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() && fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".jisr_probe_{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
    {
        Ok(mut file) => {
            let ok = file.write_all(b"1").is_ok();
            drop(file);
            let _ = fs::remove_file(&probe);
            ok
        }
        Err(_) => false,
    }
}

/// Resolves the configuration directory:
/// 1. `JISR_CONFIG_DIR` env var if non-empty
/// 2. `./config` if present or writable in CWD
/// 3. `%LOCALAPPDATA%\Jisr\config` fallback
pub fn resolve_config_dir() -> PathBuf {
    if let Some(val) = std::env::var_os("JISR_CONFIG_DIR") {
        if !val.is_empty() {
            let dir = PathBuf::from(val);
            let _ = fs::create_dir_all(&dir);
            return dir;
        }
    }

    let local_cfg = PathBuf::from("config");
    if is_dir_writable(&local_cfg) {
        return local_cfg;
    }

    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let dir = PathBuf::from(local_app_data).join("Jisr").join("config");
        let _ = fs::create_dir_all(&dir);
        return dir;
    }

    local_cfg
}

/// Resolves the runtime data directory (devices.json, state.json, pomodoro.json, deck_config.json, scratchpad.md, console.cap, tls/).
pub fn resolve_data_dir() -> PathBuf {
    resolve_config_dir()
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Atomic file write: writes to a unique sibling `<filename>.<pid>.<seq>.tmp`, flushes to OS, and renames over `path`.
pub fn atomic_write_file(path: &Path, contents: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create parent dir for {}: {e}", path.display()))?;
        }
    }

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_name = match path.file_name() {
        Some(name) => format!("{}.{pid}.{seq}.tmp", name.to_string_lossy()),
        None => format!("jisr.{pid}.{seq}.tmp"),
    };
    let tmp_path = path.with_file_name(tmp_name);

    {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)
            .map_err(|e| format!("Failed to open temp file {}: {e}", tmp_path.display()))?;
        if let Err(e) = file.write_all(contents) {
            drop(file);
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Failed to write temp file {}: {e}", tmp_path.display()));
        }
        if let Err(e) = file.sync_all() {
            drop(file);
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Failed to flush temp file {}: {e}", tmp_path.display()));
        }
    }

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        if let Err(retry_err) = fs::rename(&tmp_path, path) {
            let fallback_res = fs::write(path, contents);
            let _ = fs::remove_file(&tmp_path);
            return fallback_res.map_err(|e| {
                format!(
                    "Atomic rename failed ({rename_err} / {retry_err}) and fallback write failed for {}: {e}",
                    path.display()
                )
            });
        }
    }

    Ok(())
}

/// Lightweight zero-dep `.env` reader that populates missing `JISR_*` vars without overwriting real OS env vars.
pub fn load_dotenv_if_present(path: &Path) {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => return,
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cleaned = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
        let Some((raw_key, raw_val)) = cleaned.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if !key.starts_with("JISR_") {
            continue;
        }
        if std::env::var_os(key).is_some() {
            continue;
        }
        let mut val = raw_val.trim();
        if ((val.starts_with('"') && val.ends_with('"'))
            || (val.starts_with('\'') && val.ends_with('\'')))
            && val.len() >= 2
        {
            val = &val[1..val.len() - 1];
        }
        if !val.is_empty() {
            std::env::set_var(key, val);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkPolicy {
    pub bind_mode: String,
    pub http_port: u16,
    pub enforce_rfc1918_only: bool,
    pub tls_enabled: bool,
}

impl Default for NetworkPolicy {
    fn default() -> Self {
        Self {
            bind_mode: "loopback".to_string(),
            http_port: 8765,
            enforce_rfc1918_only: true,
            tls_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthPolicy {
    pub pairing_code_ttl_secs: u64,
    pub ws_ticket_ttl_secs: u64,
    pub max_failed_attempts: u32,
    pub ip_ban_minutes: u64,
    pub require_csrf_header: bool,
}

impl Default for AuthPolicy {
    fn default() -> Self {
        Self {
            pairing_code_ttl_secs: 60,
            ws_ticket_ttl_secs: 15,
            max_failed_attempts: 5,
            ip_ban_minutes: 15,
            require_csrf_header: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesPolicy {
    pub max_upload_mb: u64,
    pub min_free_disk_gb: u64,
    pub allow_symlinks: bool,
}

impl Default for FilesPolicy {
    fn default() -> Self {
        Self {
            max_upload_mb: 2048,
            min_free_disk_gb: 5,
            allow_symlinks: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NetBridgePolicy {
    pub enabled_on_startup: bool,
    pub bind_mode: String,
    pub proxy_port: u16,
    pub max_concurrent_tunnels: usize,
    pub idle_timeout_secs: u64,
    pub block_private_lan_targets: bool,
}

impl Default for NetBridgePolicy {
    fn default() -> Self {
        Self {
            enabled_on_startup: false,
            bind_mode: "loopback".to_string(),
            proxy_port: 8766,
            max_concurrent_tunnels: 64,
            idle_timeout_secs: 60,
            block_private_lan_targets: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiBrainPolicy {
    pub enabled: bool,
    pub confirm_nonce_ttl_secs: u64,
    pub scrub_pii_and_secrets: bool,
    pub enable_process_aliasing: bool,
}

impl Default for AiBrainPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            confirm_nonce_ttl_secs: 30,
            scrub_pii_and_secrets: true,
            enable_process_aliasing: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct McpPolicy {
    pub allow_telemetry: bool,
    pub allow_volume: bool,
    pub allow_night_mode: bool,
    pub allow_pomodoro: bool,
    pub allow_pdf_report: bool,
    pub allow_list_shared_files: bool,
    pub allow_clipboard_read: bool,
    pub allow_clipboard_write: bool,
    pub allow_deck_macros: bool,
}

impl Default for McpPolicy {
    fn default() -> Self {
        Self {
            allow_telemetry: true,
            allow_volume: true,
            allow_night_mode: true,
            allow_pomodoro: true,
            allow_pdf_report: true,
            allow_list_shared_files: true,
            allow_clipboard_read: false,
            allow_clipboard_write: false,
            allow_deck_macros: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditPolicy {
    pub log_path: String,
    pub max_log_mb: u64,
    pub flush_interval_secs: u64,
}

impl Default for AuditPolicy {
    fn default() -> Self {
        Self {
            log_path: "logs/security_audit.jsonl".to_string(),
            max_log_mb: 5,
            flush_interval_secs: 10,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityPolicy {
    pub network: NetworkPolicy,
    pub auth: AuthPolicy,
    pub files: FilesPolicy,
    pub net_bridge: NetBridgePolicy,
    pub ai_brain: AiBrainPolicy,
    pub mcp: McpPolicy,
    pub audit: AuditPolicy,
}

impl SecurityPolicy {
    pub fn load(config_dir: &Path) -> Self {
        let toml_path = config_dir.join("security.toml");
        let mut policy = match fs::read_to_string(&toml_path) {
            Ok(raw) => toml::from_str::<SecurityPolicy>(&raw).unwrap_or_default(),
            Err(_) => SecurityPolicy::default(),
        };

        if let Ok(bind) = std::env::var("JISR_BIND_MODE") {
            let b = bind.trim().to_ascii_lowercase();
            if b == "loopback" || b == "lan" {
                policy.network.bind_mode = b;
            }
        }
        if let Ok(port_str) = std::env::var("JISR_PORT") {
            if let Ok(port) = port_str.trim().parse::<u16>() {
                if port > 0 {
                    policy.network.http_port = port;
                }
            }
        }
        if let Ok(proxy_port_str) = std::env::var("JISR_PROXY_PORT") {
            if let Ok(port) = proxy_port_str.trim().parse::<u16>() {
                if port > 0 {
                    policy.net_bridge.proxy_port = port;
                }
            }
        }
        if let Ok(tls_str) = std::env::var("JISR_TLS_ENABLED") {
            match tls_str.trim().to_ascii_lowercase().as_str() {
                "true" | "1" | "yes" => policy.network.tls_enabled = true,
                "false" | "0" | "no" => policy.network.tls_enabled = false,
                _ => {}
            }
        }

        policy.auth.pairing_code_ttl_secs = policy.auth.pairing_code_ttl_secs.clamp(10, 300);
        policy.auth.ws_ticket_ttl_secs = policy.auth.ws_ticket_ttl_secs.clamp(5, 120);
        policy.auth.max_failed_attempts = policy.auth.max_failed_attempts.max(1);
        policy.auth.ip_ban_minutes = policy.auth.ip_ban_minutes.max(1);
        policy.audit.max_log_mb = policy.audit.max_log_mb.max(1);
        policy.audit.flush_interval_secs = policy.audit.flush_interval_secs.max(1);
        policy
    }
}

/// Constant-time byte slice comparison using `subtle::ConstantTimeEq`.
pub fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    bool::from(a.ct_eq(b))
}

/// Constant-time string comparison using `subtle::ConstantTimeEq`.
pub fn ct_eq_str(a: &str, b: &str) -> bool {
    ct_eq_bytes(a.as_bytes(), b.as_bytes())
}

/// Cryptographically secure 256-bit (64 hex chars) token generator using `OsRng`.
pub fn random_hex_256() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// Cryptographically secure 128-bit (32 hex chars) salt/nonce generator using `OsRng`.
pub fn random_hex_128() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// Salted SHA-256 hash (`SHA256("{salt_hex}:{token}")` -> 64 hex chars).
pub fn hash_token_salted(salt_hex: &str, token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt_hex.as_bytes());
    hasher.update(b":");
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

/// Validates RFC1918 private IPv4 ranges ONLY (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`).
pub fn validate_rfc1918_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168)
}

#[allow(deprecated)]
pub fn ring_crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

#[allow(deprecated)]
pub fn install_ring_default_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredDevice {
    pub id: String,
    pub label: String,
    pub salt_hex: String,
    pub token_hash_hex: String,
    pub created_at: String,
    pub expires_at: String,
    pub last_seen_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrustedDeviceView {
    pub id: String,
    pub label: String,
    pub created_at: String,
    pub expires_at: String,
    pub last_seen_at: String,
}

impl From<&StoredDevice> for TrustedDeviceView {
    fn from(d: &StoredDevice) -> Self {
        Self {
            id: d.id.clone(),
            label: d.label.clone(),
            created_at: d.created_at.clone(),
            expires_at: d.expires_at.clone(),
            last_seen_at: d.last_seen_at.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct DeviceStoreFile {
    devices: Vec<StoredDevice>,
}

struct ActivePairingCode {
    raw_code_ram_only: String,
    code_hash_hex: String,
    salt_hex: String,
    expires_at: Instant,
    used: bool,
}

struct WsTicket {
    ticket_hash_hex: String,
    salt_hex: String,
    bound_ip: IpAddr,
    device_id: String,
    expires_at: Instant,
    used: bool,
}

struct IpAttemptState {
    failures: u32,
    banned_until: Option<Instant>,
    last_seen: Instant,
}

#[derive(Clone, Serialize)]
pub struct AuditEvent {
    pub ts: String,
    pub event: String,
    pub ip: Option<String>,
    pub device_id: Option<String>,
    pub detail: String,
}

pub struct TlsMaterial {
    pub acceptor: TlsAcceptor,
    pub fingerprint_sha256: String,
    pub cert_path: PathBuf,
}

pub struct SecurityManager {
    policy: SecurityPolicy,
    config_dir: PathBuf,
    data_dir: PathBuf,
    devices_path: PathBuf,
    audit_log_path: PathBuf,
    local_console_token: String,
    devices: Mutex<Vec<StoredDevice>>,
    pairing_code: Mutex<Option<ActivePairingCode>>,
    ws_tickets: Mutex<Vec<WsTicket>>,
    rate_limits: Mutex<HashMap<IpAddr, IpAttemptState>>,
    audit_ring: Mutex<VecDeque<String>>,
    folder_launch_gate: Mutex<()>,
    panic_locked: AtomicBool,
    panic_tx: broadcast::Sender<()>,
    revoke_tx: broadcast::Sender<Option<String>>,
    lan_active: AtomicBool,
    lan_control_tx: watch::Sender<bool>,
    active_lan_ip: RwLock<Option<Ipv4Addr>>,
}

impl SecurityManager {
    pub fn new(config_dir: PathBuf, data_dir: PathBuf) -> Arc<Self> {
        let policy = SecurityPolicy::load(&config_dir);
        let devices_path = data_dir.join("devices.json");
        let audit_log_path = resolve_audit_log_path(&policy.audit.log_path, &data_dir);

        let mut loaded_devices = Self::read_devices_from_disk(&devices_path);
        let pruned = Self::prune_expired_devices(&mut loaded_devices);
        if pruned {
            Self::persist_devices(&devices_path, &loaded_devices);
        }

        let (panic_tx, _) = broadcast::channel(16);
        let (revoke_tx, _) = broadcast::channel(16);
        let mut initial_lan_active = false;
        let mut initial_lan_ip = None;
        let want_lan = policy.network.bind_mode.eq_ignore_ascii_case("lan");

        if want_lan {
            if let Ok(ip) = select_lan_ipv4_with_policy(policy.network.enforce_rfc1918_only) {
                initial_lan_active = true;
                initial_lan_ip = Some(ip);
            }
        }

        let (lan_control_tx, _) = watch::channel(initial_lan_active);

        let mgr = Arc::new(Self {
            policy,
            config_dir,
            data_dir,
            devices_path,
            audit_log_path,
            local_console_token: random_hex_256(),
            devices: Mutex::new(loaded_devices),
            pairing_code: Mutex::new(None),
            ws_tickets: Mutex::new(Vec::new()),
            rate_limits: Mutex::new(HashMap::new()),
            audit_ring: Mutex::new(VecDeque::with_capacity(MAX_AUDIT_RING_LINES)),
            folder_launch_gate: Mutex::new(()),
            panic_locked: AtomicBool::new(false),
            panic_tx,
            revoke_tx,
            lan_active: AtomicBool::new(initial_lan_active),
            lan_control_tx,
            active_lan_ip: RwLock::new(initial_lan_ip),
        });

        if want_lan && !initial_lan_active {
            mgr.audit(
                "LAN_INIT_BLOCKED",
                None,
                None,
                "Requested bind_mode=lan blocked by RFC1918 guard; falling back to loopback",
            );
        }

        mgr
    }

    pub fn policy(&self) -> &SecurityPolicy {
        &self.policy
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    // -------------------------------------------------------------------------
    // Local Console Capability (USB adb reverse privilege separation)
    // -------------------------------------------------------------------------

    pub fn local_console_token(&self) -> &str {
        &self.local_console_token
    }

    pub fn write_console_capability(&self) {
        let cap_path = self.data_dir.join("console.cap");
        if let Err(err) = atomic_write_file(&cap_path, self.local_console_token.as_bytes()) {
            self.audit(
                "CONSOLE_CAP_WRITE_ERR",
                None,
                None,
                &format!("path={} err={err}", cap_path.display()),
            );
        }
    }

    pub fn remove_console_capability(&self) {
        let cap_path = self.data_dir.join("console.cap");
        let _ = fs::remove_file(cap_path);
    }

    pub fn verify_console_capability(
        &self,
        client_ip: IpAddr,
        candidate: &str,
    ) -> Result<(), AuthError> {
        if let Err(retry_after_secs) = self.check_rate_limit(client_ip) {
            return Err(AuthError::RateLimited { retry_after_secs });
        }

        if !client_ip.is_loopback() {
            self.audit(
                "CONSOLE_AUTH_NON_LOOPBACK",
                Some(client_ip),
                None,
                "Rejected console capability exchange from non-loopback peer",
            );
            if let Some(retry_after_secs) = self.record_auth_failure(client_ip, "console_non_loopback")
            {
                return Err(AuthError::RateLimited { retry_after_secs });
            }
            return Err(AuthError::Forbidden(
                "Console authentication requires loopback peer".to_string(),
            ));
        }

        if ct_eq_str(candidate.trim(), &self.local_console_token) {
            self.clear_rate_limit(client_ip);
            self.audit(
                "CONSOLE_AUTH_OK",
                Some(client_ip),
                None,
                "Local console capability verified",
            );
            Ok(())
        } else {
            self.audit(
                "CONSOLE_AUTH_FAILED",
                Some(client_ip),
                None,
                "Invalid local console capability token",
            );
            if let Some(retry_after_secs) = self.record_auth_failure(client_ip, "console_token") {
                return Err(AuthError::RateLimited { retry_after_secs });
            }
            Err(AuthError::Unauthorized)
        }
    }

    pub fn is_local_console_request(&self, peer_ip: IpAddr, headers: &HeaderMap) -> bool {
        if !peer_ip.is_loopback() {
            return false;
        }

        if let Some(hdr) = headers
            .get("x-jisr-console")
            .and_then(|v| v.to_str().ok())
        {
            if ct_eq_str(hdr.trim(), &self.local_console_token) {
                return true;
            }
        }

        if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
            if let Some(val) = extract_cookie_value(cookie_hdr, "jisr_console") {
                if ct_eq_str(val, &self.local_console_token) {
                    return true;
                }
            }
        }

        false
    }

    pub fn build_console_cookie_header(&self) -> String {
        let secure = if self.policy.network.tls_enabled {
            "; Secure"
        } else {
            ""
        };
        format!(
            "jisr_console={}; Path=/; HttpOnly; SameSite=Strict{}",
            self.local_console_token, secure
        )
    }

    pub fn build_session_cookie_header(&self, raw_token: &str, max_age_secs: u64) -> String {
        let max_age = if max_age_secs > 0 {
            format!("; Max-Age={max_age_secs}")
        } else {
            String::new()
        };
        let secure = if self.policy.network.tls_enabled {
            "; Secure"
        } else {
            ""
        };
        format!(
            "jisr_session={raw_token}; Path=/{max_age}; HttpOnly; SameSite=Strict{secure}"
        )
    }

    // -------------------------------------------------------------------------
    // Device Store (Salted SHA-256 only, config/devices.json)
    // -------------------------------------------------------------------------

    fn read_devices_from_disk(path: &Path) -> Vec<StoredDevice> {
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        serde_json::from_str::<DeviceStoreFile>(&raw)
            .map(|f| f.devices)
            .unwrap_or_default()
    }

    fn persist_devices(path: &Path, devices: &[StoredDevice]) {
        let payload = DeviceStoreFile {
            devices: devices.to_vec(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&payload) {
            let _ = atomic_write_file(path, json.as_bytes());
        }
    }

    fn prune_expired_devices(devices: &mut Vec<StoredDevice>) -> bool {
        let now = Utc::now();
        let before = devices.len();
        devices.retain(|d| {
            DateTime::parse_from_rfc3339(&d.expires_at)
                .map(|dt| dt.with_timezone(&Utc) > now)
                .unwrap_or(false)
        });
        devices.len() != before
    }

    pub fn list_devices(&self) -> Vec<TrustedDeviceView> {
        if let Ok(mut guard) = self.devices.lock() {
            if Self::prune_expired_devices(&mut guard) {
                Self::persist_devices(&self.devices_path, &guard);
            }
            return guard.iter().map(TrustedDeviceView::from).collect();
        }
        Vec::new()
    }

    pub fn revoke_device(&self, id: &str) -> bool {
        let removed = if let Ok(mut guard) = self.devices.lock() {
            let before = guard.len();
            guard.retain(|d| d.id != id);
            let changed = guard.len() != before;
            if changed {
                Self::persist_devices(&self.devices_path, &guard);
            }
            changed
        } else {
            false
        };

        if removed {
            let _ = self.revoke_tx.send(Some(id.to_string()));
            self.audit("DEVICE_REVOKED", None, Some(id), "Single device revoked");
        }
        removed
    }

    pub fn revoke_all_devices(&self) -> usize {
        let count = if let Ok(mut guard) = self.devices.lock() {
            let n = guard.len();
            if n > 0 {
                guard.clear();
                Self::persist_devices(&self.devices_path, &guard);
            }
            n
        } else {
            0
        };

        let _ = self.revoke_tx.send(None);
        if count > 0 {
            self.audit(
                "DEVICES_REVOKED_ALL",
                None,
                None,
                &format!("Revoked {count} trusted device(s)"),
            );
        }
        count
    }

    pub fn authenticate_cookie(&self, cookie_header: Option<&str>) -> Option<TrustedDeviceView> {
        let raw_cookie = cookie_header?;
        let token = extract_cookie_value(raw_cookie, "jisr_session")?;
        if token.is_empty() {
            return None;
        }

        let mut guard = self.devices.lock().ok()?;
        if Self::prune_expired_devices(&mut guard) {
            Self::persist_devices(&self.devices_path, &guard);
        }

        let now_iso = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        for dev in guard.iter_mut() {
            let computed = hash_token_salted(&dev.salt_hex, token);
            if ct_eq_str(&computed, &dev.token_hash_hex) {
                dev.last_seen_at = now_iso;
                return Some(TrustedDeviceView::from(&*dev));
            }
        }
        None
    }

    pub fn authenticate_bearer_token(
        &self,
        peer_ip: IpAddr,
        raw_token: &str,
    ) -> Result<String, AuthError> {
        if let Err(retry_after_secs) = self.check_rate_limit(peer_ip) {
            return Err(AuthError::RateLimited { retry_after_secs });
        }

        let token = raw_token.trim();
        if !token.is_empty() {
            if peer_ip.is_loopback() && ct_eq_str(token, &self.local_console_token) {
                self.clear_rate_limit(peer_ip);
                return Ok("local_console".to_string());
            }

            let matched_id = if let Ok(mut guard) = self.devices.lock() {
                if Self::prune_expired_devices(&mut guard) {
                    Self::persist_devices(&self.devices_path, &guard);
                }
                let now_iso = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
                let mut found = None;
                for dev in guard.iter_mut() {
                    let computed = hash_token_salted(&dev.salt_hex, token);
                    if ct_eq_str(&computed, &dev.token_hash_hex) {
                        dev.last_seen_at = now_iso;
                        found = Some(dev.id.clone());
                        break;
                    }
                }
                found
            } else {
                None
            };

            if let Some(device_id) = matched_id {
                self.clear_rate_limit(peer_ip);
                return Ok(device_id);
            }
        }

        self.audit(
            "AUTH_BEARER_FAILED",
            Some(peer_ip),
            None,
            "Invalid or expired bearer/device token",
        );
        if let Some(retry_after_secs) = self.record_auth_failure(peer_ip, "bearer_auth") {
            return Err(AuthError::RateLimited { retry_after_secs });
        }
        Err(AuthError::Unauthorized)
    }

    // -------------------------------------------------------------------------
    // 60s Single-Use 256-Bit Pairing Code & QR
    // -------------------------------------------------------------------------

    pub fn get_or_issue_pairing_code(&self, force_rotate: bool) -> (String, u64) {
        let now = Instant::now();
        let ttl = self.policy.auth.pairing_code_ttl_secs;

        let issued_code = {
            let mut guard = match self.pairing_code.lock() {
                Ok(g) => g,
                Err(_) => return (String::new(), 0),
            };

            if !force_rotate {
                if let Some(active) = guard.as_ref() {
                    if !active.used && now < active.expires_at && !active.raw_code_ram_only.is_empty()
                    {
                        let rem = active
                            .expires_at
                            .saturating_duration_since(now)
                            .as_secs()
                            .max(1);
                        return (active.raw_code_ram_only.clone(), rem);
                    }
                }
            }

            if let Some(old) = guard.as_mut() {
                old.raw_code_ram_only.clear();
            }

            let raw_code = random_hex_256();
            let salt_hex = random_hex_128();
            let code_hash_hex = hash_token_salted(&salt_hex, &raw_code);
            *guard = Some(ActivePairingCode {
                raw_code_ram_only: raw_code.clone(),
                code_hash_hex,
                salt_hex,
                expires_at: now + Duration::from_secs(ttl),
                used: false,
            });
            raw_code
        };

        self.audit(
            "PAIRING_CODE_ISSUED",
            None,
            None,
            &format!("ttl={}s rotated={}", ttl, force_rotate),
        );
        (issued_code, ttl)
    }

    #[doc(hidden)]
    pub fn force_expire_pairing_code_for_test(&self) {
        if let Ok(mut guard) = self.pairing_code.lock() {
            if let Some(active) = guard.as_mut() {
                if let Some(past) = Instant::now().checked_sub(Duration::from_secs(1)) {
                    active.expires_at = past;
                } else {
                    active.expires_at = Instant::now();
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }
    }

    pub fn pairing_qr_svg(&self, base_url: &str) -> Result<(String, String, u64), String> {
        let (code, remaining_secs) = self.get_or_issue_pairing_code(false);
        if code.is_empty() {
            return Err("Failed to allocate pairing code".to_string());
        }
        let trimmed_base = base_url.trim_end_matches('/');
        let pair_url = format!("{trimmed_base}/#pair={code}");
        let qr = QrCode::with_error_correction_level(pair_url.as_bytes(), EcLevel::L)
            .map_err(|e| format!("QR encoding failed: {e}"))?;

        let width = qr.width();
        let quiet = 3usize;
        let view = width + quiet * 2;
        let mut svg = String::with_capacity(width * width * 28);
        svg.push_str(&format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {view} {view}" shape-rendering="crispEdges" role="img" aria-label="Jisr Pairing QR Code"><rect width="{view}" height="{view}" rx="1.2" fill="#F4F8F9"/><g fill="#071216">"##
        ));

        for y in 0..width {
            for x in 0..width {
                if qr[(x, y)] == Color::Dark {
                    svg.push_str(&format!(
                        r#"<rect x="{}" y="{}" width="1" height="1"/>"#,
                        x + quiet,
                        y + quiet
                    ));
                }
            }
        }
        svg.push_str("</g></svg>");
        Ok((svg, pair_url, remaining_secs))
    }

    pub fn verify_and_consume_pairing_code(
        &self,
        client_ip: IpAddr,
        code: &str,
        user_agent: &str,
        remember: bool,
    ) -> Result<(String, TrustedDeviceView, u64), AuthError> {
        if self.is_panic_locked() {
            return Err(AuthError::Forbidden("PANIC_LOCKED".to_string()));
        }

        if let Err(retry_after_secs) = self.check_rate_limit(client_ip) {
            return Err(AuthError::RateLimited { retry_after_secs });
        }

        let trimmed_code = code.trim();
        let valid = if let Ok(mut guard) = self.pairing_code.lock() {
            let now = Instant::now();
            if let Some(active) = guard.as_mut() {
                if !active.used && now <= active.expires_at && !trimmed_code.is_empty() {
                    let candidate_hash = hash_token_salted(&active.salt_hex, trimmed_code);
                    if ct_eq_str(&candidate_hash, &active.code_hash_hex) {
                        active.used = true;
                        active.raw_code_ram_only.clear();
                        true
                    } else {
                        false
                    }
                } else {
                    if now > active.expires_at {
                        active.raw_code_ram_only.clear();
                    }
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        if !valid {
            self.audit(
                "AUTH_PAIR_FAILED",
                Some(client_ip),
                None,
                "Invalid, expired, or already-used pairing code",
            );
            if let Some(retry_after_secs) = self.record_auth_failure(client_ip, "pairing_code") {
                return Err(AuthError::RateLimited { retry_after_secs });
            }
            return Err(AuthError::Unauthorized);
        }

        self.clear_rate_limit(client_ip);

        let raw_device_token = random_hex_256();
        let salt_hex = random_hex_128();
        let token_hash_hex = hash_token_salted(&salt_hex, &raw_device_token);

        let now = Utc::now();
        let ttl_days = if remember { 30 } else { 1 };
        let expires = now + ChronoDuration::days(ttl_days);
        let now_iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);
        let expires_iso = expires.to_rfc3339_opts(SecondsFormat::Secs, true);
        let device_id = format!("dev_{}", &random_hex_128()[..12]);
        let label = sanitize_device_label(user_agent);

        let stored = StoredDevice {
            id: device_id.clone(),
            label: label.clone(),
            salt_hex,
            token_hash_hex,
            created_at: now_iso.clone(),
            expires_at: expires_iso,
            last_seen_at: now_iso,
        };
        let view = TrustedDeviceView::from(&stored);

        if let Ok(mut guard) = self.devices.lock() {
            Self::prune_expired_devices(&mut guard);
            guard.push(stored);
            if guard.len() > MAX_TRUSTED_DEVICES {
                let excess = guard.len() - MAX_TRUSTED_DEVICES;
                guard.drain(0..excess);
            }
            Self::persist_devices(&self.devices_path, &guard);
        }

        self.audit(
            "DEVICE_PAIRED",
            Some(client_ip),
            Some(&device_id),
            &format!("label={label} remember={remember}"),
        );

        let max_age_secs = if remember { 30 * 24 * 3600 } else { 0 };
        Ok((raw_device_token, view, max_age_secs))
    }

    // -------------------------------------------------------------------------
    // 15s Single-Use IP+Device-Bound WebSocket Tickets
    // -------------------------------------------------------------------------

    pub fn issue_ws_ticket(&self, client_ip: IpAddr, device_id: &str) -> (String, u64) {
        let now = Instant::now();
        let ttl = self.policy.auth.ws_ticket_ttl_secs;
        let raw_ticket = random_hex_256();
        let salt_hex = random_hex_128();
        let ticket_hash_hex = hash_token_salted(&salt_hex, &raw_ticket);

        if let Ok(mut guard) = self.ws_tickets.lock() {
            guard.retain(|t| !t.used && now <= t.expires_at);
            if guard.len() >= MAX_WS_TICKETS {
                let excess = (guard.len() + 1) - MAX_WS_TICKETS;
                guard.drain(0..excess);
            }
            guard.push(WsTicket {
                ticket_hash_hex,
                salt_hex,
                bound_ip: client_ip,
                device_id: device_id.to_string(),
                expires_at: now + Duration::from_secs(ttl),
                used: false,
            });
        }

        (raw_ticket, ttl)
    }

    #[doc(hidden)]
    pub fn force_expire_ws_tickets_for_test(&self) {
        if let Ok(mut guard) = self.ws_tickets.lock() {
            if let Some(past) = Instant::now().checked_sub(Duration::from_secs(1)) {
                for ticket in guard.iter_mut() {
                    ticket.expires_at = past;
                }
            } else {
                let now = Instant::now();
                for ticket in guard.iter_mut() {
                    ticket.expires_at = now;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    pub fn consume_ws_ticket(
        &self,
        client_ip: IpAddr,
        raw_ticket: &str,
    ) -> Result<String, AuthError> {
        if self.is_panic_locked() {
            return Err(AuthError::Forbidden("PANIC_LOCKED".to_string()));
        }

        if let Err(retry_after_secs) = self.check_rate_limit(client_ip) {
            return Err(AuthError::RateLimited { retry_after_secs });
        }

        let trimmed = raw_ticket.trim();
        let matched_device = if !trimmed.is_empty() {
            if let Ok(mut guard) = self.ws_tickets.lock() {
                let now = Instant::now();
                guard.retain(|t| !t.used && now <= t.expires_at);
                let mut found: Option<String> = None;
                for ticket in guard.iter_mut() {
                    if !ticket.used && now <= ticket.expires_at && ticket.bound_ip == client_ip {
                        let candidate_hash = hash_token_salted(&ticket.salt_hex, trimmed);
                        if ct_eq_str(&candidate_hash, &ticket.ticket_hash_hex) {
                            ticket.used = true;
                            found = Some(ticket.device_id.clone());
                            break;
                        }
                    }
                }
                found
            } else {
                None
            }
        } else {
            None
        };

        match matched_device {
            Some(device_id) => {
                self.audit(
                    "WS_TICKET_CONSUMED",
                    Some(client_ip),
                    Some(&device_id),
                    "Single-use WS ticket accepted",
                );
                Ok(device_id)
            }
            None => {
                self.audit(
                    "WS_TICKET_REJECTED",
                    Some(client_ip),
                    None,
                    "Invalid, expired, reused, or IP-mismatched WS ticket",
                );
                if let Some(retry_after_secs) = self.record_auth_failure(client_ip, "ws_ticket") {
                    return Err(AuthError::RateLimited { retry_after_secs });
                }
                Err(AuthError::Unauthorized)
            }
        }
    }

    // -------------------------------------------------------------------------
    // Per-IP Rate Limiter (5 Failures -> 15-Min 429 Ban)
    // -------------------------------------------------------------------------

    pub fn check_rate_limit(&self, ip: IpAddr) -> Result<(), u64> {
        let mut guard = match self.rate_limits.lock() {
            Ok(g) => g,
            Err(_) => return Ok(()),
        };
        let now = Instant::now();
        if let Some(state) = guard.get_mut(&ip) {
            state.last_seen = now;
            if let Some(until) = state.banned_until {
                if now < until {
                    return Err(until.saturating_duration_since(now).as_secs().max(1));
                }
                state.banned_until = None;
                state.failures = 0;
            }
        }
        Ok(())
    }

    pub fn record_auth_failure(&self, ip: IpAddr, context: &str) -> Option<u64> {
        let now = Instant::now();
        let max_attempts = self.policy.auth.max_failed_attempts;
        let ban_secs = self.policy.auth.ip_ban_minutes * 60;

        let banned = {
            let mut guard = match self.rate_limits.lock() {
                Ok(g) => g,
                Err(_) => return None,
            };

            if guard.len() >= MAX_IP_TRACKER_ENTRIES && !guard.contains_key(&ip) {
                if let Some(oldest_ip) = guard
                    .iter()
                    .min_by_key(|(_, st)| st.last_seen)
                    .map(|(k, _)| *k)
                {
                    guard.remove(&oldest_ip);
                }
            }

            let entry = guard.entry(ip).or_insert_with(|| IpAttemptState {
                failures: 0,
                banned_until: None,
                last_seen: now,
            });
            entry.last_seen = now;

            if let Some(until) = entry.banned_until {
                if now < until {
                    return Some(until.saturating_duration_since(now).as_secs().max(1));
                }
                entry.banned_until = None;
                entry.failures = 0;
            }

            entry.failures += 1;
            if entry.failures >= max_attempts {
                entry.banned_until = Some(now + Duration::from_secs(ban_secs));
                entry.failures = 0;
                true
            } else {
                false
            }
        };

        if banned {
            self.audit(
                "IP_BANNED_429",
                Some(ip),
                None,
                &format!(
                    "context={context} max_failed_attempts={max_attempts} ban_secs={ban_secs}"
                ),
            );
            Some(ban_secs)
        } else {
            None
        }
    }

    fn clear_rate_limit(&self, ip: IpAddr) {
        if let Ok(mut guard) = self.rate_limits.lock() {
            guard.remove(&ip);
        }
    }

    // -------------------------------------------------------------------------
    // Browser & Network Attack Shield (Host, Origin, RFC1918)
    // -------------------------------------------------------------------------

    pub fn is_allowed_host(
        &self,
        host_header: Option<&str>,
        bound_lan_ip: Option<IpAddr>,
        http_port: u16,
    ) -> bool {
        let Some(raw) = host_header else {
            return false;
        };
        let Some((hostname, port)) = parse_host_and_port(raw) else {
            return false;
        };

        let default_port = if self.policy.network.tls_enabled {
            443
        } else {
            80
        };
        if port.unwrap_or(default_port) != http_port {
            return false;
        }

        if hostname == "127.0.0.1"
            || hostname.eq_ignore_ascii_case("localhost")
            || hostname == "::1"
        {
            return true;
        }

        if let Some(lan_ip) = bound_lan_ip {
            if hostname == lan_ip.to_string() {
                return true;
            }
        }

        false
    }

    pub fn is_allowed_origin(
        &self,
        origin_header: Option<&str>,
        host_header: Option<&str>,
        bound_lan_ip: Option<IpAddr>,
        http_port: u16,
    ) -> bool {
        let Some(raw_origin) = origin_header else {
            return false;
        };
        self.validate_non_empty_origin(raw_origin, host_header, bound_lan_ip, http_port)
    }

    pub fn is_allowed_ws_origin(
        &self,
        origin_header: Option<&str>,
        host_header: Option<&str>,
        bound_lan_ip: Option<IpAddr>,
        http_port: u16,
    ) -> bool {
        let Some(raw_origin) = origin_header else {
            return false;
        };
        self.validate_non_empty_origin(raw_origin, host_header, bound_lan_ip, http_port)
    }

    fn validate_non_empty_origin(
        &self,
        raw_origin: &str,
        host_header: Option<&str>,
        bound_lan_ip: Option<IpAddr>,
        http_port: u16,
    ) -> bool {
        let trimmed = raw_origin.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
            return false;
        }

        let expected_scheme = if self.policy.network.tls_enabled {
            "https://"
        } else {
            "http://"
        };
        if trimmed.len() <= expected_scheme.len() {
            return false;
        }
        let (scheme, rest) = trimmed.split_at(expected_scheme.len());
        if !scheme.eq_ignore_ascii_case(expected_scheme) {
            return false;
        }

        let authority = rest.strip_suffix('/').unwrap_or(rest);
        if authority.contains('/')
            || authority.contains('?')
            || authority.contains('#')
            || authority.contains('@')
        {
            return false;
        }

        if !self.is_allowed_host(Some(authority), bound_lan_ip, http_port) {
            return false;
        }

        let Some((orig_host, orig_port)) = parse_host_and_port(authority) else {
            return false;
        };
        let default_origin_port: u16 = if self.policy.network.tls_enabled {
            443
        } else {
            80
        };
        let orig_effective_port = orig_port.unwrap_or(default_origin_port);
        if orig_effective_port != http_port {
            return false;
        }

        if let Some(req_host_raw) = host_header {
            let Some((req_host, req_port)) = parse_host_and_port(req_host_raw) else {
                return false;
            };
            if !orig_host.eq_ignore_ascii_case(req_host) {
                return false;
            }
            if orig_effective_port != req_port.unwrap_or(default_origin_port) {
                return false;
            }
        }

        true
    }

    pub fn validate_rfc1918_ipv4(ip: Ipv4Addr) -> bool {
        validate_rfc1918_ipv4(ip)
    }

    pub fn select_lan_ipv4(&self) -> Result<Ipv4Addr, String> {
        select_lan_ipv4_with_policy(self.policy.network.enforce_rfc1918_only)
    }

    // -------------------------------------------------------------------------
    // Pure-Rust TLS (rcgen 0.13 + rustls 0.23 ring + tokio-rustls 0.26)
    // -------------------------------------------------------------------------

    pub fn load_or_generate_tls(&self, lan_ip: Option<Ipv4Addr>) -> Result<TlsMaterial, String> {
        let tls_dir = self.data_dir.join("tls");
        let cert_path = tls_dir.join("cert.pem");
        let key_path = tls_dir.join("key.pem");

        if !cert_path.is_file() || !key_path.is_file() {
            let mut san_list = vec!["127.0.0.1".to_string(), "localhost".to_string()];
            if let Some(ip) = lan_ip {
                let s = ip.to_string();
                if !san_list.contains(&s) {
                    san_list.push(s);
                }
            }
            let rcgen::CertifiedKey { cert, key_pair } =
                rcgen::generate_simple_self_signed(san_list)
                    .map_err(|e| format!("TLS cert generation failed: {e}"))?;
            atomic_write_file(&cert_path, cert.pem().as_bytes())?;
            atomic_write_file(&key_path, key_pair.serialize_pem().as_bytes())?;
        }

        let cert_bytes = fs::read(&cert_path)
            .map_err(|e| format!("Failed to read TLS cert {}: {e}", cert_path.display()))?;
        let key_bytes = fs::read(&key_path)
            .map_err(|e| format!("Failed to read TLS key {}: {e}", key_path.display()))?;

        let mut cert_reader = BufReader::new(cert_bytes.as_slice());
        let certs: Vec<rustls::pki_types::CertificateDer<'static>> =
            rustls_pemfile::certs(&mut cert_reader)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Failed to parse TLS cert.pem: {e}"))?;
        if certs.is_empty() {
            return Err("No certificate found in TLS cert.pem".to_string());
        }

        let mut key_reader = BufReader::new(key_bytes.as_slice());
        let key = rustls_pemfile::private_key(&mut key_reader)
            .map_err(|e| format!("Failed to parse TLS key.pem: {e}"))?
            .ok_or_else(|| "No private key found in TLS key.pem".to_string())?;

        let fingerprint_sha256 = hex::encode(Sha256::digest(certs[0].as_ref()));

        install_ring_default_provider();
        let mut server_config = rustls::ServerConfig::builder_with_provider(ring_crypto_provider())
            .with_safe_default_protocol_versions()
            .map_err(|e| format!("Failed to configure TLS protocol versions: {e}"))?
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .map_err(|e| format!("Failed to build rustls ServerConfig: {e}"))?;
        server_config.alpn_protocols = vec![b"http/1.1".to_vec()];

        let acceptor = TlsAcceptor::from(Arc::new(server_config));
        println!("Jisr TLS initialized (SHA-256): {fingerprint_sha256}");
        self.audit(
            "TLS_INITIALIZED",
            None,
            None,
            &format!("sha256={fingerprint_sha256} path={}", cert_path.display()),
        );

        Ok(TlsMaterial {
            acceptor,
            fingerprint_sha256,
            cert_path,
        })
    }

    // -------------------------------------------------------------------------
    // Buffered Rotating Audit Log (logs/security_audit.jsonl, max 5 MB)
    // -------------------------------------------------------------------------

    pub fn audit(&self, event: &str, ip: Option<IpAddr>, device_id: Option<&str>, detail: &str) {
        let entry = AuditEvent {
            ts: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            event: event.to_string(),
            ip: ip.map(|addr| addr.to_string()),
            device_id: device_id.map(|s| s.to_string()),
            detail: detail.to_string(),
        };

        if let Ok(line) = serde_json::to_string(&entry) {
            if let Ok(mut guard) = self.audit_ring.lock() {
                if guard.len() >= MAX_AUDIT_RING_LINES {
                    guard.pop_front();
                }
                guard.push_back(line);
            }
        }
    }

    pub fn flush_audit_log(&self) {
        let lines: Vec<String> = {
            let mut guard = match self.audit_ring.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if guard.is_empty() {
                return;
            }
            guard.drain(..).collect()
        };

        if let Some(parent) = self.audit_log_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }

        let max_bytes = self.policy.audit.max_log_mb.saturating_mul(1024 * 1024);
        if let Ok(meta) = fs::metadata(&self.audit_log_path) {
            if meta.len() >= max_bytes {
                let rotated = rotated_audit_path(&self.audit_log_path);
                let _ = fs::remove_file(&rotated);
                let _ = fs::rename(&self.audit_log_path, &rotated);
            }
        }

        if let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.audit_log_path)
        {
            for line in lines {
                let _ = writeln!(file, "{line}");
            }
            let _ = file.flush();
        }
    }

    // -------------------------------------------------------------------------
    // Panic Lock & LAN State
    // -------------------------------------------------------------------------

    pub fn trigger_panic_lock(&self, actor: &str) {
        {
            let _gate = self.folder_launch_gate.lock().unwrap_or_else(|e| e.into_inner());
            self.panic_locked.store(true, Ordering::SeqCst);
        }

        if let Ok(mut guard) = self.pairing_code.lock() {
            if let Some(active) = guard.as_mut() {
                active.raw_code_ram_only.clear();
                active.used = true;
            }
            *guard = None;
        }

        if let Ok(mut guard) = self.ws_tickets.lock() {
            guard.clear();
        }

        self.lan_active.store(false, Ordering::SeqCst);
        if let Ok(mut ip_guard) = self.active_lan_ip.write() {
            *ip_guard = None;
        }
        let _ = self.lan_control_tx.send(false);
        let _ = self.panic_tx.send(());

        self.audit(
            "PANIC_LOCK_ACTIVATED",
            None,
            None,
            &format!("actor={actor} all WS/tickets/pairing/LAN terminated"),
        );
        self.flush_audit_log();
    }

    pub fn unlock_panic_lock(&self, actor: &str) {
        self.panic_locked.store(false, Ordering::SeqCst);
        self.audit(
            "PANIC_LOCK_CLEARED",
            None,
            None,
            &format!("actor={actor}"),
        );
    }

    // Serialize only the final lock check and process creation with Panic Lock.
    // Filesystem lookups and waiting for Explorer must stay outside this section.
    pub(crate) fn launch_folder_if_unlocked(
        &self,
        launch: impl FnOnce() -> std::io::Result<()>,
    ) -> Option<std::io::Result<()>> {
        let _gate = self.folder_launch_gate.lock().ok()?;
        (!self.is_panic_locked()).then(launch)
    }

    pub fn is_panic_locked(&self) -> bool {
        self.panic_locked.load(Ordering::SeqCst)
    }

    pub fn subscribe_panic(&self) -> broadcast::Receiver<()> {
        self.panic_tx.subscribe()
    }

    pub fn subscribe_revocations(&self) -> broadcast::Receiver<Option<String>> {
        self.revoke_tx.subscribe()
    }

    pub fn is_lan_active(&self) -> bool {
        self.lan_active.load(Ordering::SeqCst)
    }

    pub fn active_lan_ip(&self) -> Option<IpAddr> {
        if !self.is_lan_active() {
            return None;
        }
        self.active_lan_ip
            .read()
            .ok()
            .and_then(|g| g.map(IpAddr::V4))
    }

    pub fn set_lan_active(&self, enabled: bool, actor: &str) -> Result<Option<Ipv4Addr>, String> {
        if enabled {
            if self.is_panic_locked() {
                return Err("Cannot enable LAN while Panic Lock is active".to_string());
            }
            let ip = self.select_lan_ipv4()?;
            if let Ok(mut guard) = self.active_lan_ip.write() {
                *guard = Some(ip);
            }
            self.lan_active.store(true, Ordering::SeqCst);
            let _ = self.lan_control_tx.send(true);
            self.audit(
                "LAN_ENABLED",
                None,
                None,
                &format!("actor={actor} lan_ip={ip}"),
            );
            Ok(Some(ip))
        } else {
            self.lan_active.store(false, Ordering::SeqCst);
            if let Ok(mut guard) = self.active_lan_ip.write() {
                *guard = None;
            }
            let _ = self.lan_control_tx.send(false);
            self.audit("LAN_DISABLED", None, None, &format!("actor={actor}"));
            Ok(None)
        }
    }

    pub fn subscribe_lan_control(&self) -> watch::Receiver<bool> {
        self.lan_control_tx.subscribe()
    }
}

// =============================================================================
// Win32 HKCU Autostart (Migrated from legacy src/config.rs -> JisrContinuityHub)
// =============================================================================

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn get_autostart_enabled() -> bool {
    let subkey = to_wide_null(AUTOSTART_SUBKEY);
    let val_name = to_wide_null(AUTOSTART_VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        );
        if status != ERROR_SUCCESS {
            return false;
        }
        let mut buf_size: u32 = 0;
        let q = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut buf_size,
        );
        RegCloseKey(hkey);
        q == ERROR_SUCCESS && buf_size > 2
    }
}

pub fn set_autostart_enabled(enabled: bool) -> bool {
    let subkey = to_wide_null(AUTOSTART_SUBKEY);
    let val_name = to_wide_null(AUTOSTART_VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE | KEY_READ,
            &mut hkey,
        );
        if status != ERROR_SUCCESS {
            return false;
        }

        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --daemon", exe.display());
                let wide = to_wide_null(&cmd);
                let byte_len = (wide.len() * std::mem::size_of::<u16>()) as u32;
                let _ = RegSetValueExW(
                    hkey,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    byte_len,
                );
            }
        } else {
            let _ = RegDeleteValueW(hkey, val_name.as_ptr());
        }
        RegCloseKey(hkey);
    }
    get_autostart_enabled()
}

// =============================================================================
// Internal Helpers
// =============================================================================

fn extract_cookie_value<'a>(cookie_header: &'a str, name: &str) -> Option<&'a str> {
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == name {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn parse_host_and_port(raw: &str) -> Option<(&str, Option<u16>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains(char::is_whitespace)
        || trimmed.contains('/')
        || trimmed.contains('@')
        || trimmed.contains('?')
        || trimmed.contains('#')
    {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix('[') {
        let close_idx = rest.find(']')?;
        let host = &rest[..close_idx];
        let after = &rest[close_idx + 1..];
        if after.is_empty() {
            return Some((host, None));
        }
        let port_str = after.strip_prefix(':')?;
        let port = port_str.parse::<u16>().ok()?;
        return Some((host, Some(port)));
    }

    if trimmed == "::1" {
        return Some(("::1", None));
    }

    if let Some((host, port_str)) = trimmed.rsplit_once(':') {
        if host.contains(':') {
            return None;
        }
        if host.is_empty() {
            return None;
        }
        let port = port_str.parse::<u16>().ok()?;
        return Some((host, Some(port)));
    }

    Some((trimmed, None))
}

fn sanitize_device_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "جهاز موثوق".to_string()
    } else {
        trimmed.to_string()
    }
}

fn select_lan_ipv4_with_policy(enforce_rfc1918_only: bool) -> Result<Ipv4Addr, String> {
    let probes = ["8.8.8.8:80", "192.168.1.1:80", "10.0.0.1:80"];
    let mut detected: Option<Ipv4Addr> = None;

    for target in probes {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(local) = sock.local_addr() {
                    if let IpAddr::V4(v4) = local.ip() {
                        if !v4.is_unspecified() && !v4.is_loopback() {
                            detected = Some(v4);
                            break;
                        }
                    }
                }
            }
        }
    }

    let ip = detected.ok_or_else(|| {
        "Could not detect active outbound IPv4 LAN interface".to_string()
    })?;

    if enforce_rfc1918_only && !validate_rfc1918_ipv4(ip) {
        return Err(format!(
            "Refusing LAN bind on non-RFC1918 address {ip} (enforce_rfc1918_only=true)"
        ));
    }

    Ok(ip)
}

fn resolve_audit_log_path(configured: &str, data_dir: &Path) -> PathBuf {
    let candidate = PathBuf::from(configured);
    if candidate.is_absolute() {
        return candidate;
    }
    let parent = candidate.parent().unwrap_or_else(|| Path::new("logs"));
    if is_dir_writable(parent) {
        return candidate;
    }
    let filename = candidate
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "security_audit.jsonl".to_string());
    data_dir.join(filename)
}

fn rotated_audit_path(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "security_audit".to_string());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_else(|| "jsonl".to_string());
    path.with_file_name(format!("{stem}.1.{ext}"))
}
