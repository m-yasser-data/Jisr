//! Power scheduler, smart CPU/Idle guards, dedicated-thread Awake keeper, Event 1074/1075 sync,
//! arboard clipboard sync, safe HTTP(S) URL launcher, and live Markdown scratchpad (`config/scratchpad.md`).

use crate::ai_brain::contains_sensitive_secret;
use crate::security::{atomic_write_file, ct_eq_str, random_hex_128};
use chrono::{DateTime, Duration, Local, NaiveDateTime, SecondsFormat, Utc};
use hmac::{Hmac, Mac};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration as StdDuration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::broadcast;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_SUCCESS, HANDLE, LUID};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::Power::{
    SetSuspendState, SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED,
    ES_SYSTEM_REQUIRED,
};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

type HmacSha256 = Hmac<Sha256>;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_CLIPBOARD_CHARS: usize = 16_384;
const MAX_CLIPBOARD_HISTORY: usize = 20;
const DEFAULT_PRIVACY_PAUSE_SECS: u64 = 300;
const POWER_CONFIRM_TTL_SECS: u64 = 30;
const MAX_POWER_CONFIRM_NONCES: usize = 64;
const MAX_SCRATCHPAD_BYTES: usize = 256 * 1024;

pub trait CommandRunner: Send + Sync {
    fn run(&self, program: &str, args: &[String]) -> (i32, String);
}

pub trait SoftExecutor: Send + Sync {
    fn execute(&self, action: &str) -> Result<(), String>;
}

pub struct SystemRunner;

fn resolve_system32_program(program: &str) -> PathBuf {
    if matches!(program, "shutdown" | "wevtutil") {
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let candidate = root.join("System32").join(format!("{program}.exe"));
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(program)
}

impl CommandRunner for SystemRunner {
    fn run(&self, program: &str, args: &[String]) -> (i32, String) {
        let resolved = resolve_system32_program(program);
        match Command::new(resolved)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(out) => {
                let code = out.status.code().unwrap_or(-1);
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&out.stderr));
                (code, text.trim().to_string())
            }
            Err(e) => (-1, e.to_string()),
        }
    }
}

fn enable_shutdown_privilege() -> Result<(), String> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return Err(format!(
                "تعذر فتح صلاحيات العملية (OpenProcessToken err={})",
                GetLastError()
            ));
        }

        let priv_name: Vec<u16> = "SeShutdownPrivilege"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut luid = LUID {
            LowPart: 0,
            HighPart: 0,
        };
        if LookupPrivilegeValueW(std::ptr::null(), priv_name.as_ptr(), &mut luid) == 0 {
            let err = GetLastError();
            let _ = CloseHandle(token);
            return Err(format!(
                "تعذر العثور على صلاحية الإغلاق (LookupPrivilegeValueW err={err})"
            ));
        }

        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        let ok = AdjustTokenPrivileges(
            token,
            0,
            &tp,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        let last_err = GetLastError();
        let _ = CloseHandle(token);
        if ok == 0 || last_err != ERROR_SUCCESS {
            return Err(format!(
                "رفض نظام Windows منح صلاحية SeShutdownPrivilege (err={last_err})"
            ));
        }
        Ok(())
    }
}

pub struct Win32SoftExecutor;

impl SoftExecutor for Win32SoftExecutor {
    fn execute(&self, action: &str) -> Result<(), String> {
        unsafe {
            match action {
                "sleep" => {
                    enable_shutdown_privilege()?;
                    if SetSuspendState(0, 0, 0) == 0 {
                        return Err(format!(
                            "فشل تفعيل وضع السكون على Windows (SetSuspendState err={})",
                            GetLastError()
                        ));
                    }
                    Ok(())
                }
                "hibernate" => {
                    enable_shutdown_privilege()?;
                    if SetSuspendState(1, 0, 0) == 0 {
                        return Err(format!(
                            "فشل تفعيل وضع الإسبات — تأكد أن Hibernate مفعل على النظام (err={})",
                            GetLastError()
                        ));
                    }
                    Ok(())
                }
                "lock" => {
                    if LockWorkStation() == 0 {
                        return Err(format!(
                            "فشل قفل شاشة Windows (LockWorkStation err={})",
                            GetLastError()
                        ));
                    }
                    Ok(())
                }
                _ => Err(format!("إجراء الطاقة غير مدعوم: {action}")),
            }
        }
    }
}

pub fn find_chromium_binary() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Strictly validate `http://` or `https://` URL before launching on the PC.
pub fn validate_safe_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.len() < 10 || trimmed.len() > 2048 {
        return Err("طول الرابط غير صالح.".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err("يُسمح فقط بروابط http:// أو https:// الآمنة.".to_string());
    }
    let after_scheme = if lower.starts_with("https://") {
        &trimmed[8..]
    } else {
        &trimmed[7..]
    };
    let authority = after_scheme
        .split(&['/', '?', '#'][..])
        .next()
        .unwrap_or("");
    if authority.is_empty() || authority.contains('@') || after_scheme.starts_with('/') {
        return Err("الرابط غير صالح: يجب تحديد مضيف صحيح بدون بيانات اعتماد.".to_string());
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '|' | ';' | '<' | '>'))
    {
        return Err("يحتوي الرابط على محارف غير مسموح بها.".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn open_url_on_pc(raw: &str) -> Result<String, String> {
    let safe = validate_safe_http_url(raw)?;
    if let Some(browser) = find_chromium_binary() {
        Command::new(browser)
            .args(["--", &safe])
            .spawn()
            .map_err(|e| e.to_string())?;
    } else {
        Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &safe])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(safe)
}

pub fn get_clipboard_text() -> Result<String, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("تعذر تهيئة الحافظة حاليًا: {e}"))?;
    match clipboard.get_text() {
        Ok(text) => Ok(text.chars().take(MAX_CLIPBOARD_CHARS).collect()),
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        Err(e) => Err(format!("تعذر قراءة الحافظة: {e}")),
    }
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    let limited: String = text.chars().take(MAX_CLIPBOARD_CHARS).collect();
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("تعذر فتح الحافظة للكتابة: {e}"))?;
    clipboard
        .set_text(limited)
        .map_err(|e| format!("فشل تعيين نص الحافظة: {e}"))
}

pub fn action_label_ar(action: &str) -> &'static str {
    match action {
        "shutdown" => "إيقاف التشغيل",
        "restart" => "إعادة التشغيل",
        "sleep" => "وضع السكون",
        "hibernate" => "وضع الإسبات",
        "lock" => "قفل الشاشة",
        "screen_off" => "إطفاء الشاشة",
        "awake" => "وضع اليقظة",
        _ => "عملية طاقة",
    }
}

pub fn build_command_preview(
    action: &str,
    seconds: u64,
    force: bool,
    comment: &str,
) -> Result<String, String> {
    match action {
        "shutdown" | "restart" => {
            let flag = if action == "shutdown" { "/s" } else { "/r" };
            let mut parts = vec![
                "shutdown".to_string(),
                flag.to_string(),
                "/t".to_string(),
                seconds.to_string(),
            ];
            if force {
                parts.push("/f".to_string());
            }
            let trimmed = comment.trim();
            if !trimmed.is_empty() {
                let safe: String = trimmed.replace('"', "'").chars().take(120).collect();
                parts.push("/c".to_string());
                parts.push(format!("\"{safe}\""));
            }
            Ok(parts.join(" "))
        }
        "sleep" => Ok(format!(
            "timeout /t {seconds} & rundll32.exe powrprof.dll,SetSuspendState 0,1,0"
        )),
        "hibernate" => Ok(format!("timeout /t {seconds} & shutdown /h")),
        "lock" => Ok(format!(
            "timeout /t {seconds} & rundll32.exe user32.dll,LockWorkStation"
        )),
        _ => Err(format!("Unsupported action: {action}")),
    }
}

pub fn compute_seconds_until_clock(target_hhmm: &str, now: NaiveDateTime) -> Result<u64, String> {
    let trimmed = target_hhmm.trim();
    let mut parts = trimmed.split(':');
    let h_str = parts.next().ok_or("Invalid time format. Expected HH:MM.")?;
    let m_str = parts.next().ok_or("Invalid time format. Expected HH:MM.")?;
    if parts.next().is_some() {
        return Err("Invalid time format. Expected HH:MM.".to_string());
    }
    let hour: u32 = h_str
        .parse()
        .map_err(|_| "Invalid hour in HH:MM.".to_string())?;
    let minute: u32 = m_str
        .parse()
        .map_err(|_| "Invalid minute in HH:MM.".to_string())?;
    if hour > 23 || minute > 59 {
        return Err("Hour must be 0-23 and minute 0-59.".to_string());
    }
    let date = now.date();
    let mut target = date
        .and_hms_opt(hour, minute, 0)
        .ok_or("Invalid clock time.")?;
    if target <= now {
        target += Duration::days(1);
    }
    let diff = (target - now).num_seconds().max(1) as u64;
    Ok(diff)
}

pub fn get_user_idle_seconds() -> u64 {
    unsafe {
        let mut lii = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut lii) != 0 {
            let now_tick = GetTickCount64() as u32;
            let elapsed_ms = now_tick.wrapping_sub(lii.dwTime);
            return (elapsed_ms / 1000) as u64;
        }
    }
    0
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SmartGuardState {
    pub active: bool,
    pub kind: String,
    pub action: String,
    pub action_ar: String,
    pub threshold_percent: u32,
    pub target_seconds: u64,
    pub accumulated_seconds: u64,
    pub force: bool,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimerState {
    pub active: bool,
    pub action: String,
    pub duration_seconds: u64,
    pub started_at: String,
    pub target_at: String,
    pub force: bool,
    pub comment: String,
    pub source: String,
    pub command_preview: String,
}

impl Default for TimerState {
    fn default() -> Self {
        Self {
            active: false,
            action: "shutdown".to_string(),
            duration_seconds: 0,
            started_at: String::new(),
            target_at: String::new(),
            force: false,
            comment: String::new(),
            source: "jisr".to_string(),
            command_preview: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimerView {
    #[serde(flatten)]
    pub base: TimerState,
    pub remaining_seconds: u64,
    pub action_ar: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub timestamp: String,
    pub event: String,
    pub action: String,
    pub action_ar: String,
    pub duration_seconds: u64,
    pub note: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalShutdownInfo {
    pub detected: bool,
    pub event_time: String,
    pub shutdown_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerStatus {
    pub timer: TimerView,
    pub smart_guard: SmartGuardState,
    pub awake_mode: bool,
    pub external_shutdown: Option<ExternalShutdownInfo>,
    pub history: Vec<HistoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedState {
    timer: TimerState,
    history: Vec<HistoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScratchpadData {
    pub content: String,
    pub updated_at: String,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardHistoryItem {
    pub id: u64,
    pub text: String,
    pub source: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardSyncSnapshot {
    pub items: Vec<ClipboardHistoryItem>,
    pub privacy_paused: bool,
    pub privacy_pause_remaining_secs: u64,
    pub blocked_secrets_count: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClipboardWsEvent {
    Snapshot(ClipboardSyncSnapshot),
    Clipped {
        item: ClipboardHistoryItem,
        privacy_paused: bool,
        privacy_pause_remaining_secs: u64,
    },
    Cleared,
    PrivacyState {
        privacy_paused: bool,
        privacy_pause_remaining_secs: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardIngestOutcome {
    Pushed(String),
    Duplicate,
    Empty,
    Paused,
    BlockedSecret,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShareDropOutcome {
    pub kind: String,
    pub content: String,
    pub opened_on_pc: bool,
    pub item: Option<ClipboardHistoryItem>,
}

struct ClipboardRamState {
    items: VecDeque<ClipboardHistoryItem>,
    next_id: u64,
    last_seen_digest: String,
    privacy_pause_until: Option<Instant>,
    blocked_secrets_count: u64,
}

impl Default for ClipboardRamState {
    fn default() -> Self {
        Self {
            items: VecDeque::with_capacity(MAX_CLIPBOARD_HISTORY),
            next_id: 1,
            last_seen_digest: String::new(),
            privacy_pause_until: None,
            blocked_secrets_count: 0,
        }
    }
}

struct PendingPowerNonce {
    nonce: String,
    hmac_tag: [u8; 32],
    caller_id: String,
    action: String,
    expires_at: Instant,
    used: bool,
}

fn sha256_hex(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    hex::encode(h.finalize())
}

pub fn validate_share_drop_payload(raw: &str) -> Result<(String, bool), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("المحتوى المرسل فارغ.".to_string());
    }
    if trimmed.chars().count() > MAX_CLIPBOARD_CHARS {
        return Err("حجم النص يتجاوز الحد المسموح به.".to_string());
    }

    let lower = trimmed.to_ascii_lowercase();
    for banned_prefix in [
        "file:",
        "javascript:",
        "vbscript:",
        "data:",
        "cmd:",
        "powershell:",
        "pwsh:",
        "ms-",
        "wscript:",
        "cscript:",
        "mshta:",
        "about:",
        "blob:",
    ] {
        if lower.starts_with(banned_prefix) {
            return Err("مرفوض: مخطط الرابط غير آمن. يُسمح فقط بالنصوص أو روابط http(s)://.".to_string());
        }
    }

    // Check if single-token URI with any scheme
    if !trimmed.chars().any(|c| c.is_whitespace()) {
        if let Some((scheme, rest)) = trimmed.split_once(':') {
            let valid_scheme_syntax = scheme.len() >= 2
                && scheme
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic())
                    .unwrap_or(false)
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
            if valid_scheme_syntax && !rest.is_empty() {
                if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
                    let safe_url = validate_safe_http_url(trimmed)?;
                    return Ok((safe_url, true));
                }
                return Err(format!(
                    "مرفوض: المخطط ({scheme}:) غير مسموح به. يُسمح فقط بـ http:// أو https://."
                ));
            }
        }
    } else {
        // Multi-word plain text: still block embedded dangerous scheme URIs
        for token in trimmed.split_whitespace() {
            let clean_tok = token.trim_matches(&['"', '\'', '<', '>', '(', ')', '[', ']'][..]);
            let tok_lower = clean_tok.to_ascii_lowercase();
            for banned in [
                "file://",
                "file:/",
                "javascript:",
                "vbscript:",
                "cmd://",
                "powershell://",
                "ms-msdt:",
                "ms-settings:",
            ] {
                if tok_lower.starts_with(banned) {
                    return Err("مرفوض: يحتوي النص على رابط ذي مخطط محظور أمنيًا.".to_string());
                }
            }
        }
    }

    Ok((trimmed.to_string(), false))
}

#[derive(Debug, Clone)]
struct WindowsEventInfo {
    event_id: u32,
    timestamp: NaiveDateTime,
    shutdown_type: String,
}

fn parse_wevtutil_latest(output: &str) -> Option<WindowsEventInfo> {
    let mut event_id: Option<u32> = None;
    let mut date_str: Option<String> = None;
    let mut shutdown_type = "shutdown".to_string();

    for line in output.lines() {
        let trimmed = line.trim();
        if event_id.is_none() {
            if let Some(rest) = trimmed.strip_prefix("Event ID:") {
                event_id = rest.trim().parse().ok();
            }
        }
        if date_str.is_none() {
            if let Some(rest) = trimmed.strip_prefix("Date:") {
                date_str = Some(rest.trim().to_string());
            }
        }
        if let Some(rest) = trimmed.strip_prefix("Shutdown Type:") {
            let val = rest.trim().to_lowercase();
            if !val.is_empty() {
                shutdown_type = val;
            }
        }
    }

    let id = event_id?;
    let raw_date = date_str?;
    let dt = if let Ok(fixed) = DateTime::parse_from_rfc3339(&raw_date) {
        fixed.with_timezone(&Local).naive_local()
    } else {
        let prefix: String = raw_date.chars().take(19).collect();
        NaiveDateTime::parse_from_str(&prefix, "%Y-%m-%dT%H:%M:%S").ok()?
    };

    Some(WindowsEventInfo {
        event_id: id,
        timestamp: dt,
        shutdown_type,
    })
}

struct InnerState {
    timer: TimerState,
    smart_guard: SmartGuardState,
    history: Vec<HistoryEntry>,
    event_cache: Option<(Instant, Option<WindowsEventInfo>)>,
}

pub struct ContinuityManager {
    state_path: PathBuf,
    scratchpad_path: PathBuf,
    runner: Arc<dyn CommandRunner>,
    soft_executor: Arc<dyn SoftExecutor>,
    enable_event_probe: bool,
    awake_enabled: Arc<AtomicBool>,
    awake_tx: Option<mpsc::Sender<bool>>,
    soft_generation: Arc<AtomicU64>,
    scratchpad_lock: Mutex<()>,
    inner: Arc<Mutex<InnerState>>,
    power_hmac_key: [u8; 32],
    power_nonces: Mutex<Vec<PendingPowerNonce>>,
    clipboard_ram: Mutex<ClipboardRamState>,
    clipboard_tx: broadcast::Sender<ClipboardWsEvent>,
}

impl Drop for ContinuityManager {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.clipboard_ram.lock() {
            guard.items.clear();
            guard.last_seen_digest.clear();
        }
    }
}

impl ContinuityManager {
    pub fn new(
        data_dir: &Path,
        runner: Option<Arc<dyn CommandRunner>>,
        soft_executor: Option<Arc<dyn SoftExecutor>>,
        enable_event_probe: bool,
    ) -> Arc<Self> {
        let state_path = data_dir.join("state.json");
        let scratchpad_path = data_dir.join("scratchpad.md");
        let mut persisted = fs::read_to_string(&state_path)
            .ok()
            .and_then(|s| serde_json::from_str::<PersistedState>(&s).ok())
            .unwrap_or_default();
        if persisted.timer.active
            && matches!(
                persisted.timer.action.as_str(),
                "sleep" | "hibernate" | "lock"
            )
        {
            persisted.timer.active = false;
            if let Ok(text) = serde_json::to_string_pretty(&persisted) {
                let _ = atomic_write_file(&state_path, text.as_bytes());
            }
        }

        // Dedicated Win32 Awake thread (`SetThreadExecutionState` is thread-affine)
        let awake_tx = if enable_event_probe {
            let (tx, rx) = mpsc::channel::<bool>();
            std::thread::spawn(move || {
                while let Ok(keep_awake) = rx.recv() {
                    unsafe {
                        if keep_awake {
                            SetThreadExecutionState(
                                ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
                            );
                        } else {
                            SetThreadExecutionState(ES_CONTINUOUS);
                        }
                    }
                }
            });
            Some(tx)
        } else {
            None
        };

        let mut power_hmac_key = [0u8; 32];
        OsRng.fill_bytes(&mut power_hmac_key);
        let (clipboard_tx, _) = broadcast::channel(32);

        Arc::new(Self {
            state_path,
            scratchpad_path,
            runner: runner.unwrap_or_else(|| Arc::new(SystemRunner)),
            soft_executor: soft_executor.unwrap_or_else(|| Arc::new(Win32SoftExecutor)),
            enable_event_probe,
            awake_enabled: Arc::new(AtomicBool::new(false)),
            awake_tx,
            soft_generation: Arc::new(AtomicU64::new(0)),
            scratchpad_lock: Mutex::new(()),
            inner: Arc::new(Mutex::new(InnerState {
                timer: persisted.timer,
                smart_guard: SmartGuardState::default(),
                history: persisted.history.into_iter().take(50).collect(),
                event_cache: None,
            })),
            power_hmac_key,
            power_nonces: Mutex::new(Vec::new()),
            clipboard_ram: Mutex::new(ClipboardRamState::default()),
            clipboard_tx,
        })
    }

    pub fn has_active_cpu_guard(&self) -> bool {
        if let Ok(inner) = self.inner.lock() {
            return inner.smart_guard.active && inner.smart_guard.kind == "cpu_quiet";
        }
        false
    }

    pub fn has_active_smart_guard(&self) -> bool {
        if let Ok(inner) = self.inner.lock() {
            return inner.smart_guard.active;
        }
        false
    }

    pub fn background_tick(&self, dt_secs: u64, cpu_percent: u32) {
        let mut fire_action: Option<(String, bool, String)> = None;
        {
            let Ok(mut inner) = self.inner.lock() else {
                return;
            };
            if inner.smart_guard.active {
                if inner.smart_guard.kind == "idle" {
                    let idle = get_user_idle_seconds();
                    inner.smart_guard.accumulated_seconds =
                        idle.min(inner.smart_guard.target_seconds);
                    if idle >= inner.smart_guard.target_seconds {
                        let act = inner.smart_guard.action.clone();
                        let force = inner.smart_guard.force;
                        inner.smart_guard.active = false;
                        fire_action = Some((
                            act,
                            force,
                            "تحقق شرط خمول الجهاز التلقائي".to_string(),
                        ));
                    }
                } else if inner.smart_guard.kind == "cpu_quiet" {
                    if cpu_percent <= inner.smart_guard.threshold_percent {
                        inner.smart_guard.accumulated_seconds = inner
                            .smart_guard
                            .accumulated_seconds
                            .saturating_add(dt_secs);
                        if inner.smart_guard.accumulated_seconds >= inner.smart_guard.target_seconds
                        {
                            let act = inner.smart_guard.action.clone();
                            let force = inner.smart_guard.force;
                            inner.smart_guard.active = false;
                            fire_action = Some((
                                act,
                                force,
                                format!(
                                    "هدوء المعالج تحت {}% للمدة المحددة",
                                    inner.smart_guard.threshold_percent
                                ),
                            ));
                        }
                    } else {
                        inner.smart_guard.accumulated_seconds = 0;
                    }
                }
            }
        }

        if let Some((action, force, reason)) = fire_action {
            let secs = if action == "shutdown" || action == "restart" {
                30
            } else {
                0
            };
            let _ = self.schedule(&action, secs, force, &reason, true);
        }
    }

    pub fn set_awake_mode(&self, enabled: bool) -> bool {
        self.awake_enabled.store(enabled, Ordering::SeqCst);
        if let Some(tx) = &self.awake_tx {
            let _ = tx.send(enabled);
        }
        if let Ok(mut inner) = self.inner.lock() {
            let note = if enabled {
                "تفعيل وضع اليقظة (منع السكون وإطفاء الشاشة)"
            } else {
                "إيقاف وضع اليقظة"
            };
            Self::record_history_locked(&mut inner, "awake", "awake", 0, note, "jisr");
            Self::save_locked(&self.state_path, &inner);
        }
        enabled
    }

    pub fn is_awake_mode(&self) -> bool {
        self.awake_enabled.load(Ordering::SeqCst)
    }

    pub fn schedule_smart_guard(
        &self,
        kind: &str,
        action: &str,
        threshold_percent: u32,
        target_seconds: u64,
        force: bool,
    ) -> Result<PowerStatus, String> {
        if !matches!(kind, "idle" | "cpu_quiet") {
            return Err("نوع الحارس الذكي غير مدعوم.".to_string());
        }
        if !matches!(action, "shutdown" | "restart" | "sleep" | "hibernate" | "lock") {
            return Err("إجراء الطاقة غير مدعوم.".to_string());
        }
        let clamped_secs = target_seconds.clamp(10, 86_400);
        let clamped_pct = threshold_percent.clamp(1, 95);

        if let Ok(mut inner) = self.inner.lock() {
            inner.smart_guard = SmartGuardState {
                active: true,
                kind: kind.to_string(),
                action: action.to_string(),
                action_ar: action_label_ar(action).to_string(),
                threshold_percent: clamped_pct,
                target_seconds: clamped_secs,
                accumulated_seconds: 0,
                force,
                started_at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            };
            let note = if kind == "idle" {
                format!("حارس الخمول لمدة {clamped_secs} ثانية")
            } else {
                format!("حارس هدوء المعالج (<{clamped_pct}% لمدة {clamped_secs}ث)")
            };
            Self::record_history_locked(
                &mut inner,
                "smart_guard",
                action,
                clamped_secs,
                &note,
                "jisr",
            );
            Self::save_locked(&self.state_path, &inner);
        }
        Ok(self.get_status())
    }

    pub fn cancel_smart_guard(&self) -> PowerStatus {
        if let Ok(mut inner) = self.inner.lock() {
            if inner.smart_guard.active {
                let act = inner.smart_guard.action.clone();
                inner.smart_guard.active = false;
                Self::record_history_locked(
                    &mut inner,
                    "cancelled",
                    &act,
                    0,
                    "تم إيقاف الحارس الذكي المشروط",
                    "jisr",
                );
                Self::save_locked(&self.state_path, &inner);
            }
        }
        self.get_status()
    }

    pub fn adjust_active_timer(&self, delta_seconds: i64) -> Result<PowerStatus, String> {
        let current = self.get_status();
        if !current.timer.base.active || current.timer.remaining_seconds == 0 {
            return Err("لا يوجد مؤقت نشط حاليًا لتعديل مدته.".to_string());
        }
        let next_secs = ((current.timer.remaining_seconds as i128) + (delta_seconds as i128))
            .clamp(15, 31_536_000) as u64;
        let action = current.timer.base.action.clone();
        let force = current.timer.base.force;
        let comment = current.timer.base.comment.clone();
        self.schedule(&action, next_secs, force, &comment, true)
    }

    fn save_locked(path: &Path, inner: &InnerState) {
        let payload = PersistedState {
            timer: inner.timer.clone(),
            history: inner.history.iter().take(50).cloned().collect(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&payload) {
            let _ = atomic_write_file(path, text.as_bytes());
        }
    }

    fn record_history_locked(
        inner: &mut InnerState,
        event: &str,
        action: &str,
        duration_seconds: u64,
        note: &str,
        source: &str,
    ) {
        inner.history.insert(
            0,
            HistoryEntry {
                timestamp: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
                event: event.to_string(),
                action: action.to_string(),
                action_ar: action_label_ar(action).to_string(),
                duration_seconds,
                note: note.to_string(),
                source: source.to_string(),
            },
        );
        inner.history.truncate(50);
    }

    pub fn record_screen_off_event(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            Self::record_history_locked(
                &mut inner,
                "executed",
                "screen_off",
                0,
                "إطفاء الشاشة عن بُعد",
                "jisr",
            );
            Self::save_locked(&self.state_path, &inner);
        }
    }

    fn probe_latest_event_locked(&self, inner: &mut InnerState) -> Option<WindowsEventInfo> {
        if !self.enable_event_probe {
            return None;
        }
        if let Some((at, ref cached)) = inner.event_cache {
            if at.elapsed() < StdDuration::from_secs(5) {
                return cached.clone();
            }
        }
        let args = vec![
            "qe".to_string(),
            "System".to_string(),
            "/q:*[System[(EventID=1074 or EventID=1075)]]".to_string(),
            "/c:1".to_string(),
            "/rd:true".to_string(),
            "/f:text".to_string(),
        ];
        let (code, out) = self.runner.run("wevtutil", &args);
        let parsed = if code == 0 {
            parse_wevtutil_latest(&out)
        } else {
            None
        };
        inner.event_cache = Some((Instant::now(), parsed.clone()));
        parsed
    }

    pub fn get_status(&self) -> PowerStatus {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = Local::now().naive_local();
        let mut remaining: u64 = 0;
        let mut external_info: Option<ExternalShutdownInfo> = None;

        if inner.timer.active && !inner.timer.target_at.is_empty() {
            if let Ok(target_dt) =
                NaiveDateTime::parse_from_str(&inner.timer.target_at, "%Y-%m-%dT%H:%M:%S")
            {
                let diff = (target_dt - now).num_seconds();
                if diff <= 0 {
                    inner.timer.active = false;
                    Self::save_locked(&self.state_path, &inner);
                } else {
                    remaining = diff as u64;
                }
            } else {
                inner.timer.active = false;
            }
        }

        if let Some(ev) = self.probe_latest_event_locked(&mut inner) {
            if ev.event_id == 1075 {
                if inner.timer.active
                    && (inner.timer.action == "shutdown" || inner.timer.action == "restart")
                {
                    if let Ok(started_dt) =
                        NaiveDateTime::parse_from_str(&inner.timer.started_at, "%Y-%m-%dT%H:%M:%S")
                    {
                        if ev.timestamp > started_dt + Duration::seconds(2) {
                            let act = inner.timer.action.clone();
                            inner.timer.active = false;
                            remaining = 0;
                            Self::record_history_locked(
                                &mut inner,
                                "external_abort",
                                &act,
                                0,
                                "تم الإلغاء من خارج التطبيق (Windows Event 1075)",
                                "external",
                            );
                            Self::save_locked(&self.state_path, &inner);
                        }
                    }
                }
            } else if ev.event_id == 1074 {
                let mut from_jisr = false;
                if let Ok(started_dt) =
                    NaiveDateTime::parse_from_str(&inner.timer.started_at, "%Y-%m-%dT%H:%M:%S")
                {
                    if (ev.timestamp - started_dt).num_seconds().abs() <= 5 {
                        from_jisr = true;
                    }
                }
                if !from_jisr && (now - ev.timestamp) < Duration::hours(12) {
                    external_info = Some(ExternalShutdownInfo {
                        detected: true,
                        event_time: ev.timestamp.format("%Y-%m-%dT%H:%M:%S").to_string(),
                        shutdown_type: ev.shutdown_type,
                    });
                }
            }
        }

        let timer_view = TimerView {
            action_ar: action_label_ar(&inner.timer.action).to_string(),
            base: inner.timer.clone(),
            remaining_seconds: remaining,
        };

        PowerStatus {
            timer: timer_view,
            smart_guard: inner.smart_guard.clone(),
            awake_mode: self.is_awake_mode(),
            external_shutdown: external_info,
            history: inner.history.iter().take(25).cloned().collect(),
        }
    }

    pub fn schedule(
        &self,
        action: &str,
        seconds: u64,
        force: bool,
        comment: &str,
        replace_existing: bool,
    ) -> Result<PowerStatus, String> {
        if !matches!(action, "shutdown" | "restart" | "sleep" | "hibernate" | "lock") {
            return Err(format!("Unsupported action: {action}"));
        }
        if seconds > 31_536_000 {
            return Err("Duration must be <= 31,536,000 seconds.".to_string());
        }

        let preview = build_command_preview(action, seconds, force, comment)?;
        let gen_id = self.soft_generation.fetch_add(1, Ordering::SeqCst) + 1;

        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if action == "shutdown" || action == "restart" {
                let flag = if action == "shutdown" { "/s" } else { "/r" };
                let mut args = vec![flag.to_string(), "/t".to_string(), seconds.to_string()];
                if force {
                    args.push("/f".to_string());
                }
                let trimmed = comment.trim();
                if !trimmed.is_empty() {
                    let safe: String = trimmed.chars().take(120).collect();
                    args.push("/c".to_string());
                    args.push(safe);
                }

                let (mut code, mut out) = self.runner.run("shutdown", &args);
                if code == 1190 && replace_existing {
                    let _ = self.runner.run("shutdown", &["/a".to_string()]);
                    let retry = self.runner.run("shutdown", &args);
                    code = retry.0;
                    out = retry.1;
                }
                if code != 0 {
                    return Err(if out.is_empty() {
                        format!("فشل تنفيذ shutdown.exe برمز خطأ {code}")
                    } else {
                        out
                    });
                }
                inner.event_cache = None;
                if seconds == 0 {
                    inner.timer.active = false;
                    Self::record_history_locked(
                        &mut inner,
                        "executed",
                        action,
                        0,
                        "تنفيذ فوري مؤكد",
                        "jisr",
                    );
                    Self::save_locked(&self.state_path, &inner);
                    drop(inner);
                    return Ok(self.get_status());
                }
            } else if seconds == 0 {
                drop(inner);
                if let Err(err) = self.soft_executor.execute(action) {
                    if let Ok(mut guard) = self.inner.lock() {
                        Self::record_history_locked(
                            &mut guard,
                            "failed",
                            action,
                            0,
                            &err,
                            "jisr",
                        );
                        Self::save_locked(&self.state_path, &guard);
                    }
                    return Err(err);
                }
                if let Ok(mut guard) = self.inner.lock() {
                    guard.timer.active = false;
                    Self::record_history_locked(
                        &mut guard,
                        "executed",
                        action,
                        0,
                        "تنفيذ فوري مؤكد",
                        "jisr",
                    );
                    Self::save_locked(&self.state_path, &guard);
                }
                return Ok(self.get_status());
            } else {
                let gen_ref = Arc::clone(&self.soft_generation);
                let inner_ref = Arc::clone(&self.inner);
                let exec_ref = Arc::clone(&self.soft_executor);
                let path_clone = self.state_path.clone();
                let act_owned = action.to_string();
                std::thread::spawn(move || {
                    let mut left = seconds;
                    while left > 0 {
                        let step = left.min(1);
                        std::thread::sleep(StdDuration::from_secs(step));
                        if gen_ref.load(Ordering::SeqCst) != gen_id {
                            return;
                        }
                        left -= step;
                    }
                    if gen_ref.load(Ordering::SeqCst) != gen_id {
                        return;
                    }
                    let exec_res = exec_ref.execute(&act_owned);
                    if let Ok(mut guard) = inner_ref.lock() {
                        guard.timer.active = false;
                        match exec_res {
                            Ok(()) => Self::record_history_locked(
                                &mut guard,
                                "executed",
                                &act_owned,
                                seconds,
                                "تم التنفيذ التلقائي عند انتهاء المؤقت",
                                "jisr",
                            ),
                            Err(ref err) => Self::record_history_locked(
                                &mut guard,
                                "failed",
                                &act_owned,
                                seconds,
                                err,
                                "jisr",
                            ),
                        }
                        Self::save_locked(&path_clone, &guard);
                    }
                });
            }

            let now = Local::now().naive_local();
            let target = now + Duration::seconds(seconds as i64);
            inner.timer = TimerState {
                active: true,
                action: action.to_string(),
                duration_seconds: seconds.max(1),
                started_at: now.format("%Y-%m-%dT%H:%M:%S").to_string(),
                target_at: target.format("%Y-%m-%dT%H:%M:%S").to_string(),
                force,
                comment: comment.trim().to_string(),
                source: "jisr".to_string(),
                command_preview: preview,
            };
            let note = if comment.trim().is_empty() {
                format!("مجدول لمدة {seconds} ثانية")
            } else {
                comment.trim().to_string()
            };
            Self::record_history_locked(&mut inner, "scheduled", action, seconds, &note, "jisr");
            Self::save_locked(&self.state_path, &inner);
        }

        Ok(self.get_status())
    }

    pub fn abort(&self) -> Result<PowerStatus, String> {
        self.soft_generation.fetch_add(1, Ordering::SeqCst);
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let prev_action = if inner.timer.active {
                inner.timer.action.clone()
            } else {
                "shutdown".to_string()
            };
            let was_active = inner.timer.active || inner.smart_guard.active;
            inner.smart_guard.active = false;
            let (code, out) = self.runner.run("shutdown", &["/a".to_string()]);
            inner.event_cache = None;
            inner.timer.active = false;

            if code != 0 && code != 1116 && !was_active {
                return Err(if out.is_empty() {
                    format!("shutdown /a failed with code {code}")
                } else {
                    out
                });
            }

            let note = if was_active || code == 0 {
                "تم إلغاء المؤقت المجدول بنجاح"
            } else {
                "لا يوجد إيقاف تشغيل نشط"
            };
            Self::record_history_locked(&mut inner, "cancelled", &prev_action, 0, note, "jisr");
            Self::save_locked(&self.state_path, &inner);
        }

        Ok(self.get_status())
    }

    pub fn get_clipboard_text(&self) -> Result<String, String> {
        if self.enable_event_probe {
            let text = get_clipboard_text()?;
            if contains_sensitive_secret(&text) {
                return Err("تم حجب قراءة الحافظة لاحتوائها على مفتاح سري أو رمز توثيق.".to_string());
            }
            Ok(text)
        } else {
            let guard = self
                .clipboard_ram
                .lock()
                .map_err(|_| "Clipboard lock poisoned".to_string())?;
            Ok(guard
                .items
                .front()
                .map(|i| i.text.clone())
                .unwrap_or_default())
        }
    }

    pub fn set_clipboard_text(&self, text: &str) -> Result<(), String> {
        let limited: String = text.chars().take(MAX_CLIPBOARD_CHARS).collect();
        if self.enable_event_probe {
            set_clipboard_text(&limited)?;
        }
        if !limited.trim().is_empty() && !contains_sensitive_secret(&limited) {
            let _ = self.push_clipboard_ram_item(&limited, "tablet", true);
        }
        Ok(())
    }

    fn compute_power_nonce_tag(&self, caller_id: &str, action: &str, nonce: &str) -> [u8; 32] {
        let mut mac =
            HmacSha256::new_from_slice(&self.power_hmac_key).expect("32-byte HMAC key");
        mac.update(caller_id.as_bytes());
        mac.update(b":");
        mac.update(action.as_bytes());
        mac.update(b":");
        mac.update(nonce.as_bytes());
        let out = mac.finalize().into_bytes();
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&out);
        arr
    }

    pub fn issue_power_nonce(&self, caller_id: &str, action: &str) -> Result<(String, u64), String> {
        let act = action.trim().to_ascii_lowercase();
        if !matches!(
            act.as_str(),
            "shutdown" | "restart" | "sleep" | "hibernate" | "lock"
        ) {
            return Err(format!("إجراء الطاقة غير مدعوم: {action}"));
        }
        let nonce = random_hex_128();
        let hmac_tag = self.compute_power_nonce_tag(caller_id, &act, &nonce);
        let expires_at = Instant::now() + StdDuration::from_secs(POWER_CONFIRM_TTL_SECS);

        if let Ok(mut guard) = self.power_nonces.lock() {
            let now = Instant::now();
            guard.retain(|p| !p.used && now <= p.expires_at);
            if guard.len() >= MAX_POWER_CONFIRM_NONCES {
                let excess = (guard.len() + 1) - MAX_POWER_CONFIRM_NONCES;
                guard.drain(0..excess);
            }
            guard.push(PendingPowerNonce {
                nonce: nonce.clone(),
                hmac_tag,
                caller_id: caller_id.to_string(),
                action: act,
                expires_at,
                used: false,
            });
        }
        Ok((nonce, POWER_CONFIRM_TTL_SECS))
    }

    pub fn consume_power_nonce(
        &self,
        caller_id: &str,
        action: &str,
        nonce: &str,
    ) -> Result<(), String> {
        let trimmed = nonce.trim();
        if trimmed.is_empty() {
            return Err("يتطلب تنفيذ أمر الطاقة رمز تأكيد (confirm_nonce).".to_string());
        }
        let act = action.trim().to_ascii_lowercase();
        let expected_tag = self.compute_power_nonce_tag(caller_id, &act, trimmed);

        let mut guard = self
            .power_nonces
            .lock()
            .map_err(|_| "Power nonce lock poisoned".to_string())?;
        let now = Instant::now();
        guard.retain(|p| !p.used && now <= p.expires_at);

        let mut found_idx: Option<usize> = None;
        for (idx, item) in guard.iter().enumerate() {
            let nonce_ok = ct_eq_str(&item.nonce, trimmed);
            let caller_ok = ct_eq_str(&item.caller_id, caller_id);
            let action_ok = ct_eq_str(&item.action, &act);
            let tag_ok = bool::from(item.hmac_tag.ct_eq(&expected_tag));
            if nonce_ok && caller_ok && action_ok && tag_ok && !item.used && now <= item.expires_at
            {
                found_idx = Some(idx);
                break;
            }
        }

        if let Some(idx) = found_idx {
            guard.remove(idx);
            Ok(())
        } else {
            Err("رمز تأكيد الطاقة غير صالح أو منتهي الصلاحية أو مُستخدم مسبقًا.".to_string())
        }
    }

    pub fn clear_power_nonces(&self) {
        if let Ok(mut guard) = self.power_nonces.lock() {
            guard.clear();
        }
    }

    #[doc(hidden)]
    pub fn force_expire_power_nonces_for_test(&self) {
        if let Ok(mut guard) = self.power_nonces.lock() {
            let past = Instant::now()
                .checked_sub(StdDuration::from_secs(1))
                .unwrap_or_else(Instant::now);
            for item in guard.iter_mut() {
                item.expires_at = past;
            }
            std::thread::sleep(StdDuration::from_millis(2));
        }
    }

    fn privacy_state_locked(state: &mut ClipboardRamState) -> (bool, u64) {
        if let Some(until) = state.privacy_pause_until {
            let now = Instant::now();
            if until > now {
                return (true, (until - now).as_secs().max(1));
            }
            state.privacy_pause_until = None;
        }
        (false, 0)
    }

    fn snapshot_from_locked(state: &mut ClipboardRamState) -> ClipboardSyncSnapshot {
        let (paused, rem) = Self::privacy_state_locked(state);
        ClipboardSyncSnapshot {
            items: state.items.iter().cloned().collect(),
            privacy_paused: paused,
            privacy_pause_remaining_secs: rem,
            blocked_secrets_count: state.blocked_secrets_count,
        }
    }

    pub fn is_clipboard_privacy_paused(&self) -> (bool, u64) {
        if let Ok(mut guard) = self.clipboard_ram.lock() {
            return Self::privacy_state_locked(&mut guard);
        }
        (false, 0)
    }

    pub fn set_clipboard_privacy_pause(
        &self,
        paused: bool,
        duration_secs: Option<u64>,
    ) -> ClipboardSyncSnapshot {
        let mut guard = self
            .clipboard_ram
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if paused {
            let secs = duration_secs
                .unwrap_or(DEFAULT_PRIVACY_PAUSE_SECS)
                .clamp(10, 3600);
            guard.privacy_pause_until = Some(Instant::now() + StdDuration::from_secs(secs));
        } else {
            guard.privacy_pause_until = None;
        }
        let snap = Self::snapshot_from_locked(&mut guard);
        drop(guard);
        let _ = self.clipboard_tx.send(ClipboardWsEvent::PrivacyState {
            privacy_paused: snap.privacy_paused,
            privacy_pause_remaining_secs: snap.privacy_pause_remaining_secs,
        });
        snap
    }

    pub fn clipboard_snapshot(&self) -> ClipboardSyncSnapshot {
        let mut guard = self
            .clipboard_ram
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        Self::snapshot_from_locked(&mut guard)
    }

    pub fn clear_clipboard_history(&self) {
        if let Ok(mut guard) = self.clipboard_ram.lock() {
            guard.items.clear();
            guard.last_seen_digest.clear();
        }
        let _ = self.clipboard_tx.send(ClipboardWsEvent::Cleared);
    }

    pub fn handle_panic_lock(&self) {
        self.clear_clipboard_history();
        self.clear_power_nonces();
    }

    pub fn subscribe_clipboard(&self) -> broadcast::Receiver<ClipboardWsEvent> {
        self.clipboard_tx.subscribe()
    }

    fn push_clipboard_ram_item(
        &self,
        clean_text: &str,
        source: &str,
        broadcast_event: bool,
    ) -> ClipboardHistoryItem {
        let digest = sha256_hex(clean_text);
        let mut guard = self
            .clipboard_ram
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (paused, rem) = Self::privacy_state_locked(&mut guard);
        guard.last_seen_digest = digest;
        guard.items.retain(|existing| existing.text != clean_text);
        let item = ClipboardHistoryItem {
            id: guard.next_id,
            text: clean_text.to_string(),
            source: source.to_string(),
            timestamp: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        };
        guard.next_id += 1;
        guard.items.push_front(item.clone());
        while guard.items.len() > MAX_CLIPBOARD_HISTORY {
            guard.items.pop_back();
        }
        drop(guard);
        if broadcast_event {
            let _ = self.clipboard_tx.send(ClipboardWsEvent::Clipped {
                item: item.clone(),
                privacy_paused: paused,
                privacy_pause_remaining_secs: rem,
            });
        }
        item
    }

    pub fn ingest_pc_clipboard_sample(&self, raw: &str) -> ClipboardIngestOutcome {
        let limited: String = raw.chars().take(MAX_CLIPBOARD_CHARS).collect();
        let trimmed = limited.trim();
        if trimmed.is_empty() {
            return ClipboardIngestOutcome::Empty;
        }
        let digest = sha256_hex(trimmed);

        {
            let mut guard = self
                .clipboard_ram
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let (paused, _) = Self::privacy_state_locked(&mut guard);
            if paused {
                guard.last_seen_digest = digest;
                return ClipboardIngestOutcome::Paused;
            }
            if guard.last_seen_digest == digest {
                return ClipboardIngestOutcome::Duplicate;
            }
            if contains_sensitive_secret(trimmed) {
                guard.last_seen_digest = digest;
                guard.blocked_secrets_count += 1;
                return ClipboardIngestOutcome::BlockedSecret;
            }
        }

        let item = self.push_clipboard_ram_item(trimmed, "pc", true);
        ClipboardIngestOutcome::Pushed(item.text)
    }

    pub fn poll_os_clipboard_once(&self) -> ClipboardIngestOutcome {
        if !self.enable_event_probe {
            return ClipboardIngestOutcome::Empty;
        }
        if self.is_clipboard_privacy_paused().0 {
            return ClipboardIngestOutcome::Paused;
        }
        match get_clipboard_text() {
            Ok(text) => self.ingest_pc_clipboard_sample(&text),
            Err(_) => ClipboardIngestOutcome::Empty,
        }
    }

    pub fn handle_share_drop(
        &self,
        raw_input: &str,
        open_if_url: bool,
    ) -> Result<ShareDropOutcome, String> {
        let (validated, is_url) = validate_share_drop_payload(raw_input)?;
        if self.enable_event_probe {
            set_clipboard_text(&validated)?;
        }
        let mut opened = false;
        if is_url && open_if_url && self.enable_event_probe {
            open_url_on_pc(&validated)?;
            opened = true;
        }
        let item = if contains_sensitive_secret(&validated) {
            None
        } else {
            Some(self.push_clipboard_ram_item(&validated, "share_drop", true))
        };
        Ok(ShareDropOutcome {
            kind: if is_url {
                "url".to_string()
            } else {
                "text".to_string()
            },
            content: validated,
            opened_on_pc: opened,
            item,
        })
    }

    pub fn open_url_on_pc(&self, url: &str) -> Result<String, String> {
        open_url_on_pc(url)
    }

    pub fn get_scratchpad(&self) -> Result<ScratchpadData, String> {
        let _guard = self
            .scratchpad_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !self.scratchpad_path.is_file() {
            return Ok(ScratchpadData {
                content: String::new(),
                updated_at: String::new(),
                bytes: 0,
            });
        }
        let content = fs::read_to_string(&self.scratchpad_path)
            .map_err(|e| format!("تعذر قراءة المفكرة: {e}"))?;
        let bytes = content.len();
        let updated_at = fs::metadata(&self.scratchpad_path)
            .and_then(|m| m.modified())
            .map(|st| {
                let dt: DateTime<Utc> = st.into();
                dt.to_rfc3339_opts(SecondsFormat::Secs, true)
            })
            .unwrap_or_default();
        Ok(ScratchpadData {
            content,
            updated_at,
            bytes,
        })
    }

    pub fn save_scratchpad(&self, content: &str) -> Result<ScratchpadData, String> {
        let _guard = self
            .scratchpad_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let bytes = content.len();
        if bytes > MAX_SCRATCHPAD_BYTES {
            return Err("حجم المفكرة يتجاوز الحد الأقصى (256 كيلوبايت).".to_string());
        }
        atomic_write_file(&self.scratchpad_path, content.as_bytes())?;
        let updated_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        Ok(ScratchpadData {
            content: content.to_string(),
            updated_at,
            bytes,
        })
    }
}
