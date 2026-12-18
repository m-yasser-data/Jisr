//! Win32 Virtual Trackpad, UTF-16 Unicode Keyboard, Hotkeys, Media & Binary WebSocket Input.

use serde_json::Value;
use std::sync::{Arc, Mutex};
use sysinfo::{Pid, ProcessesToUpdate, System};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, mouse_event, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, VK_BACK,
    VK_DOWN, VK_ESCAPE, VK_F4, VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
    VK_MEDIA_PREV_TRACK, VK_MENU, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_DOWN,
    VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SendNotifyMessageW,
    SetCursorPos, HWND_BROADCAST, WM_SYSCOMMAND,
};

#[link(name = "user32")]
extern "system" {
    fn MessageBeep(utype: u32) -> i32;
}

const SC_MONITORPOWER: usize = 0xF170;

// Virtual-key constants not re-exported by the minimal windows-sys import list above.
const VK_SHIFT_KEY: u16 = 0x10;
const VK_CONTROL_KEY: u16 = 0x11;
const VK_F11_KEY: u16 = 0x7A;
const VK_OEM_PLUS_KEY: u16 = 0xBB;
const VK_OEM_MINUS_KEY: u16 = 0xBD;

/// Whitelisted, shell-free Windows hotkeys exposed to remote input and the Stream Deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafeHotkey {
    Space,
    Enter,
    Escape,
    Backspace,
    Tab,
    Up,
    Down,
    Left,
    Right,
    FullscreenF,
    WinD,
    AltF4,
    WinShiftS,
    WinRight,
    WinLeft,
    AltTab,
    WinTab,
    CtrlWinRight,
    CtrlWinLeft,
    CtrlT,
    CtrlShiftT,
    F11,
    CtrlC,
    CtrlV,
    CtrlZ,
    CtrlF,
    CtrlZoomIn,
    CtrlZoomOut,
    CtrlShiftEsc,
}

impl SafeHotkey {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "space" => Some(Self::Space),
            "enter" => Some(Self::Enter),
            "escape" => Some(Self::Escape),
            "backspace" => Some(Self::Backspace),
            "tab" => Some(Self::Tab),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "fullscreen_f" => Some(Self::FullscreenF),
            "win_d" => Some(Self::WinD),
            "alt_f4" => Some(Self::AltF4),
            "win_shift_s" => Some(Self::WinShiftS),
            "win_right" => Some(Self::WinRight),
            "win_left" => Some(Self::WinLeft),
            "alt_tab" => Some(Self::AltTab),
            "win_tab" => Some(Self::WinTab),
            "ctrl_win_right" => Some(Self::CtrlWinRight),
            "ctrl_win_left" => Some(Self::CtrlWinLeft),
            "ctrl_t" => Some(Self::CtrlT),
            "ctrl_shift_t" => Some(Self::CtrlShiftT),
            "f11" => Some(Self::F11),
            "ctrl_c" => Some(Self::CtrlC),
            "ctrl_v" => Some(Self::CtrlV),
            "ctrl_z" => Some(Self::CtrlZ),
            "ctrl_f" => Some(Self::CtrlF),
            "ctrl_zoom_in" => Some(Self::CtrlZoomIn),
            "ctrl_zoom_out" => Some(Self::CtrlZoomOut),
            "ctrl_shift_esc" => Some(Self::CtrlShiftEsc),
            _ => None,
        }
    }

    fn keys(self) -> &'static [u16] {
        match self {
            Self::Space => &[VK_SPACE],
            Self::Enter => &[VK_RETURN],
            Self::Escape => &[VK_ESCAPE],
            Self::Backspace => &[VK_BACK],
            Self::Tab => &[VK_TAB],
            Self::Up => &[VK_UP],
            Self::Down => &[VK_DOWN],
            Self::Left => &[VK_LEFT],
            Self::Right => &[VK_RIGHT],
            Self::FullscreenF => &[0x46],
            Self::WinD => &[VK_LWIN, 0x44],
            Self::AltF4 => &[VK_MENU, VK_F4],
            Self::WinShiftS => &[VK_LWIN, VK_SHIFT_KEY, 0x53],
            Self::WinRight => &[VK_LWIN, VK_RIGHT],
            Self::WinLeft => &[VK_LWIN, VK_LEFT],
            Self::AltTab => &[VK_MENU, VK_TAB],
            Self::WinTab => &[VK_LWIN, VK_TAB],
            Self::CtrlWinRight => &[VK_CONTROL_KEY, VK_LWIN, VK_RIGHT],
            Self::CtrlWinLeft => &[VK_CONTROL_KEY, VK_LWIN, VK_LEFT],
            Self::CtrlT => &[VK_CONTROL_KEY, 0x54],
            Self::CtrlShiftT => &[VK_CONTROL_KEY, VK_SHIFT_KEY, 0x54],
            Self::F11 => &[VK_F11_KEY],
            Self::CtrlC => &[VK_CONTROL_KEY, 0x43],
            Self::CtrlV => &[VK_CONTROL_KEY, 0x56],
            Self::CtrlZ => &[VK_CONTROL_KEY, 0x5A],
            Self::CtrlF => &[VK_CONTROL_KEY, 0x46],
            Self::CtrlZoomIn => &[VK_CONTROL_KEY, VK_OEM_PLUS_KEY],
            Self::CtrlZoomOut => &[VK_CONTROL_KEY, VK_OEM_MINUS_KEY],
            Self::CtrlShiftEsc => &[VK_CONTROL_KEY, VK_SHIFT_KEY, VK_ESCAPE],
        }
    }
}

/// Whitelisted media/display remote commands (Enum-backed, no shell execution).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteCommand {
    VolumeUp,
    VolumeDown,
    VolumeMute,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    ScreenOff,
    PingSound,
}

impl RemoteCommand {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "volume_up" => Some(Self::VolumeUp),
            "volume_down" => Some(Self::VolumeDown),
            "volume_mute" => Some(Self::VolumeMute),
            "media_play_pause" => Some(Self::MediaPlayPause),
            "media_next" => Some(Self::MediaNext),
            "media_prev" => Some(Self::MediaPrev),
            "screen_off" => Some(Self::ScreenOff),
            "ping_sound" => Some(Self::PingSound),
            _ => None,
        }
    }

    pub fn label_ar(self) -> &'static str {
        match self {
            Self::VolumeUp => "رفع الصوت",
            Self::VolumeDown => "خفض الصوت",
            Self::VolumeMute => "كتم الصوت",
            Self::MediaPlayPause => "تشغيل / إيقاف مؤقت",
            Self::MediaNext => "المقطع التالي",
            Self::MediaPrev => "المقطع السابق",
            Self::ScreenOff => "إطفاء الشاشة",
            Self::PingSound => "تنبيه صوتي للجهاز",
        }
    }
}

unsafe fn emit_key_event(vk: u16, key_up: bool) {
    let extended = matches!(
        vk,
        0x21 | 0x22 | 0x23 | 0x24 | 0x25 | 0x26 | 0x27 | 0x28 | 0x5B | 0x5C
    );
    let mut flags = 0u32;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }
    keybd_event(vk as u8, 0, flags, 0);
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

pub struct Win32RemoteExecutor;

impl RemoteExecutor for Win32RemoteExecutor {
    fn execute(&self, command: &str) {
        let Some(cmd) = RemoteCommand::from_id(command) else {
            return;
        };
        unsafe {
            match cmd {
                RemoteCommand::ScreenOff => {
                    let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER, 2);
                    return;
                }
                RemoteCommand::PingSound => {
                    MessageBeep(0x0000_0040);
                    return;
                }
                _ => {}
            }
            let vk = match cmd {
                RemoteCommand::VolumeMute => VK_VOLUME_MUTE as u8,
                RemoteCommand::VolumeDown => VK_VOLUME_DOWN as u8,
                RemoteCommand::VolumeUp => VK_VOLUME_UP as u8,
                RemoteCommand::MediaNext => VK_MEDIA_NEXT_TRACK as u8,
                RemoteCommand::MediaPrev => VK_MEDIA_PREV_TRACK as u8,
                RemoteCommand::MediaPlayPause => VK_MEDIA_PLAY_PAUSE as u8,
                RemoteCommand::ScreenOff | RemoteCommand::PingSound => return,
            };
            keybd_event(vk, 0, 0, 0);
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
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
        let utf16: Vec<u16> = text
            .chars()
            .take(512)
            .collect::<String>()
            .encode_utf16()
            .collect();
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
        let Some(parsed) = SafeHotkey::from_id(hotkey) else {
            return;
        };
        let keys = parsed.keys();
        let Some((&main, modifiers)) = keys.split_last() else {
            return;
        };
        unsafe {
            for &vk in modifiers {
                emit_key_event(vk, false);
            }
            emit_key_event(main, false);
            emit_key_event(main, true);
            for &vk in modifiers.iter().rev() {
                emit_key_event(vk, true);
            }
        }
    }
}

pub fn remote_label_ar(command: &str) -> Option<&'static str> {
    RemoteCommand::from_id(command).map(RemoteCommand::label_ar)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceInputError {
    Empty,
    ForbiddenProcess(String),
}

pub fn is_forbidden_voice_process(pid: u32, name: &str) -> bool {
    if pid == 0 || pid == 4 || pid == std::process::id() {
        return true;
    }
    let lower = name.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    matches!(
        stem,
        "system"
            | "smss"
            | "csrss"
            | "wininit"
            | "services"
            | "lsass"
            | "svchost"
            | "dwm"
            | "winlogon"
            | "logonui"
            | "credentialui"
            | "consent"
            | "lockapp"
            | "cmd"
            | "powershell"
            | "pwsh"
            | "regedit"
            | "mmc"
            | "taskmgr"
            | "wscript"
            | "cscript"
            | "mshta"
    )
}

unsafe fn foreground_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub struct InputController {
    executor: Arc<dyn RemoteExecutor>,
    check_live_foreground: bool,
    fg_override_for_test: Mutex<Option<(u32, String)>>,
}

impl InputController {
    pub fn new(executor: Option<Arc<dyn RemoteExecutor>>) -> Arc<Self> {
        let check_live_foreground = executor.is_none();
        Arc::new(Self {
            executor: executor.unwrap_or_else(|| Arc::new(Win32RemoteExecutor)),
            check_live_foreground,
            fg_override_for_test: Mutex::new(None),
        })
    }

    #[doc(hidden)]
    pub fn set_foreground_process_for_test(&self, proc_info: Option<(u32, String)>) {
        if let Ok(mut guard) = self.fg_override_for_test.lock() {
            *guard = proc_info;
        }
    }

    pub fn voice_to_cursor(&self, raw_text: &str) -> Result<usize, VoiceInputError> {
        let sanitized: String = raw_text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect::<String>()
            .trim()
            .chars()
            .take(512)
            .collect();
        if sanitized.is_empty() {
            return Err(VoiceInputError::Empty);
        }

        let mut target_class = String::new();
        let target_proc = if let Some(ov) = self
            .fg_override_for_test
            .lock()
            .ok()
            .and_then(|g| g.clone())
        {
            Some(ov)
        } else if self.check_live_foreground {
            unsafe {
                let hwnd = GetForegroundWindow();
                if hwnd.is_null() {
                    None
                } else {
                    target_class = foreground_window_class(hwnd);
                    let mut pid: u32 = 0;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    if pid == 0 {
                        None
                    } else {
                        let mut sys = System::new();
                        sys.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
                        let name = sys
                            .process(Pid::from_u32(pid))
                            .map(|p| p.name().to_string_lossy().into_owned())
                            .unwrap_or_default();
                        Some((pid, name))
                    }
                }
            }
        } else {
            None
        };

        if let Some((pid, name)) = target_proc {
            // Desktop/File Explorer is the normal foreground target when the PC is idle,
            // so allow it (but still block its Run/Properties dialogs, class #32770).
            let explorer_dialog = name.eq_ignore_ascii_case("explorer.exe")
                && target_class.eq_ignore_ascii_case("#32770");
            if is_forbidden_voice_process(pid, &name) || explorer_dialog {
                let label = if name.is_empty() {
                    format!("PID {pid}")
                } else {
                    name
                };
                return Err(VoiceInputError::ForbiddenProcess(label));
            }
        }

        self.executor.type_text(&sanitized);
        Ok(sanitized.chars().count())
    }

    pub fn handle_input_control(&self, kind: &str, payload: &Value) -> Result<(), String> {
        match kind {
            "move" => {
                let dx = payload
                    .get("dx")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .clamp(-1200, 1200) as i32;
                let dy = payload
                    .get("dy")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .clamp(-1200, 1200) as i32;
                self.executor.move_cursor(dx, dy);
                Ok(())
            }
            "click" => {
                let btn = payload
                    .get("button")
                    .and_then(|v| v.as_str())
                    .unwrap_or("left");
                if !matches!(btn, "left" | "right" | "double") {
                    return Err("Unsupported mouse button".to_string());
                }
                self.executor.mouse_click(btn);
                Ok(())
            }
            "scroll" => {
                let delta = payload
                    .get("delta")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .clamp(-1200, 1200) as i32;
                self.executor.mouse_scroll(delta);
                Ok(())
            }
            "type" => {
                let text = payload.get("text").and_then(|v| v.as_str()).unwrap_or("");
                self.executor.type_text(text);
                Ok(())
            }
            "hotkey" => {
                let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
                if !is_supported_hotkey(key) {
                    return Err(format!("Unsupported hotkey: {key}"));
                }
                self.executor.send_hotkey(key);
                Ok(())
            }
            _ => Err(format!("Unsupported input kind: {kind}")),
        }
    }

    pub fn handle_binary_frame(&self, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Err("Empty binary input frame".to_string());
        }
        match bytes[0] {
            0x01 => {
                if bytes.len() != 5 {
                    return Err("Invalid move frame length".to_string());
                }
                let dx = i16::from_le_bytes([bytes[1], bytes[2]]) as i32;
                let dy = i16::from_le_bytes([bytes[3], bytes[4]]) as i32;
                self.executor
                    .move_cursor(dx.clamp(-1200, 1200), dy.clamp(-1200, 1200));
                Ok(())
            }
            0x02 => {
                if bytes.len() != 2 {
                    return Err("Invalid click frame length".to_string());
                }
                let btn = match bytes[1] {
                    0 => "left",
                    1 => "right",
                    2 => "double",
                    other => return Err(format!("Unknown click button code: {other}")),
                };
                self.executor.mouse_click(btn);
                Ok(())
            }
            0x03 => {
                if bytes.len() != 3 {
                    return Err("Invalid scroll frame length".to_string());
                }
                let delta = i16::from_le_bytes([bytes[1], bytes[2]]) as i32;
                self.executor.mouse_scroll(delta.clamp(-1200, 1200));
                Ok(())
            }
            0x04 => {
                if bytes.len() < 2 {
                    return Err("Invalid hotkey frame length".to_string());
                }
                let key = std::str::from_utf8(&bytes[1..])
                    .map_err(|_| "Invalid UTF-8 hotkey frame".to_string())?;
                if !is_supported_hotkey(key) {
                    return Err(format!("Unsupported hotkey: {key}"));
                }
                self.executor.send_hotkey(key);
                Ok(())
            }
            0x05 => {
                let text = std::str::from_utf8(&bytes[1..])
                    .map_err(|_| "Invalid UTF-8 text frame".to_string())?;
                self.executor.type_text(text);
                Ok(())
            }
            op => Err(format!("Unknown binary input opcode: 0x{op:02x}")),
        }
    }

    pub fn trigger_remote_command(&self, command: &str) -> Result<Value, String> {
        let parsed = RemoteCommand::from_id(command)
            .ok_or_else(|| format!("Unsupported remote command: {command}"))?;
        self.executor.execute(command);
        Ok(serde_json::json!({
            "command": command,
            "label_ar": parsed.label_ar()
        }))
    }
}

fn is_supported_hotkey(key: &str) -> bool {
    SafeHotkey::from_id(key).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_hotkeys_whitelist_extended_windows_shortcuts() {
        for id in [
            "space",
            "win_d",
            "alt_f4",
            "win_shift_s",
            "win_right",
            "win_left",
            "alt_tab",
            "win_tab",
            "ctrl_win_right",
            "ctrl_win_left",
            "ctrl_t",
            "ctrl_shift_t",
            "f11",
            "ctrl_c",
            "ctrl_v",
            "ctrl_z",
            "ctrl_f",
            "ctrl_zoom_in",
            "ctrl_zoom_out",
            "ctrl_shift_esc",
        ] {
            assert!(SafeHotkey::from_id(id).is_some(), "missing hotkey {id}");
            assert!(is_supported_hotkey(id));
        }
        assert!(SafeHotkey::from_id("win+r").is_none());
        assert!(!is_supported_hotkey("cmd /c calc"));
    }

    #[test]
    fn remote_commands_are_enum_whitelisted() {
        for id in [
            "volume_up",
            "volume_down",
            "volume_mute",
            "media_play_pause",
            "media_next",
            "media_prev",
            "screen_off",
            "ping_sound",
        ] {
            assert!(RemoteCommand::from_id(id).is_some());
            assert!(remote_label_ar(id).is_some());
        }
        assert!(RemoteCommand::from_id("shutdown /s").is_none());
    }

    #[test]
    fn voice_guard_blocks_shells_but_allows_explorer_and_normal_apps() {
        assert!(is_forbidden_voice_process(6110, "cmd.exe"));
        assert!(is_forbidden_voice_process(5120, "powershell.exe"));
        assert!(is_forbidden_voice_process(888, "lsass.exe"));
        assert!(is_forbidden_voice_process(4, "System"));
        assert!(!is_forbidden_voice_process(4242, "notepad.exe"));
        assert!(!is_forbidden_voice_process(999, "explorer.exe"));
        assert!(!is_forbidden_voice_process(777, "chrome.exe"));
    }
}
