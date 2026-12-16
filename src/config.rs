//! Hardened persistent configuration, atomic writes, 30-day tablet pairing tokens, and Win32 HKCU autostart.

use chrono::{Duration, Local, NaiveDateTime};
use rand::rngs::OsRng;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};

const AUTOSTART_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const AUTOSTART_VALUE_NAME: &str = "MiqatObsidianPowerGlass";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrustedToken {
    #[serde(default = "generate_short_id")]
    pub id: String,
    pub token: String,
    pub device: String,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrustedDeviceView {
    pub id: String,
    pub device: String,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConfigData {
    #[serde(default = "default_true")]
    lan_enabled: bool,
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default = "generate_pin")]
    pin: String,
    #[serde(default)]
    trusted_tokens: Vec<TrustedToken>,
}

fn default_true() -> bool {
    true
}

fn default_port() -> u16 {
    8765
}

pub fn generate_pin() -> String {
    let n: u32 = OsRng.gen_range(100_000..1_000_000);
    format!("{:06}", n)
}

fn generate_short_id() -> String {
    let mut bytes = [0u8; 4];
    OsRng.fill(&mut bytes);
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    )
}

fn generate_token() -> String {
    let mut bytes = [0u8; 24];
    OsRng.fill(&mut bytes);
    let mut out = String::with_capacity(48);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Atomic file write: writes to sibling `.tmp` first, then renames over target.
pub fn atomic_write_file(path: &Path, contents: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp_path = path.with_extension("json.tmp");
    if fs::write(&tmp_path, contents).is_ok() {
        if fs::rename(&tmp_path, path).is_err() {
            let _ = fs::write(path, contents);
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

pub fn default_config_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MiqatPowerGlass").join("config.json")
}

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

pub struct AppConfig {
    path: PathBuf,
    inner: RwLock<ConfigData>,
}

impl AppConfig {
    pub fn load(path: Option<PathBuf>) -> Self {
        let cfg_path = path.unwrap_or_else(default_config_path);
        let data = Self::read_from_disk(&cfg_path).unwrap_or_else(|| ConfigData {
            lan_enabled: true,
            port: 8765,
            pin: generate_pin(),
            trusted_tokens: Vec::new(),
        });
        let cfg = Self {
            path: cfg_path,
            inner: RwLock::new(data),
        };
        cfg.prune_and_save();
        cfg
    }

    fn read_from_disk(path: &Path) -> Option<ConfigData> {
        let raw = fs::read_to_string(path).ok()?;
        let mut parsed: ConfigData = serde_json::from_str(&raw).ok()?;
        if parsed.pin.len() != 6 || !parsed.pin.chars().all(|c| c.is_ascii_digit()) {
            parsed.pin = generate_pin();
        }
        for t in &mut parsed.trusted_tokens {
            if t.id.is_empty() {
                t.id = generate_short_id();
            }
        }
        Some(parsed)
    }

    fn save_locked(&self, data: &ConfigData) {
        if let Ok(text) = serde_json::to_string_pretty(data) {
            atomic_write_file(&self.path, text.as_bytes());
        }
    }

    fn prune_locked(data: &mut ConfigData) -> bool {
        let now = Local::now().naive_local();
        let before = data.trusted_tokens.len();
        data.trusted_tokens.retain(|t| {
            NaiveDateTime::parse_from_str(&t.expires_at, "%Y-%m-%dT%H:%M:%S")
                .map(|dt| dt > now)
                .unwrap_or(false)
        });
        data.trusted_tokens.len() != before
    }

    fn prune_and_save(&self) {
        if let Ok(mut guard) = self.inner.write() {
            Self::prune_locked(&mut guard);
            self.save_locked(&guard);
        }
    }

    pub fn lan_enabled(&self) -> bool {
        self.inner.read().map(|g| g.lan_enabled).unwrap_or(true)
    }

    pub fn port(&self) -> u16 {
        self.inner.read().map(|g| g.port).unwrap_or(8765)
    }

    pub fn pin(&self) -> String {
        self.inner
            .read()
            .map(|g| g.pin.clone())
            .unwrap_or_else(|_| generate_pin())
    }

    pub fn set_lan_enabled(&self, enabled: bool) {
        if let Ok(mut guard) = self.inner.write() {
            guard.lan_enabled = enabled;
            self.save_locked(&guard);
        }
    }

    pub fn set_pin(&self, custom_pin: Option<&str>) -> Result<String, String> {
        let next = match custom_pin {
            Some(p) => {
                let cleaned = p.trim();
                if cleaned.len() != 6 || !cleaned.chars().all(|c| c.is_ascii_digit()) {
                    return Err("يجب أن يتكوّن رمز PIN من 6 أرقام.".to_string());
                }
                cleaned.to_string()
            }
            None => generate_pin(),
        };
        if let Ok(mut guard) = self.inner.write() {
            guard.pin = next.clone();
            self.save_locked(&guard);
        }
        Ok(next)
    }

    pub fn issue_token(&self, device_label: &str, days: i64) -> String {
        let token = generate_token();
        let now = Local::now().naive_local();
        let expires = now + Duration::days(days.max(1));
        if let Ok(mut guard) = self.inner.write() {
            Self::prune_locked(&mut guard);
            let label: String = device_label.chars().take(48).collect();
            guard.trusted_tokens.push(TrustedToken {
                id: generate_short_id(),
                token: token.clone(),
                device: label,
                created_at: now.format("%Y-%m-%dT%H:%M:%S").to_string(),
                expires_at: expires.format("%Y-%m-%dT%H:%M:%S").to_string(),
            });
            if guard.trusted_tokens.len() > 20 {
                let drain_n = guard.trusted_tokens.len() - 20;
                guard.trusted_tokens.drain(0..drain_n);
            }
            self.save_locked(&guard);
        }
        token
    }

    pub fn is_valid_token(&self, token: &str) -> bool {
        if token.is_empty() {
            return false;
        }
        if let Ok(mut guard) = self.inner.write() {
            if Self::prune_locked(&mut guard) {
                self.save_locked(&guard);
            }
            return guard
                .trusted_tokens
                .iter()
                .any(|item| constant_time_eq(&item.token, token));
        }
        false
    }

    pub fn trusted_count(&self) -> usize {
        if let Ok(mut guard) = self.inner.write() {
            if Self::prune_locked(&mut guard) {
                self.save_locked(&guard);
            }
            return guard.trusted_tokens.len();
        }
        0
    }

    pub fn list_trusted_devices(&self) -> Vec<TrustedDeviceView> {
        if let Ok(mut guard) = self.inner.write() {
            if Self::prune_locked(&mut guard) {
                self.save_locked(&guard);
            }
            return guard
                .trusted_tokens
                .iter()
                .map(|t| TrustedDeviceView {
                    id: t.id.clone(),
                    device: t.device.clone(),
                    created_at: t.created_at.clone(),
                    expires_at: t.expires_at.clone(),
                })
                .collect();
        }
        Vec::new()
    }

    pub fn revoke_device_by_id(&self, id: &str) -> bool {
        if let Ok(mut guard) = self.inner.write() {
            let before = guard.trusted_tokens.len();
            guard.trusted_tokens.retain(|t| t.id != id);
            if guard.trusted_tokens.len() != before {
                self.save_locked(&guard);
                return true;
            }
        }
        false
    }

    pub fn revoke_all_tokens(&self) {
        if let Ok(mut guard) = self.inner.write() {
            guard.trusted_tokens.clear();
            self.save_locked(&guard);
        }
    }
}
