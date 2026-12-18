//! Win32 Virtual Trackpad, UTF-16 Unicode Keyboard, Hotkeys, Media & Binary WebSocket Input.

use crate::telemetry::is_critical_process;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use sysinfo::{Pid, ProcessesToUpdate, System};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, mouse_event, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, VK_BACK, VK_DOWN, VK_ESCAPE,
    VK_F4, VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
    VK_MENU, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE,
    VK_VOLUME_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SendNotifyMessageW, SetCursorPos,
    HWND_BROADCAST, WM_SYSCOMMAND,
};

#[link(name = "user32")]
extern "system" {
    fn MessageBeep(utype: u32) -> i32;
}

const SC_MONITORPOWER: usize = 0xF170;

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
                "fullscreen_f" => tap(0x46),
                "win_d" => {
                    keybd_event(VK_LWIN as u8, 0, 0, 0);
                    tap(0x44);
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceInputError {
    Empty,
    ForbiddenProcess(String),
}

pub fn is_forbidden_voice_process(pid: u32, name: &str) -> bool {
    if is_critical_process(pid, name) {
        return true;
    }
    let lower = name.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    matches!(
        stem,
        "cmd"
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
            if is_forbidden_voice_process(pid, &name) {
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
        let label = remote_label_ar(command)
            .ok_or_else(|| format!("Unsupported remote command: {command}"))?;
        self.executor.execute(command);
        Ok(serde_json::json!({
            "command": command,
            "label_ar": label
        }))
    }
}

fn is_supported_hotkey(key: &str) -> bool {
    matches!(
        key,
        "space"
            | "enter"
            | "escape"
            | "backspace"
            | "tab"
            | "up"
            | "down"
            | "left"
            | "right"
            | "fullscreen_f"
            | "win_d"
            | "alt_f4"
    )
}
