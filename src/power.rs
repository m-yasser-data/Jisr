//! Production Win32 power automation, smart CPU/Idle guards, Awake keeper, virtual trackpad, keyboard & clipboard.

use crate::config::atomic_write_file;
use chrono::{Duration, Local, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::net::UdpSocket;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration as StdDuration, Instant};

use windows_sys::Win32::Foundation::{FILETIME, HANDLE, POINT};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Power::{
    GetSystemPowerStatus, SetSuspendState, SetThreadExecutionState, ES_CONTINUOUS,
    ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SYSTEM_POWER_STATUS,
};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Threading::GetSystemTimes;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, mouse_event, GetLastInputInfo, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, LASTINPUTINFO, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, VK_BACK,
    VK_DOWN, VK_ESCAPE, VK_F4, VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
    VK_MEDIA_PREV_TRACK, VK_MENU, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_DOWN,
    VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, SendNotifyMessageW, SetCursorPos, HWND_BROADCAST, WM_SYSCOMMAND,
};

#[link(name = "user32")]
extern "system" {
    fn MessageBeep(utype: u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalFree(hmem: HANDLE) -> HANDLE;
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SC_MONITORPOWER: usize = 0xF170;
const CF_UNICODETEXT: u32 = 13;

pub trait CommandRunner: Send + Sync {
    fn run(&self, program: &str, args: &[String]) -> (i32, String);
}

pub trait SoftExecutor: Send + Sync {
    fn execute(&self, action: &str);
}

pub trait RemoteExecutor: Send + Sync {
    fn execute(&self, command: &str);
    fn move_cursor(&self, dx: i32, dy: i32) {
        let _ = (dx, dy);
    }
    fn mouse_click(&self, button: &str) {
        let _ = button;
    }
    fn mouse_scroll(&self, delta: i32) {
        let _ = delta;
    }
    fn type_text(&self, text: &str) {
        let _ = text;
    }
    fn send_hotkey(&self, hotkey: &str) {
        let _ = hotkey;
    }
}

pub struct SystemRunner;
impl CommandRunner for SystemRunner {
    fn run(&self, program: &str, args: &[String]) -> (i32, String) {
        match Command::new(program)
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

pub struct Win32SoftExecutor;
impl SoftExecutor for Win32SoftExecutor {
    fn execute(&self, action: &str) {
        unsafe {
            match action {
                "sleep" => {
                    SetSuspendState(0, 0, 0);
                }
                "hibernate" => {
                    SetSuspendState(1, 0, 0);
                }
                "lock" => {
                    LockWorkStation();
                }
                _ => {}
            }
        }
    }
}

pub struct Win32RemoteExecutor;
impl RemoteExecutor for Win32RemoteExecutor {
    fn execute(&self, command: &str) {
        unsafe {
            match command {
                "screen_off" => {
                    let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER, 2);
                    return;
                }
                "ping_sound" => {
                    MessageBeep(0x0000_0040);
                    return;
                }
                _ => {}
            }
            let vk = match command {
                "volume_mute" => Some(VK_VOLUME_MUTE as u8),
                "volume_down" => Some(VK_VOLUME_DOWN as u8),
                "volume_up" => Some(VK_VOLUME_UP as u8),
                "media_next" => Some(VK_MEDIA_NEXT_TRACK as u8),
                "media_prev" => Some(VK_MEDIA_PREV_TRACK as u8),
                "media_play_pause" => Some(VK_MEDIA_PLAY_PAUSE as u8),
                _ => None,
            };
            if let Some(code) = vk {
                keybd_event(code, 0, 0, 0);
                keybd_event(code, 0, KEYEVENTF_KEYUP, 0);
            }
        }
    }

    fn move_cursor(&self, dx: i32, dy: i32) {
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) != 0 {
                let nx = pt.x.saturating_add(dx.clamp(-1200, 1200));
                let ny = pt.y.saturating_add(dy.clamp(-1200, 1200));
                SetCursorPos(nx, ny);
            }
        }
    }

    fn mouse_click(&self, button: &str) {
        unsafe {
            match button {
                "right" => {
                    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
                    mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
                }
                "double" => {
                    for _ in 0..2 {
                        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                    }
                }
                _ => {
                    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                }
            }
        }
    }

    fn mouse_scroll(&self, delta: i32) {
        unsafe {
            let clamped = delta.clamp(-1200, 1200);
            mouse_event(MOUSEEVENTF_WHEEL, 0, 0, clamped, 0);
        }
    }

    fn type_text(&self, text: &str) {
        let utf16: Vec<u16> = text.chars().take(512).collect::<String>().encode_utf16().collect();
        if utf16.is_empty() {
            return;
        }
        let mut inputs: Vec<INPUT> = Vec::with_capacity(utf16.len() * 2);
        for unit in utf16 {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }
        unsafe {
            let _ = SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }

    fn send_hotkey(&self, hotkey: &str) {
        unsafe {
            let tap = |vk: u16| {
                keybd_event(vk as u8, 0, 0, 0);
                keybd_event(vk as u8, 0, KEYEVENTF_KEYUP, 0);
            };
            match hotkey {
                "space" => tap(VK_SPACE),
                "enter" => tap(VK_RETURN),
                "escape" => tap(VK_ESCAPE),
                "backspace" => tap(VK_BACK),
                "tab" => tap(VK_TAB),
                "up" => tap(VK_UP),
                "down" => tap(VK_DOWN),
                "left" => tap(VK_LEFT),
                "right" => tap(VK_RIGHT),
                "fullscreen_f" => tap(0x46), // 'F' key for video players
                "win_d" => {
                    keybd_event(VK_LWIN as u8, 0, 0, 0);
                    tap(0x44); // 'D'
                    keybd_event(VK_LWIN as u8, 0, KEYEVENTF_KEYUP, 0);
                }
                "alt_f4" => {
                    keybd_event(VK_MENU as u8, 0, 0, 0);
                    tap(VK_F4);
                    keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
                }
                _ => {}
            }
        }
    }
}

pub fn get_clipboard_text() -> Result<String, String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("تعذر فتح الحافظة حاليًا.".to_string());
        }
        let result = (|| {
            let hdata: HANDLE = GetClipboardData(CF_UNICODETEXT);
            if hdata.is_null() {
                return Ok(String::new());
            }
            let max_units = (GlobalSize(hdata) / std::mem::size_of::<u16>()).min(16_384);
            if max_units == 0 {
                return Ok(String::new());
            }
            let ptr = GlobalLock(hdata) as *const u16;
            if ptr.is_null() {
                return Ok(String::new());
            }
            let mut len = 0usize;
            while len < max_units && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hdata);
            Ok(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    let limited: String = text.chars().take(16_384).collect();
    let wide: Vec<u16> = limited.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("تعذر فتح الحافظة للكتابة.".to_string());
        }
        let _ = EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            let _ = CloseClipboard();
            return Err("فشل حجز ذاكرة الحافظة.".to_string());
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return Err("فشل قفل ذاكرة الحافظة.".to_string());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        let _ = GlobalUnlock(hmem);
        if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return Err("فشل تعيين نص الحافظة.".to_string());
        }
        let _ = CloseClipboard();
        Ok(())
    }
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
    if let Some(browser) = crate::pdf_report::find_chromium_binary() {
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

pub fn remote_label_ar(command: &str) -> Option<&'static str> {
    match command {
        "volume_up" => Some("رفع الصوت"),
        "volume_down" => Some("خفض الصوت"),
        "volume_mute" => Some("كتم الصوت"),
        "media_play_pause" => Some("تشغيل / إيقاف مؤقت"),
        "media_next" => Some("المقطع التالي"),
        "media_prev" => Some("المقطع السابق"),
        "screen_off" => Some("إطفاء الشاشة"),
        "ping_sound" => Some("تنبيه صوتي للجهاز"),
        _ => None,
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

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

struct CpuTracker {
    prev_idle: u64,
    prev_total: u64,
    last_percent: u32,
}

impl CpuTracker {
    fn new() -> Self {
        let (idle, total) = Self::read_times();
        Self {
            prev_idle: idle,
            prev_total: total,
            last_percent: 0,
        }
    }

    fn read_times() -> (u64, u64) {
        unsafe {
            let mut idle: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                let i = filetime_to_u64(idle);
                let k = filetime_to_u64(kernel);
                let u = filetime_to_u64(user);
                return (i, k.saturating_add(u));
            }
        }
        (0, 0)
    }

    fn sample(&mut self) -> u32 {
        let (idle, total) = Self::read_times();
        let d_total = total.saturating_sub(self.prev_total);
        let d_idle = idle.saturating_sub(self.prev_idle);
        if d_total > 0 {
            self.prev_idle = idle;
            self.prev_total = total;
            let busy = d_total.saturating_sub(d_idle);
            self.last_percent = ((busy * 100) / d_total).min(100) as u32;
        }
        self.last_percent
    }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Telemetry {
    pub hostname: String,
    pub lan_ip: String,
    pub cpu_percent: u32,
    pub ram_percent: u32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub uptime_seconds: u64,
    pub idle_seconds: u64,
    pub battery_percent: Option<u8>,
    pub on_ac: Option<bool>,
    pub cpu_history: Vec<u32>,
    pub ram_history: Vec<u32>,
    pub now_iso: String,
}

pub fn get_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("10.255.255.255:1").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

pub fn get_system_telemetry() -> Telemetry {
    read_raw_telemetry(0, Vec::new(), Vec::new())
}

fn read_raw_telemetry(cpu_percent: u32, cpu_history: Vec<u32>, ram_history: Vec<u32>) -> Telemetry {
    let mut ram_percent = 0u32;
    let mut ram_used_gb = 0.0f64;
    let mut ram_total_gb = 0.0f64;

    unsafe {
        let mut mem: MEMORYSTATUSEX = std::mem::zeroed();
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut mem) != 0 {
            ram_percent = mem.dwMemoryLoad;
            let total = mem.ullTotalPhys as f64 / 1_073_741_824.0;
            let used =
                (mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys)) as f64 / 1_073_741_824.0;
            ram_total_gb = (total * 10.0).round() / 10.0;
            ram_used_gb = (used * 10.0).round() / 10.0;
        }
    }

    let uptime_seconds = unsafe { GetTickCount64() / 1000 };
    let idle_seconds = get_user_idle_seconds();

    let mut battery_percent: Option<u8> = None;
    let mut on_ac: Option<bool> = None;
    unsafe {
        let mut pwr: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut pwr) != 0 {
            on_ac = Some(pwr.ACLineStatus == 1);
            if pwr.BatteryLifePercent <= 100 && (pwr.BatteryFlag & 128) == 0 {
                battery_percent = Some(pwr.BatteryLifePercent);
            }
        }
    }

    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "DESKTOP".to_string());

    Telemetry {
        hostname,
        lan_ip: get_lan_ip(),
        cpu_percent,
        ram_percent,
        ram_used_gb,
        ram_total_gb,
        uptime_seconds,
        idle_seconds,
        battery_percent,
        on_ac,
        cpu_history,
        ram_history,
        now_iso: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SmartGuardState {
    pub active: bool,
    pub kind: String, // "idle" | "cpu_quiet"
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
            source: "miqat".to_string(),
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
    let dt = if let Ok(fixed) = chrono::DateTime::parse_from_rfc3339(&raw_date) {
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

pub fn default_state_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MiqatPowerGlass").join("state.json")
}

struct InnerState {
    timer: TimerState,
    smart_guard: SmartGuardState,
    history: Vec<HistoryEntry>,
    event_cache: Option<(Instant, Option<WindowsEventInfo>)>,
    cpu_tracker: CpuTracker,
    cpu_history: VecDeque<u32>,
    ram_history: VecDeque<u32>,
}

pub struct PowerManager {
    state_path: PathBuf,
    runner: Arc<dyn CommandRunner>,
    soft_executor: Arc<dyn SoftExecutor>,
    remote_executor: Arc<dyn RemoteExecutor>,
    enable_event_probe: bool,
    awake_enabled: Arc<AtomicBool>,
    awake_tx: Option<mpsc::Sender<bool>>,
    soft_generation: Arc<AtomicU64>,
    inner: Arc<Mutex<InnerState>>,
}

impl PowerManager {
    pub fn new(
        state_path: Option<PathBuf>,
        runner: Option<Arc<dyn CommandRunner>>,
        soft_executor: Option<Arc<dyn SoftExecutor>>,
        remote_executor: Option<Arc<dyn RemoteExecutor>>,
        enable_event_probe: bool,
    ) -> Arc<Self> {
        let path = state_path.unwrap_or_else(default_state_path);
        let persisted = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<PersistedState>(&s).ok())
            .unwrap_or_default();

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

        let pm = Arc::new(Self {
            state_path: path,
            runner: runner.unwrap_or_else(|| Arc::new(SystemRunner)),
            soft_executor: soft_executor.unwrap_or_else(|| Arc::new(Win32SoftExecutor)),
            remote_executor: remote_executor.unwrap_or_else(|| Arc::new(Win32RemoteExecutor)),
            enable_event_probe,
            awake_enabled: Arc::new(AtomicBool::new(false)),
            awake_tx,
            soft_generation: Arc::new(AtomicU64::new(0)),
            inner: Arc::new(Mutex::new(InnerState {
                timer: persisted.timer,
                smart_guard: SmartGuardState::default(),
                history: persisted.history.into_iter().take(50).collect(),
                event_cache: None,
                cpu_tracker: CpuTracker::new(),
                cpu_history: VecDeque::with_capacity(32),
                ram_history: VecDeque::with_capacity(32),
            })),
        });

        if enable_event_probe {
            let pm_weak = Arc::downgrade(&pm);
            std::thread::spawn(move || loop {
                std::thread::sleep(StdDuration::from_secs(2));
                let Some(mgr) = pm_weak.upgrade() else {
                    break;
                };
                mgr.background_tick(2);
            });
        }

        pm
    }

    fn background_tick(&self, dt_secs: u64) {
        let mut fire_action: Option<(String, bool, String)> = None;
        {
            let Ok(mut inner) = self.inner.lock() else {
                return;
            };
            let cpu = inner.cpu_tracker.sample();
            let raw_mem = read_raw_telemetry(cpu, Vec::new(), Vec::new());
            if inner.cpu_history.len() >= 30 {
                inner.cpu_history.pop_front();
            }
            inner.cpu_history.push_back(cpu);
            if inner.ram_history.len() >= 30 {
                inner.ram_history.pop_front();
            }
            inner.ram_history.push_back(raw_mem.ram_percent);

            if inner.smart_guard.active {
                if inner.smart_guard.kind == "idle" {
                    let idle = get_user_idle_seconds();
                    inner.smart_guard.accumulated_seconds = idle.min(inner.smart_guard.target_seconds);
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
                    if cpu <= inner.smart_guard.threshold_percent {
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
                                format!("هدوء المعالج تحت {}% للمدة المحددة", inner.smart_guard.threshold_percent),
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
                30 // 30-second grace warning so user can abort if needed
            } else {
                0
            };
            let _ = self.schedule(&action, secs, force, &reason, true);
        }
    }

    pub fn telemetry_snapshot(&self) -> Telemetry {
        if let Ok(mut inner) = self.inner.lock() {
            let cpu = if inner.cpu_history.is_empty() {
                inner.cpu_tracker.sample()
            } else {
                *inner.cpu_history.back().unwrap_or(&0)
            };
            let ch: Vec<u32> = inner.cpu_history.iter().copied().collect();
            let rh: Vec<u32> = inner.ram_history.iter().copied().collect();
            return read_raw_telemetry(cpu, ch, rh);
        }
        get_system_telemetry()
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
            Self::record_history_locked(&mut inner, "awake", "awake", 0, note, "miqat");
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
                format!("حارس الخمول لمدة {} ثانية", clamped_secs)
            } else {
                format!("حارس هدوء المعالج (<{}% لمدة {}ث)", clamped_pct, clamped_secs)
            };
            Self::record_history_locked(&mut inner, "smart_guard", action, clamped_secs, &note, "miqat");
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
                    "miqat",
                );
                Self::save_locked(&self.state_path, &inner);
            }
        }
        self.get_status()
    }

    /// Extend or shorten the currently active countdown timer on the fly (`+300`, `+900`, `-300`, etc.).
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

    fn save_locked(path: &PathBuf, inner: &InnerState) {
        let payload = PersistedState {
            timer: inner.timer.clone(),
            history: inner.history.iter().take(50).cloned().collect(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&payload) {
            atomic_write_file(path, text.as_bytes());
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
        let mut inner = self.inner.lock().unwrap();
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
                let mut from_miqat = false;
                if let Ok(started_dt) =
                    NaiveDateTime::parse_from_str(&inner.timer.started_at, "%Y-%m-%dT%H:%M:%S")
                {
                    if (ev.timestamp - started_dt).num_seconds().abs() <= 5 {
                        from_miqat = true;
                    }
                }
                if !from_miqat && (now - ev.timestamp) < Duration::hours(12) {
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
            let mut inner = self.inner.lock().unwrap();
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
                        format!("shutdown.exe failed with exit code {code}")
                    } else {
                        out
                    });
                }
                inner.event_cache = None;
            } else if seconds == 0 {
                Self::record_history_locked(&mut inner, "executed", action, 0, "تنفيذ فوري", "miqat");
                Self::save_locked(&self.state_path, &inner);
                drop(inner);
                self.soft_executor.execute(action);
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
                    {
                        if let Ok(mut guard) = inner_ref.lock() {
                            guard.timer.active = false;
                            Self::record_history_locked(
                                &mut guard,
                                "executed",
                                &act_owned,
                                seconds,
                                "تم التنفيذ التلقائي عند انتهاء المؤقت",
                                "miqat",
                            );
                            Self::save_locked(&path_clone, &guard);
                        }
                    }
                    exec_ref.execute(&act_owned);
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
                source: "miqat".to_string(),
                command_preview: preview,
            };
            let note = if comment.trim().is_empty() {
                format!("مجدول لمدة {seconds} ثانية")
            } else {
                comment.trim().to_string()
            };
            Self::record_history_locked(&mut inner, "scheduled", action, seconds, &note, "miqat");
            Self::save_locked(&self.state_path, &inner);
        }

        Ok(self.get_status())
    }

    pub fn abort(&self) -> Result<PowerStatus, String> {
        self.soft_generation.fetch_add(1, Ordering::SeqCst);
        {
            let mut inner = self.inner.lock().unwrap();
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
            Self::record_history_locked(&mut inner, "cancelled", &prev_action, 0, note, "miqat");
            Self::save_locked(&self.state_path, &inner);
        }

        Ok(self.get_status())
    }

    pub fn trigger_remote_command(&self, command: &str) -> Result<serde_json::Value, String> {
        let label = remote_label_ar(command)
            .ok_or_else(|| format!("Unsupported remote command: {command}"))?;
        self.remote_executor.execute(command);
        if command == "screen_off" {
            if let Ok(mut inner) = self.inner.lock() {
                Self::record_history_locked(
                    &mut inner,
                    "executed",
                    "screen_off",
                    0,
                    "إطفاء الشاشة عن بُعد",
                    "miqat",
                );
                Self::save_locked(&self.state_path, &inner);
            }
        }
        Ok(serde_json::json!({
            "ok": true,
            "command": command,
            "label_ar": label
        }))
    }

    pub fn handle_input_control(&self, kind: &str, payload: &serde_json::Value) -> Result<(), String> {
        match kind {
            "move" => {
                let dx = payload.get("dx").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let dy = payload.get("dy").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                self.remote_executor.move_cursor(dx, dy);
                Ok(())
            }
            "click" => {
                let btn = payload
                    .get("button")
                    .and_then(|v| v.as_str())
                    .unwrap_or("left");
                self.remote_executor.mouse_click(btn);
                Ok(())
            }
            "scroll" => {
                let delta = payload.get("delta").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                self.remote_executor.mouse_scroll(delta);
                Ok(())
            }
            "type" => {
                let text = payload.get("text").and_then(|v| v.as_str()).unwrap_or("");
                self.remote_executor.type_text(text);
                Ok(())
            }
            "hotkey" => {
                let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
                self.remote_executor.send_hotkey(key);
                Ok(())
            }
            _ => Err(format!("Unsupported input kind: {kind}")),
        }
    }
}
