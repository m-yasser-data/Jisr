//! Jisr (جِسر) — Zero-Trust PC Command, AudioRelay & Continuity Hub.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jisr::{
    ai_brain, api, audio_relay, continuity, deck, files, input, mcp, mic_uplink, net_bridge,
    security, telemetry, tray,
};

use ai_brain::AiOrchestrator;
use api::{build_router, AppState, TrayRuntimeFlags};
use audio_relay::AudioRelayHub;
use continuity::{find_chromium_binary, ContinuityManager};
use deck::DeckManager;
use files::FileCageManager;
use input::InputController;
use mcp::McpRuntime;
use mic_uplink::MicUplinkHub;
use net_bridge::NetBridgeManager;
use security::{
    load_dotenv_if_present, resolve_config_dir, resolve_data_dir, set_autostart_enabled,
    SecurityManager, TlsMaterial,
};
use telemetry::TelemetryHub;
use axum::extract::ConnectInfo;
use axum::Router;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use hyper::server::conn::http1;
use std::fs;
use std::io::{BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tower_service::Service;

fn probe_running_daemon(port: u16, security: &SecurityManager) -> bool {
    if port == 0 {
        return false;
    }
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(600)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(900)));
    let req = format!(
        "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );

    let mut resp = String::new();
    if security.policy().network.tls_enabled {
        let cert_path = security.data_dir().join("tls").join("cert.pem");
        let Ok(cert_bytes) = fs::read(&cert_path) else {
            return false;
        };
        let mut reader = BufReader::new(cert_bytes.as_slice());
        let Ok(certs) = rustls_pemfile::certs(&mut reader).collect::<Result<Vec<_>, _>>() else {
            return false;
        };
        let mut roots = rustls::RootCertStore::empty();
        for cert in certs {
            if roots.add(cert).is_err() {
                return false;
            }
        }
        let Ok(builder) =
            rustls::ClientConfig::builder_with_provider(security::ring_crypto_provider())
                .with_safe_default_protocol_versions()
        else {
            return false;
        };
        let config = Arc::new(
            builder
                .with_root_certificates(roots)
                .with_no_client_auth(),
        );
        let Ok(server_name) = rustls::pki_types::ServerName::try_from("127.0.0.1") else {
            return false;
        };
        let Ok(mut conn) = rustls::ClientConnection::new(config, server_name) else {
            return false;
        };
        let mut tls_stream = rustls::Stream::new(&mut conn, &mut stream);
        if tls_stream.write_all(req.as_bytes()).is_err() {
            return false;
        }
        let _ = tls_stream.read_to_string(&mut resp);
    } else {
        if stream.write_all(req.as_bytes()).is_err() {
            return false;
        }
        let _ = stream.read_to_string(&mut resp);
    }

    resp.contains("\"app\":\"jisr\"") || resp.contains("\"app\": \"jisr\"")
}

fn build_console_url(port: u16, tls_enabled: bool, pair_mode: bool, cap_token: &str) -> String {
    let scheme = if tls_enabled { "https" } else { "http" };
    let query = if pair_mode { "?view=pair" } else { "" };
    if cap_token.trim().is_empty() {
        format!("{scheme}://127.0.0.1:{port}/{query}")
    } else {
        format!("{scheme}://127.0.0.1:{port}/{query}#console={}", cap_token.trim())
    }
}

fn launch_app_window(url: &str) {
    let Some(browser) = find_chromium_binary() else {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
        return;
    };

    let profile_dir = std::env::temp_dir().join(format!("jisr_ui_{}", std::process::id()));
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

async fn serve_listener(
    listener: TcpListener,
    router: Router,
    tls: Option<Arc<TlsMaterial>>,
    mut stop_rx: watch::Receiver<bool>,
) {
    if let Some(tls_mat) = tls {
        loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    let Ok((stream, peer_addr)) = accept_res else {
                        break;
                    };
                    let acceptor = tls_mat.acceptor.clone();
                    let svc_router = router.clone();
                    tokio::spawn(async move {
                        let Ok(tls_stream) = acceptor.accept(stream).await else {
                            return;
                        };
                        let io = TokioIo::new(tls_stream);
                        let svc = service_fn(move |mut req: hyper::Request<Incoming>| {
                            req.extensions_mut().insert(ConnectInfo(peer_addr));
                            let req = req.map(axum::body::Body::new);
                            let mut cloned = svc_router.clone();
                            async move { cloned.call(req).await }
                        });
                        let _ = http1::Builder::new()
                            .serve_connection(io, svc)
                            .with_upgrades()
                            .await;
                    });
                }
            }
        }
    } else {
        let make_svc = router.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, make_svc)
            .with_graceful_shutdown(async move {
                while !*stop_rx.borrow() {
                    if stop_rx.changed().await.is_err() {
                        break;
                    }
                }
            })
            .await;
    }
}

fn main() {
    security::install_ring_default_provider();
    load_dotenv_if_present(Path::new(".env"));

    let args: Vec<String> = std::env::args().collect();
    let is_mcp_stdio = args.iter().any(|a| a == "--mcp-stdio");
    let is_daemon = args.iter().any(|a| a == "--daemon" || a == "--headless");
    let no_tray = args.iter().any(|a| a == "--no-tray");
    let enable_autostart = args.iter().any(|a| a == "--enable-autostart");
    let pair_mode = args.iter().any(|a| a == "--pair");

    let mut local_port_override: u16 = 0;
    let mut lan_port_override: Option<u16> = None;
    let mut idx = 1;
    while idx < args.len() {
        match args[idx].as_str() {
            "--port" if idx + 1 < args.len() => {
                local_port_override = args[idx + 1].parse().unwrap_or(0);
                idx += 2;
            }
            "--lan-port" if idx + 1 < args.len() => {
                lan_port_override = args[idx + 1].parse().ok();
                idx += 2;
            }
            _ => idx += 1,
        }
    }

    if is_mcp_stdio {
        let config_dir = resolve_config_dir();
        let data_dir = resolve_data_dir();
        let security = SecurityManager::new(config_dir, data_dir);
        let continuity = ContinuityManager::new(security.data_dir(), None, None, true);
        let deck = DeckManager::load(security.config_dir());
        let input = InputController::new(None);
        let telemetry = TelemetryHub::new(security.data_dir());
        let files = FileCageManager::new(Arc::clone(&security));
        let ai_brain = AiOrchestrator::new(
            Arc::clone(&security),
            Arc::clone(&continuity),
            Arc::clone(&deck),
            Arc::clone(&input),
            Arc::clone(&telemetry),
        );
        let mcp = McpRuntime::new(
            Arc::clone(&security),
            continuity,
            deck,
            input,
            telemetry,
            files,
            ai_brain,
        );
        mcp::run_stdio(mcp, security);
        return;
    }

    if enable_autostart {
        set_autostart_enabled(true);
    }

    let config_dir = resolve_config_dir();
    let data_dir = resolve_data_dir();
    let security = SecurityManager::new(config_dir, data_dir);

    let configured_port = if local_port_override > 0 {
        local_port_override
    } else if let Some(lp) = lan_port_override {
        lp
    } else {
        security.policy().network.http_port
    };

    if probe_running_daemon(configured_port, &security) {
        if !is_daemon {
            let cap_path = security.data_dir().join("console.cap");
            let cap = fs::read_to_string(cap_path).unwrap_or_default();
            let url = build_console_url(
                configured_port,
                security.policy().network.tls_enabled,
                pair_mode,
                &cap,
            );
            launch_app_window(&url);
        }
        return;
    }

    let continuity = ContinuityManager::new(security.data_dir(), None, None, true);
    let deck = DeckManager::load(security.config_dir());
    let input = InputController::new(None);
    let telemetry = TelemetryHub::new(security.data_dir());

    let tls_material: Option<Arc<TlsMaterial>> = if security.policy().network.tls_enabled {
        let lan_v4 = security.active_lan_ip().and_then(|ip| match ip {
            IpAddr::V4(v4) => Some(v4),
            _ => None,
        });
        match security.load_or_generate_tls(lan_v4) {
            Ok(mat) => {
                let _ = (&mat.cert_path, &mat.fingerprint_sha256);
                Some(Arc::new(mat))
            }
            Err(err) => {
                security.audit("TLS_INIT_ERROR", None, None, &err);
                security.flush_audit_log();
                return;
            }
        }
    } else {
        None
    };

    // Write local console capability in ALL daemon & interactive modes before starting listeners
    security.write_console_capability();

    let tray_flags = Arc::new(TrayRuntimeFlags {
        net_bridge_enabled: AtomicBool::new(security.policy().net_bridge.enabled_on_startup),
        audio_relay_enabled: AtomicBool::new(false),
        http_port: AtomicU16::new(configured_port),
        lan_port: AtomicU16::new(security.policy().net_bridge.proxy_port),
    });

    let audio = AudioRelayHub::new(Arc::clone(&security), Arc::clone(&tray_flags));
    let mic = MicUplinkHub::new(Arc::clone(&security), audio.loop_guard(), true);
    let files = FileCageManager::new(Arc::clone(&security));
    let net_bridge = NetBridgeManager::new(Arc::clone(&security), Arc::clone(&tray_flags));
    let ai_brain = AiOrchestrator::new(
        Arc::clone(&security),
        Arc::clone(&continuity),
        Arc::clone(&deck),
        Arc::clone(&input),
        Arc::clone(&telemetry),
    );
    let mcp = McpRuntime::new(
        Arc::clone(&security),
        Arc::clone(&continuity),
        Arc::clone(&deck),
        Arc::clone(&input),
        Arc::clone(&telemetry),
        Arc::clone(&files),
        Arc::clone(&ai_brain),
    );

    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let state = AppState {
        security: Arc::clone(&security),
        continuity: Arc::clone(&continuity),
        deck: Arc::clone(&deck),
        input: Arc::clone(&input),
        telemetry: Arc::clone(&telemetry),
        audio: Arc::clone(&audio),
        mic: Arc::clone(&mic),
        files: Arc::clone(&files),
        net_bridge: Arc::clone(&net_bridge),
        ai_brain: Arc::clone(&ai_brain),
        mcp: Arc::clone(&mcp),
        tray_flags: Arc::clone(&tray_flags),
        shutdown_tx: shutdown_tx.clone(),
    };

    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<u16, String>>(1);
    let tokio_state = state.clone();
    let tls_for_thread = tls_material.clone();
    let mut tokio_shutdown_rx = shutdown_rx.clone();

    let runtime_handle = std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                let _ = ready_tx.send(Err(format!("Tokio runtime build failed: {e}")));
                return;
            }
        };

        rt.block_on(async move {
            let bind_addr: SocketAddr = ([127, 0, 0, 1], configured_port).into();
            let listener = match TcpListener::bind(bind_addr).await {
                Ok(l) => l,
                Err(_) => match TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await {
                    Ok(l) => l,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Loopback bind failed: {e}")));
                        return;
                    }
                },
            };

            let actual_port = listener
                .local_addr()
                .map(|a| a.port())
                .unwrap_or(configured_port);
            tokio_state
                .tray_flags
                .http_port
                .store(actual_port, Ordering::SeqCst);
            let _ = ready_tx.send(Ok(actual_port));

            let router = build_router(tokio_state.clone());

            // Primary Loopback Listener
            let primary_task = tokio::spawn(serve_listener(
                listener,
                router.clone(),
                tls_for_thread.clone(),
                tokio_shutdown_rx.clone(),
            ));

            // Reactive LAN Listener Manager (toggles dynamically via lan_control_tx & Panic Lock)
            let lan_state = tokio_state.clone();
            let lan_router = router.clone();
            let lan_tls = tls_for_thread.clone();
            let mut lan_shutdown_rx = tokio_shutdown_rx.clone();
            let lan_manager_task = tokio::spawn(async move {
                let mut lan_rx = lan_state.security.subscribe_lan_control();
                let mut active_stop_tx: Option<watch::Sender<bool>> = None;
                let mut active_task: Option<tokio::task::JoinHandle<()>> = None;

                loop {
                    let want_lan = *lan_rx.borrow() && !*lan_shutdown_rx.borrow();
                    if want_lan && active_task.is_none() {
                        if let Some(ip) = lan_state.security.active_lan_ip() {
                            let port = lan_state.tray_flags.http_port.load(Ordering::SeqCst);
                            let addr = SocketAddr::new(ip, port);
                            match TcpListener::bind(addr).await {
                                Ok(l) => {
                                    let (stop_tx, stop_rx) = watch::channel(false);
                                    let task = tokio::spawn(serve_listener(
                                        l,
                                        lan_router.clone(),
                                        lan_tls.clone(),
                                        stop_rx,
                                    ));
                                    active_stop_tx = Some(stop_tx);
                                    active_task = Some(task);
                                }
                                Err(e) => {
                                    lan_state.security.audit(
                                        "LAN_BIND_FAILED",
                                        None,
                                        None,
                                        &format!("addr={addr} err={e}"),
                                    );
                                    let _ = lan_state.security.set_lan_active(false, "bind_failed");
                                }
                            }
                        }
                    } else if !want_lan && active_task.is_some() {
                        if let Some(tx) = active_stop_tx.take() {
                            let _ = tx.send(true);
                        }
                        if let Some(t) = active_task.take() {
                            let _ = t.await;
                        }
                    }

                    if *lan_shutdown_rx.borrow() {
                        break;
                    }

                    tokio::select! {
                        res = lan_rx.changed() => {
                            if res.is_err() {
                                break;
                            }
                        }
                        res = lan_shutdown_rx.changed() => {
                            if res.is_err() || *lan_shutdown_rx.borrow() {
                                break;
                            }
                        }
                    }
                }

                if let Some(tx) = active_stop_tx.take() {
                    let _ = tx.send(true);
                }
                if let Some(t) = active_task.take() {
                    let _ = t.await;
                }
            });

            // 1s Telemetry Broadcast (zero-idle short-circuit) & Pomodoro Tick
            let tel_state = tokio_state.clone();
            let mut tel_shutdown = tokio_shutdown_rx.clone();
            let telemetry_task = tokio::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(1));
                loop {
                    tokio::select! {
                        _ = tel_shutdown.changed() => {
                            if *tel_shutdown.borrow() {
                                break;
                            }
                        }
                        _ = ticker.tick() => {
                            tel_state.telemetry.tick_pomodoro();
                            let power_state = if tel_state.security.is_panic_locked() {
                                "panic_lock"
                            } else {
                                let status = tel_state.continuity.get_status();
                                if status.smart_guard.active {
                                    "smart_guard"
                                } else if status.timer.base.active {
                                    "timer_active"
                                } else {
                                    "normal"
                                }
                            };
                            if tel_state.telemetry.ws_receiver_count() > 0 {
                                let lan_ip = tel_state
                                    .security
                                    .active_lan_ip()
                                    .map(|ip| ip.to_string())
                                    .unwrap_or_else(|| "127.0.0.1".to_string());
                                tel_state
                                    .telemetry
                                    .broadcast_tick_with_power_state(lan_ip, power_state);
                            } else {
                                tel_state.telemetry.record_performance_sample(power_state);
                            }
                        }
                    }
                }
            });

            // 2s Continuity Smart-Guard & Lightweight PC Clipboard Auto-Push Tick
            let cont_state = tokio_state.clone();
            let mut cont_shutdown = tokio_shutdown_rx.clone();
            let continuity_task = tokio::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(2));
                loop {
                    tokio::select! {
                        _ = cont_shutdown.changed() => {
                            if *cont_shutdown.borrow() {
                                break;
                            }
                        }
                        _ = ticker.tick() => {
                            if !cont_state.security.is_panic_locked()
                                && !cont_state.continuity.is_clipboard_privacy_paused().0
                            {
                                let cm = Arc::clone(&cont_state.continuity);
                                tokio::task::spawn_blocking(move || {
                                    let _ = cm.poll_os_clipboard_once();
                                });
                            }
                            if !cont_state.continuity.has_active_smart_guard() {
                                continue;
                            }
                            let cpu = if cont_state.telemetry.ws_receiver_count() > 0 {
                                cont_state.telemetry.latest_cpu_percent()
                            } else {
                                cont_state.telemetry.sample_cpu_only()
                            };
                            cont_state.continuity.background_tick(2, cpu);
                        }
                    }
                }
            });

            // 10s Buffered Security Audit Flusher
            let aud_state = tokio_state.clone();
            let mut aud_shutdown = tokio_shutdown_rx.clone();
            let flush_secs = aud_state
                .security
                .policy()
                .audit
                .flush_interval_secs
                .max(1);
            let audit_task = tokio::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(flush_secs));
                loop {
                    tokio::select! {
                        _ = aud_shutdown.changed() => {
                            if *aud_shutdown.borrow() {
                                break;
                            }
                        }
                        _ = ticker.tick() => {
                            aud_state.security.flush_audit_log();
                        }
                    }
                }
            });

            // Net-Bridge Proxy Listener Manager (loopback/LAN, disabled on startup)
            let net_bridge_task = tokio::spawn(
                Arc::clone(&tokio_state.net_bridge)
                    .run_listener_manager(tokio_shutdown_rx.clone()),
            );

            // AudioRelay, Mic Uplink, Continuity Clipboard & AI Panic Lock Watcher
            let audio_panic_hub = Arc::clone(&tokio_state.audio);
            let mic_panic_hub = Arc::clone(&tokio_state.mic);
            let ai_panic_brain = Arc::clone(&tokio_state.ai_brain);
            let cont_panic_mgr = Arc::clone(&tokio_state.continuity);
            let mut audio_panic_rx = tokio_state.security.subscribe_panic();
            let mut audio_panic_shutdown = tokio_shutdown_rx.clone();
            let audio_panic_task = tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = audio_panic_shutdown.changed() => {
                            if *audio_panic_shutdown.borrow() {
                                break;
                            }
                        }
                        res = audio_panic_rx.recv() => {
                            match res {
                                Ok(()) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                    audio_panic_hub.handle_panic_lock();
                                    mic_panic_hub.handle_panic_lock();
                                    ai_panic_brain.clear_pending_nonces();
                                    cont_panic_mgr.handle_panic_lock();
                                }
                                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                            }
                        }
                    }
                }
            });

            // 2s Conditional /ws/files Folder Poller (zero-idle when ws_receiver_count() == 0)
            let files_poll_state = Arc::clone(&tokio_state.files);
            let mut files_poll_shutdown = tokio_shutdown_rx.clone();
            let files_poll_task = tokio::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(2));
                loop {
                    tokio::select! {
                        _ = files_poll_shutdown.changed() => {
                            if *files_poll_shutdown.borrow() {
                                break;
                            }
                        }
                        _ = ticker.tick() => {
                            if files_poll_state.ws_receiver_count() > 0 {
                                files_poll_state.poll_and_broadcast_if_changed();
                            }
                        }
                    }
                }
            });

            // Ctrl+C signal listener for headless/no-tray shutdown
            let sig_shutdown_tx = tokio_state.shutdown_tx.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    let _ = sig_shutdown_tx.send(true);
                }
            });

            while !*tokio_shutdown_rx.borrow() {
                if tokio_shutdown_rx.changed().await.is_err() {
                    break;
                }
            }

            let _ = tokio::join!(
                primary_task,
                lan_manager_task,
                telemetry_task,
                continuity_task,
                audit_task,
                net_bridge_task,
                audio_panic_task,
                files_poll_task
            );
        });
    });

    let open_port = match ready_rx.recv() {
        Ok(Ok(p)) => p,
        Ok(Err(_)) | Err(_) => {
            security.remove_console_capability();
            security.flush_audit_log();
            let _ = shutdown_tx.send(true);
            let _ = runtime_handle.join();
            return;
        }
    };

    if is_daemon {
        if no_tray {
            let rx = shutdown_rx.clone();
            while !*rx.borrow() {
                std::thread::sleep(Duration::from_millis(250));
            }
        } else {
            tray::run_tray_loop(Arc::new(state));
        }
    } else {
        let url = build_console_url(
            open_port,
            security.policy().network.tls_enabled,
            pair_mode,
            security.local_console_token(),
        );
        launch_app_window(&url);
    }

    let _ = shutdown_tx.send(true);
    continuity.handle_panic_lock();
    mic.shutdown();
    audio.shutdown();
    security.remove_console_capability();
    security.flush_audit_log();
    let _ = runtime_handle.join();
}
