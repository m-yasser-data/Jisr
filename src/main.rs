//! MIQAT Pro — Obsidian Power Glass (Production Rust Desktop, System Tray & Automatic Tablet Suite).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod pdf_report;
mod power;
mod qr;
mod server;
mod tray;

use crate::config::{set_autostart_enabled, AppConfig};
use crate::pdf_report::find_chromium_binary;
use crate::power::PowerManager;
use crate::server::start_local_server;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

fn probe_running_daemon(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(600)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream
        .write_all(b"GET /api/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    resp.contains("\"app\":\"miqat\"") || resp.contains("\"app\": \"miqat\"")
}

fn launch_app_window(url: &str) {
    let Some(browser) = find_chromium_binary() else {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
        return;
    };

    let profile_dir = std::env::temp_dir().join(format!("miqat_ui_{}", std::process::id()));
    let _ = fs::create_dir_all(&profile_dir);
    let mut child = match Command::new(browser)
        .args([
            &format!("--app={url}"),
            "--window-size=1320,900",
            &format!("--user-data-dir={}", profile_dir.display()),
            "--no-first-run",
            "--no-default-browser-check",
        ])
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return,
    };
    let _ = child.wait();
    let _ = fs::remove_dir_all(&profile_dir);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let is_daemon = args.iter().any(|a| a == "--daemon" || a == "--headless");
    let no_tray = args.iter().any(|a| a == "--no-tray");
    let enable_autostart = args.iter().any(|a| a == "--enable-autostart");

    let mut local_port: u16 = 0;
    let mut lan_port_override: Option<u16> = None;
    let mut idx = 1;
    while idx < args.len() {
        match args[idx].as_str() {
            "--port" if idx + 1 < args.len() => {
                local_port = args[idx + 1].parse().unwrap_or(0);
                idx += 2;
            }
            "--lan-port" if idx + 1 < args.len() => {
                lan_port_override = args[idx + 1].parse().ok();
                idx += 2;
            }
            _ => idx += 1,
        }
    }

    if enable_autostart {
        set_autostart_enabled(true);
    }

    let cfg = Arc::new(AppConfig::load(None));
    let target_lan_port = lan_port_override.unwrap_or_else(|| cfg.port());

    // Single-instance check: if background Rust daemon is already active on target_lan_port, reuse it!
    if probe_running_daemon(target_lan_port) {
        if !is_daemon {
            launch_app_window(&format!("http://127.0.0.1:{target_lan_port}/"));
        }
        return;
    }

    let pm = PowerManager::new(None, None, None, None, true);
    let running = match start_local_server(
        Arc::clone(&pm),
        Arc::clone(&cfg),
        local_port,
        Some(target_lan_port),
        true,
    ) {
        Ok(s) => s,
        Err(_) => return,
    };

    let open_port = running
        .ctx
        .lan_port()
        .unwrap_or_else(|| running.local_port());

    if is_daemon {
        if no_tray {
            loop {
                std::thread::sleep(Duration::from_secs(60));
            }
        } else {
            tray::run_tray_loop(pm, open_port);
        }
    } else {
        launch_app_window(&format!("http://127.0.0.1:{open_port}/"));
        running.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf_report::{build_report_html, render_report_pdf};
    use crate::power::{
        build_command_preview, compute_seconds_until_clock, validate_safe_http_url, CommandRunner,
        RemoteExecutor, SoftExecutor, Telemetry,
    };
    use crate::qr::render_qr_svg;
    use chrono::NaiveDate;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Mutex;

    struct MockRunner {
        calls: Mutex<Vec<(String, Vec<String>)>>,
        fail_first_1190: bool,
        attempts: Mutex<u32>,
    }

    impl CommandRunner for MockRunner {
        fn run(&self, program: &str, args: &[String]) -> (i32, String) {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_string(), args.to_vec()));
            if self.fail_first_1190
                && program == "shutdown"
                && args.first().map(|s| s.as_str()) == Some("/s")
            {
                let mut a = self.attempts.lock().unwrap();
                *a += 1;
                if *a == 1 {
                    return (
                        1190,
                        "A system shutdown has already been scheduled.".to_string(),
                    );
                }
            }
            (0, String::new())
        }
    }

    struct NoopSoft;
    impl SoftExecutor for NoopSoft {
        fn execute(&self, _action: &str) {}
    }

    struct MockRemote {
        events: Mutex<Vec<String>>,
    }
    impl RemoteExecutor for MockRemote {
        fn execute(&self, command: &str) {
            self.events.lock().unwrap().push(command.to_string());
        }
        fn move_cursor(&self, dx: i32, dy: i32) {
            self.events
                .lock()
                .unwrap()
                .push(format!("move:{dx},{dy}"));
        }
        fn mouse_click(&self, button: &str) {
            self.events
                .lock()
                .unwrap()
                .push(format!("click:{button}"));
        }
        fn type_text(&self, text: &str) {
            self.events.lock().unwrap().push(format!("type:{text}"));
        }
    }

    fn http_exchange(port: u16, raw_req: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(raw_req.as_bytes()).unwrap();
        let mut buf = Vec::new();
        let res = stream.read_to_end(&mut buf);
        if let Err(e) = res {
            eprintln!("http_exchange read_to_end err: {e}");
        }
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[test]
    fn test_command_preview_clock_and_url_security() {
        assert_eq!(
            build_command_preview("shutdown", 900, true, "Nightly").unwrap(),
            "shutdown /s /t 900 /f /c \"Nightly\""
        );
        let now = NaiveDate::from_ymd_opt(2026, 12, 16)
            .unwrap()
            .and_hms_opt(5, 20, 0)
            .unwrap();
        assert_eq!(compute_seconds_until_clock("05:35", now).unwrap(), 900);
        assert_eq!(compute_seconds_until_clock("05:10", now).unwrap(), 85_800);

        // Security allowlist validation (allows multi-param &t=60, blocks schemes & injection)
        assert!(validate_safe_http_url("https://www.youtube.com/watch?v=abc&t=60").is_ok());
        assert!(validate_safe_http_url("file:///C:/Windows/System32/cmd.exe").is_err());
        assert!(validate_safe_http_url("javascript:alert(1)").is_err());
        assert!(validate_safe_http_url("https://example.com && calc.exe").is_err());
    }

    #[test]
    fn test_qr_svg_generation() {
        let svg = render_qr_svg("http://192.168.1.2:8765/?pair=274765").unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("#1C1917"));
        assert!(svg.contains("#FAF8F5"));
    }

    #[test]
    fn test_1190_adjust_smart_guards_awake_and_trackpad() {
        let tmp = std::env::temp_dir().join(format!("miqat_v3_t1_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let runner = Arc::new(MockRunner {
            calls: Mutex::new(Vec::new()),
            fail_first_1190: true,
            attempts: Mutex::new(0),
        });
        let remote = Arc::new(MockRemote {
            events: Mutex::new(Vec::new()),
        });
        let pm = PowerManager::new(
            Some(tmp.join("state.json")),
            Some(runner.clone()),
            Some(Arc::new(NoopSoft)),
            Some(remote.clone()),
            false,
        );

        let st = pm.schedule("shutdown", 900, false, "Test", true).unwrap();
        assert!(st.timer.base.active);
        assert_eq!(runner.calls.lock().unwrap().len(), 3);

        // Dynamic timer adjustment (+300s) and extreme i64::MAX overflow guard
        let adj = pm.adjust_active_timer(300).unwrap();
        assert!(adj.timer.remaining_seconds >= 1190);
        let max_adj = pm.adjust_active_timer(i64::MAX).unwrap();
        assert!(max_adj.timer.remaining_seconds > 30_000_000);

        // Smart CPU quiet guard & Awake toggle
        let sg = pm
            .schedule_smart_guard("cpu_quiet", "shutdown", 12, 180, false)
            .unwrap();
        assert!(sg.smart_guard.active);
        assert_eq!(sg.smart_guard.threshold_percent, 12);

        assert!(pm.set_awake_mode(true));
        assert!(pm.is_awake_mode());

        // Trackpad & Unicode text typing
        pm.handle_input_control("move", &serde_json::json!({"dx": 15, "dy": -10}))
            .unwrap();
        pm.handle_input_control("click", &serde_json::json!({"button": "right"}))
            .unwrap();
        pm.handle_input_control("type", &serde_json::json!({"text": "ميقات"}))
            .unwrap();
        pm.trigger_remote_command("screen_off").unwrap();

        let evs = remote.events.lock().unwrap().clone();
        assert_eq!(
            evs,
            vec!["move:15,-10", "click:right", "type:ميقات", "screen_off"]
        );

        let ab = pm.abort().unwrap();
        assert!(!ab.timer.base.active);
        assert!(!ab.smart_guard.active);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_hardened_server_csrf_headers_tokens_and_pdf() {
        let tmp = std::env::temp_dir().join(format!("miqat_v3_t2_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let cfg_path = tmp.join("config.json");
        let cfg = Arc::new(AppConfig::load(Some(cfg_path.clone())));
        let runner = Arc::new(MockRunner {
            calls: Mutex::new(Vec::new()),
            fail_first_1190: false,
            attempts: Mutex::new(0),
        });
        let remote = Arc::new(MockRemote {
            events: Mutex::new(Vec::new()),
        });
        let pm = PowerManager::new(
            Some(tmp.join("state.json")),
            Some(runner),
            Some(Arc::new(NoopSoft)),
            Some(remote),
            false,
        );

        let running = start_local_server(pm.clone(), cfg.clone(), 0, Some(0), true).unwrap();
        let port = running.local_port();

        // 1. Security headers check on GET /
        let home = http_exchange(
            port,
            "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        );
        assert!(home.contains("200 OK"), "Unexpected home response: {home}");
        assert!(home.contains("X-Content-Type-Options: nosniff"));
        assert!(home.contains("X-Frame-Options: DENY"));

        // 1b. DNS Rebinding guard blocks spoofed Host headers
        let rebind_blocked = http_exchange(
            port,
            "GET /api/status HTTP/1.1\r\nHost: evil-rebind.com:8765\r\nConnection: close\r\n\r\n",
        );
        assert!(rebind_blocked.contains("403"));

        // 2. CSRF protection blocks POST without X-Miqat-Request: 1
        let csrf_blocked = http_exchange(
            port,
            "POST /api/abort HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        );
        assert!(csrf_blocked.contains("403"));

        // 3. Valid POST with X-Miqat-Request: 1 succeeds
        let csrf_ok = http_exchange(
            port,
            "POST /api/abort HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Miqat-Request: 1\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        );
        assert!(csrf_ok.contains("200 OK"));

        // 4. Individual device pairing & revocation by ID
        let pin = cfg.pin();
        let (ok, _, tok) = running.ctx.verify_pin("192.168.1.50", &pin, true, "iPad");
        assert!(ok);
        let tok_val = tok.unwrap();
        let devices = cfg.list_trusted_devices();
        assert_eq!(devices.len(), 1);
        assert!(cfg.revoke_device_by_id(&devices[0].id));
        assert!(!running
            .ctx
            .is_authorized(false, Some(&format!("miqat_session={tok_val}"))));

        // 5. Obsidian & Copper HTML + headless PDF
        let status = pm.get_status();
        let telemetry = Telemetry {
            hostname: "RUST-PRO".to_string(),
            lan_ip: "192.168.1.2".to_string(),
            cpu_percent: 18,
            ram_percent: 40,
            ram_used_gb: 6.4,
            ram_total_gb: 16.0,
            uptime_seconds: 3600,
            idle_seconds: 12,
            battery_percent: None,
            on_ac: Some(true),
            cpu_history: vec![12, 18],
            ram_history: vec![40, 40],
            now_iso: "2026-12-16T01:40:00".to_string(),
        };
        let report_html = build_report_html(&status, &telemetry, true);
        for token in ["#1C1917", "#C2410C", "#1E3A2F", "#F59E0B", "#FAF8F5", "dir=\"rtl\""] {
            assert!(report_html.contains(token));
        }
        let pdf = render_report_pdf(&status, &telemetry, true).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));

        running.shutdown();
        let _ = fs::remove_dir_all(&tmp);
    }
}
