//! Native Win32 Taskbar System Tray integration for Jisr daemon mode.

use crate::api::AppState;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, LoadIconW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    TrackPopupMenu, TranslateMessage, IDI_APPLICATION, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAYICON: u32 = WM_APP + 42;
const CMD_OPEN_UI: usize = 1001;
const CMD_PAIR_QR: usize = 1002;
const CMD_TOGGLE_AWAKE: usize = 1003;
const CMD_TOGGLE_NET_BRIDGE: usize = 1004;
const CMD_TOGGLE_AUDIO_RELAY: usize = 1005;
const CMD_QUICK_15M: usize = 1006;
const CMD_ABORT_TIMER: usize = 1007;
const CMD_SCREEN_OFF: usize = 1008;
const CMD_PANIC_LOCK: usize = 1009;
const CMD_EXIT_DAEMON: usize = 1010;

static TRAY_STATE: OnceLock<Arc<AppState>> = OnceLock::new();

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn spawn_ui_process(port: u16, pair_mode: bool) {
    if let Ok(exe) = std::env::current_exe() {
        let port_str = port.to_string();
        let mut cmd = Command::new(exe);
        cmd.args(["--lan-port", &port_str]);
        if pair_mode {
            cmd.arg("--pair");
        }
        let _ = cmd.spawn();
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            let ev = (lparam as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                if let Some(st) = TRAY_STATE.get() {
                    let port = st.tray_flags.http_port.load(Ordering::SeqCst);
                    spawn_ui_process(port, false);
                }
            } else if ev == WM_RBUTTONUP {
                show_context_menu(hwnd);
            }
            0
        }
        WM_COMMAND => {
            let cmd = wparam & 0xFFFF;
            handle_menu_command(hwnd, cmd);
            0
        }
        WM_DESTROY => {
            remove_tray_icon(hwnd);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_context_menu(hwnd: HWND) {
    let Some(st) = TRAY_STATE.get() else {
        return;
    };
    let hmenu = CreatePopupMenu();
    if hmenu.is_null() {
        return;
    }

    let lbl_open = to_wide("فتح لوحة جِسر (Jisr)");
    let lbl_pair = to_wide("ربط جهاز جديد (QR Pairing)");
    let lbl_awake = to_wide("وضع اليقظة — منع السكون (Awake)");
    let lbl_net_bridge = to_wide("جسر الشبكة (Net-Bridge)");
    let lbl_audio_relay = to_wide("بث الصوت (AudioRelay)");
    let lbl_15m = to_wide("جدولة إيقاف بعد 15 دقيقة");
    let lbl_abort = to_wide("إلغاء أي مؤقت نشط (shutdown /a)");
    let lbl_screen = to_wide("إطفاء الشاشة الآن");
    let lbl_panic = if st.security.is_panic_locked() {
        to_wide("فك القفل الطارئ (Unlock Panic)")
    } else {
        to_wide("قفل طوارئ فوري (Panic Lock)")
    };
    let lbl_exit = to_wide("إنهاء خدمة جِسر الخلفية");

    let awake_flag = if st.continuity.is_awake_mode() {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING | MF_UNCHECKED
    };
    let net_flag = if st.tray_flags.net_bridge_enabled.load(Ordering::SeqCst) {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING | MF_UNCHECKED
    };
    let audio_flag = if st.tray_flags.audio_relay_enabled.load(Ordering::SeqCst) {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING | MF_UNCHECKED
    };

    let _ = AppendMenuW(hmenu, MF_STRING, CMD_OPEN_UI, lbl_open.as_ptr());
    let _ = AppendMenuW(hmenu, MF_STRING, CMD_PAIR_QR, lbl_pair.as_ptr());
    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    let _ = AppendMenuW(hmenu, awake_flag, CMD_TOGGLE_AWAKE, lbl_awake.as_ptr());
    let _ = AppendMenuW(hmenu, net_flag, CMD_TOGGLE_NET_BRIDGE, lbl_net_bridge.as_ptr());
    let _ = AppendMenuW(hmenu, audio_flag, CMD_TOGGLE_AUDIO_RELAY, lbl_audio_relay.as_ptr());
    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    let _ = AppendMenuW(hmenu, MF_STRING, CMD_QUICK_15M, lbl_15m.as_ptr());
    let _ = AppendMenuW(hmenu, MF_STRING, CMD_ABORT_TIMER, lbl_abort.as_ptr());
    let _ = AppendMenuW(hmenu, MF_STRING, CMD_SCREEN_OFF, lbl_screen.as_ptr());
    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    let _ = AppendMenuW(hmenu, MF_STRING, CMD_PANIC_LOCK, lbl_panic.as_ptr());
    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    let _ = AppendMenuW(hmenu, MF_STRING, CMD_EXIT_DAEMON, lbl_exit.as_ptr());

    let mut pt = POINT { x: 0, y: 0 };
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let chosen = TrackPopupMenu(
        hmenu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    let _ = DestroyMenu(hmenu);
    if chosen > 0 {
        handle_menu_command(hwnd, chosen as usize);
    }
}

unsafe fn handle_menu_command(hwnd: HWND, cmd: usize) {
    let Some(st) = TRAY_STATE.get() else {
        return;
    };
    let port = st.tray_flags.http_port.load(Ordering::SeqCst);
    match cmd {
        CMD_OPEN_UI => spawn_ui_process(port, false),
        CMD_PAIR_QR => spawn_ui_process(port, true),
        CMD_TOGGLE_AWAKE => {
            let next = !st.continuity.is_awake_mode();
            st.continuity.set_awake_mode(next);
        }
        CMD_TOGGLE_NET_BRIDGE => {
            let prev = st.net_bridge.is_enabled();
            let _ = st.net_bridge.set_enabled(!prev, "tray");
        }
        CMD_TOGGLE_AUDIO_RELAY => {
            let prev = st.audio.is_enabled();
            let _ = st.audio.set_enabled(!prev, "tray");
        }
        CMD_QUICK_15M => {
            let _ = st.continuity.schedule(
                "shutdown",
                900,
                false,
                "جدولة سريعة (15د) من شريط المهام",
                true,
            );
        }
        CMD_ABORT_TIMER => {
            let _ = st.continuity.abort();
        }
        CMD_SCREEN_OFF => {
            let _ = st.input.trigger_remote_command("screen_off");
            st.continuity.record_screen_off_event();
        }
        CMD_PANIC_LOCK => {
            if st.security.is_panic_locked() {
                st.security.unlock_panic_lock("tray");
            } else {
                st.security.trigger_panic_lock("tray");
            }
        }
        CMD_EXIT_DAEMON => {
            remove_tray_icon(hwnd);
            let _ = st.shutdown_tx.send(true);
            PostQuitMessage(0);
        }
        _ => {}
    }
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}

pub fn run_tray_loop(state: Arc<AppState>) {
    let _ = TRAY_STATE.set(Arc::clone(&state));
    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = to_wide("JisrTrayWindow");

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        let _ = RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            let rx = state.shutdown_tx.subscribe();
            while !*rx.borrow() {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            return;
        }

        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);

        let tip = to_wide("جِسر // Jisr — مركز التحكم والاستمرارية");
        for (i, ch) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[i] = *ch;
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }
}
