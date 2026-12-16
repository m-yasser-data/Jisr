//! Hardened multi-threaded Rust HTTP server with CSRF guard, bounded workers, security headers & pro remote APIs.

use crate::config::{
    constant_time_eq, get_autostart_enabled, set_autostart_enabled, AppConfig, TrustedDeviceView,
};
use crate::pdf_report::{build_report_html, render_report_pdf};
use crate::power::{
    build_command_preview, compute_seconds_until_clock, get_clipboard_text, open_url_on_pc,
    set_clipboard_text, PowerManager,
};
use crate::qr::render_qr_svg;
use chrono::Local;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const ASSET_INDEX_HTML: &str = include_str!("../assets/index.html");
const ASSET_STYLES_CSS: &str = include_str!("../assets/styles.css");
const ASSET_APP_JS: &str = include_str!("../assets/app.js");
const ASSET_MANIFEST_JSON: &str = include_str!("../assets/manifest.json");
const ASSET_ICON_SVG: &str = include_str!("../assets/icon.svg");

const COOKIE_MAX_AGE_30D: u64 = 30 * 24 * 3600;
const MAX_BODY_BYTES: u64 = 65_536;
const MAX_CONCURRENT_WORKERS: usize = 32;

const CSP_POLICY: &str = "default-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' https://fonts.gstatic.com; img-src 'self' data: blob:; connect-src 'self'; frame-ancestors 'none'";

#[derive(Debug, Clone, Serialize)]
pub struct LanInfo {
    pub enabled: bool,
    pub port: Option<u16>,
    pub url: String,
    pub mdns_url: String,
    pub pair_url: String,
    pub pin: String,
    pub trusted_devices: usize,
    pub devices: Vec<TrustedDeviceView>,
    pub autostart: bool,
}

struct ListenerHandle {
    port: u16,
    stop: Arc<AtomicBool>,
    server: Arc<Server>,
    thread: Option<JoinHandle<()>>,
}

impl ListenerHandle {
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.server.unblock();
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

struct WorkerPermit(Arc<AtomicUsize>);
impl Drop for WorkerPermit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct ServerContext {
    pub power: Arc<PowerManager>,
    pub config: Arc<AppConfig>,
    preferred_lan_port: u16,
    active_workers: Arc<AtomicUsize>,
    lan_listener: Mutex<Option<ListenerHandle>>,
    failed_attempts: Mutex<HashMap<String, (u32, Option<Instant>)>>,
    global_failures: Mutex<(u32, Option<Instant>)>,
}

impl ServerContext {
    pub fn new(
        power: Arc<PowerManager>,
        config: Arc<AppConfig>,
        preferred_lan_port: Option<u16>,
    ) -> Arc<Self> {
        let port = preferred_lan_port.unwrap_or_else(|| config.port());
        Arc::new(Self {
            power,
            config,
            preferred_lan_port: port,
            active_workers: Arc::new(AtomicUsize::new(0)),
            lan_listener: Mutex::new(None),
            failed_attempts: Mutex::new(HashMap::new()),
            global_failures: Mutex::new((0, None)),
        })
    }

    pub fn lan_enabled(&self) -> bool {
        self.lan_listener
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false)
    }

    pub fn lan_port(&self) -> Option<u16> {
        self.lan_listener
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|l| l.port))
    }

    pub fn extract_valid_cookie_token(&self, cookie_header: Option<&str>) -> Option<String> {
        let raw = cookie_header?;
        for part in raw.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix("miqat_session=") {
                let tok = val.trim();
                if self.config.is_valid_token(tok) {
                    return Some(tok.to_string());
                }
            }
        }
        None
    }

    pub fn is_authorized(&self, is_local: bool, cookie_header: Option<&str>) -> bool {
        if is_local {
            return true;
        }
        if !self.lan_enabled() {
            return false;
        }
        self.extract_valid_cookie_token(cookie_header).is_some()
    }

    pub fn is_allowed_host(&self, host_header: Option<&str>) -> bool {
        let Some(raw_host) = host_header else {
            return false;
        };
        let trimmed = raw_host.trim().to_ascii_lowercase();
        let host_only = if trimmed.starts_with('[') {
            trimmed.split(']').next().unwrap_or("").trim_start_matches('[')
        } else {
            trimmed.split(':').next().unwrap_or("")
        };
        if matches!(host_only, "127.0.0.1" | "localhost" | "::1") {
            return true;
        }
        let telemetry = self.power.telemetry_snapshot();
        if host_only == telemetry.lan_ip.to_ascii_lowercase() {
            return true;
        }
        let mdns = format!("{}.local", telemetry.hostname.to_ascii_lowercase());
        let bare = telemetry.hostname.to_ascii_lowercase();
        host_only == mdns || (!bare.is_empty() && host_only == bare)
    }

    pub fn verify_pin(
        &self,
        client_ip: &str,
        pin: &str,
        remember: bool,
        user_agent: &str,
    ) -> (bool, String, Option<String>) {
        let now = Instant::now();
        let mut global = self
            .global_failures
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(unlock_at) = global.1 {
            if now < unlock_at {
                let wait = unlock_at.duration_since(now).as_secs() + 1;
                return (
                    false,
                    format!("قفل حماية مؤقت على الشبكة. انتظر {wait} ثانية."),
                    None,
                );
            }
            global.1 = None;
        }

        let mut attempts = self
            .failed_attempts
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // Prune expired lockouts so map stays bounded
        attempts.retain(|_, (cnt, until)| {
            until.map(|u| now < u).unwrap_or(*cnt > 0)
        });
        if attempts.len() > 256 {
            attempts.clear();
        }

        if let Some((_, Some(unlock_at))) = attempts.get(client_ip) {
            if now < *unlock_at {
                let wait = unlock_at.duration_since(now).as_secs() + 1;
                return (
                    false,
                    format!("تم تجاوز المحاولات المسموحة. انتظر {wait} ثانية."),
                    None,
                );
            }
        }

        if self.lan_enabled() && constant_time_eq(pin.trim(), &self.config.pin()) {
            attempts.remove(client_ip);
            global.0 = 0;
            global.1 = None;
            drop(attempts);
            drop(global);
            let ua_low = user_agent.to_lowercase();
            let label = if ua_low.contains("ipad") {
                "iPad"
            } else if ua_low.contains("android") {
                "Android Tablet"
            } else if ua_low.contains("iphone") {
                "iPhone"
            } else if ua_low.contains("windows") {
                "Windows Browser"
            } else {
                "Tablet"
            };
            let days = if remember { 30 } else { 1 };
            let token = self.config.issue_token(label, days);
            return (true, "تم ربط الجهاز بنجاح.".to_string(), Some(token));
        }

        global.0 += 1;
        if global.0 >= 12 {
            global.0 = 0;
            global.1 = Some(now + Duration::from_secs(30));
        }

        let entry = attempts.entry(client_ip.to_string()).or_insert((0, None));
        entry.0 += 1;
        if entry.0 >= 5 {
            entry.0 = 0;
            entry.1 = Some(now + Duration::from_secs(30));
            return (
                false,
                "رمز PIN غير صحيح. تم قفل المحاولات 30 ثانية.".to_string(),
                None,
            );
        }
        (false, "رمز PIN غير صحيح.".to_string(), None)
    }

    pub fn set_lan_enabled(
        self: &Arc<Self>,
        enabled: bool,
        persist: bool,
    ) -> Result<LanInfo, String> {
        if persist {
            self.config.set_lan_enabled(enabled);
        }
        let mut guard = self.lan_listener.lock().unwrap();
        if enabled {
            if guard.is_none() {
                if let Ok(mut fa) = self.failed_attempts.lock() {
                    fa.clear();
                }
                let handle =
                    spawn_listener(Arc::clone(self), "0.0.0.0", self.preferred_lan_port)?;
                *guard = Some(handle);
            }
        } else if let Some(mut handle) = guard.take() {
            handle.shutdown();
        }
        drop(guard);
        Ok(self.lan_info(true))
    }

    pub fn lan_info(&self, include_pin: bool) -> LanInfo {
        let enabled = self.lan_enabled();
        let port = self.lan_port();
        let telemetry = self.power.telemetry_snapshot();
        let url = match (enabled, port) {
            (true, Some(p)) => format!("http://{}:{p}", telemetry.lan_ip),
            _ => String::new(),
        };
        let mdns_url = match (enabled, port) {
            (true, Some(p)) if !telemetry.hostname.is_empty() => {
                format!("http://{}.local:{p}", telemetry.hostname)
            }
            _ => String::new(),
        };
        let pin = if enabled && include_pin {
            self.config.pin()
        } else {
            String::new()
        };
        let pair_url = if !url.is_empty() && include_pin {
            format!("{url}/#pair={pin}")
        } else {
            String::new()
        };
        let devices = if include_pin {
            self.config.list_trusted_devices()
        } else {
            Vec::new()
        };

        LanInfo {
            enabled,
            port,
            url,
            mdns_url,
            pair_url,
            pin,
            trusted_devices: self.config.trusted_count(),
            devices,
            autostart: get_autostart_enabled(),
        }
    }
}

pub struct RunningServer {
    local: ListenerHandle,
    pub ctx: Arc<ServerContext>,
}

impl RunningServer {
    pub fn local_port(&self) -> u16 {
        self.local.port
    }

    pub fn shutdown(mut self) {
        let _ = self.ctx.set_lan_enabled(false, false);
        self.local.shutdown();
    }
}

pub fn start_local_server(
    power: Arc<PowerManager>,
    config: Arc<AppConfig>,
    local_port: u16,
    preferred_lan_port: Option<u16>,
    auto_start_lan: bool,
) -> Result<RunningServer, String> {
    let ctx = ServerContext::new(power, config, preferred_lan_port);
    let local = spawn_listener(Arc::clone(&ctx), "127.0.0.1", local_port)?;
    if auto_start_lan && ctx.config.lan_enabled() {
        let _ = ctx.set_lan_enabled(true, false);
    }
    Ok(RunningServer { local, ctx })
}

fn spawn_listener(
    ctx: Arc<ServerContext>,
    host: &str,
    preferred_port: u16,
) -> Result<ListenerHandle, String> {
    let server = if preferred_port != 0 {
        Server::http(format!("{host}:{preferred_port}"))
            .or_else(|_| Server::http(format!("{host}:0")))
    } else {
        Server::http(format!("{host}:0"))
    }
    .map_err(|e| format!("Failed to bind {host}: {e}"))?;

    let actual_port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or(preferred_port);

    let server = Arc::new(server);
    let stop = Arc::new(AtomicBool::new(false));
    let server_loop = Arc::clone(&server);
    let stop_loop = Arc::clone(&stop);

    let handle = thread::spawn(move || loop {
        if stop_loop.load(Ordering::SeqCst) {
            break;
        }
        match server_loop.recv() {
            Ok(req) => {
                if stop_loop.load(Ordering::SeqCst) {
                    break;
                }
                let prev = ctx.active_workers.fetch_add(1, Ordering::SeqCst);
                if prev >= MAX_CONCURRENT_WORKERS {
                    ctx.active_workers.fetch_sub(1, Ordering::SeqCst);
                    send_json(
                        req,
                        503,
                        json!({ "error": "Server busy, try again." }),
                        &[],
                    );
                    continue;
                }
                let permit = WorkerPermit(Arc::clone(&ctx.active_workers));
                let ctx_req = Arc::clone(&ctx);
                thread::spawn(move || {
                    let _keep = permit;
                    handle_request(ctx_req, req);
                });
            }
            Err(_) => break,
        }
    });

    Ok(ListenerHandle {
        port: actual_port,
        stop,
        server,
        thread: Some(handle),
    })
}

fn make_header(name: &str, val: &str) -> Header {
    Header::from_bytes(name.as_bytes(), val.as_bytes()).expect("valid HTTP header")
}

fn apply_security_headers<R: Read>(resp: Response<R>) -> Response<R> {
    resp.with_header(make_header("X-Content-Type-Options", "nosniff"))
        .with_header(make_header("X-Frame-Options", "DENY"))
        .with_header(make_header("Referrer-Policy", "no-referrer"))
        .with_header(make_header("Content-Security-Policy", CSP_POLICY))
}

fn send_json(req: Request, status: u16, body: Value, extra_headers: &[(&str, String)]) {
    let raw = serde_json::to_vec(&body).unwrap_or_else(|_| b"{}".to_vec());
    let mut resp = apply_security_headers(
        Response::from_data(raw)
            .with_status_code(StatusCode(status))
            .with_header(make_header("Content-Type", "application/json; charset=utf-8"))
            .with_header(make_header("Cache-Control", "no-store")),
    );
    for (k, v) in extra_headers {
        resp = resp.with_header(make_header(k, v));
    }
    let _ = req.respond(resp);
}

fn send_bytes(
    req: Request,
    status: u16,
    content_type: &str,
    data: Vec<u8>,
    filename: Option<&str>,
) {
    let mut resp = apply_security_headers(
        Response::from_data(data)
            .with_status_code(StatusCode(status))
            .with_header(make_header("Content-Type", content_type))
            .with_header(make_header("Cache-Control", "no-store")),
    );
    if let Some(name) = filename {
        resp = resp.with_header(make_header(
            "Content-Disposition",
            &format!("attachment; filename=\"{name}\""),
        ));
    }
    let _ = req.respond(resp);
}

fn get_header_value<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

fn split_path_query(url: &str) -> (&str, Option<&str>) {
    match url.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (url, None),
    }
}

/// Bounded JSON body reader: refuses payloads larger than 64 KB to prevent OOM/DoS.
fn read_json_body(req: &mut Request) -> Result<Value, String> {
    let mut buf = Vec::with_capacity(1024);
    req.as_reader()
        .take(MAX_BODY_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() as u64 > MAX_BODY_BYTES {
        return Err("Payload too large (max 64 KB).".to_string());
    }
    let text = std::str::from_utf8(&buf).map_err(|_| "Invalid UTF-8 body".to_string())?;
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(text).map_err(|_| "Invalid JSON body".to_string())
}

fn full_status_payload(ctx: &ServerContext, is_local: bool) -> Value {
    let st = ctx.power.get_status();
    let telemetry = ctx.power.telemetry_snapshot();
    json!({
        "timer": st.timer,
        "smart_guard": st.smart_guard,
        "awake_mode": st.awake_mode,
        "external_shutdown": st.external_shutdown,
        "history": st.history,
        "telemetry": telemetry,
        "lan": ctx.lan_info(is_local),
        "is_local": is_local
    })
}

fn handle_request(ctx: Arc<ServerContext>, mut req: Request) {
    let remote_ip = req
        .remote_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|| "0.0.0.0".to_string());
    let is_local = req
        .remote_addr()
        .map(|a| a.ip().is_loopback())
        .unwrap_or(false);
    let host_hdr = get_header_value(&req, "Host").map(|s| s.to_string());
    if !ctx.is_allowed_host(host_hdr.as_deref()) {
        send_json(
            req,
            403,
            json!({ "error": "Forbidden Host header (DNS rebinding guard)." }),
            &[],
        );
        return;
    }

    let origin_hdr = get_header_value(&req, "Origin").map(|s| s.to_string());
    if req.method() == &Method::Post {
        if let Some(ref orig) = origin_hdr {
            let stripped = orig
                .trim_start_matches("http://")
                .trim_start_matches("https://")
                .split('/')
                .next();
            if !ctx.is_allowed_host(stripped) {
                send_json(
                    req,
                    403,
                    json!({ "error": "Forbidden cross-origin request." }),
                    &[],
                );
                return;
            }
        }
    }

    let cookie_hdr = get_header_value(&req, "Cookie").map(|s| s.to_string());
    let csrf_hdr = get_header_value(&req, "X-Miqat-Request").map(|s| s.to_string());
    let user_agent = get_header_value(&req, "User-Agent")
        .unwrap_or("")
        .to_string();
    let method = req.method().clone();
    let full_url = req.url().to_string();
    let (path, _query) = split_path_query(&full_url);

    if method == Method::Get && path == "/api/ping" {
        send_json(
            req,
            200,
            json!({ "app": "miqat", "version": "3.0.0", "ok": true, "lan_port": ctx.lan_port() }),
            &[],
        );
        return;
    }

    // Embedded static UI & PWA assets
    if method == Method::Get && !path.starts_with("/api/") {
        match path {
            "/" | "/index.html" => send_bytes(
                req,
                200,
                "text/html; charset=utf-8",
                ASSET_INDEX_HTML.as_bytes().to_vec(),
                None,
            ),
            "/styles.css" => send_bytes(
                req,
                200,
                "text/css; charset=utf-8",
                ASSET_STYLES_CSS.as_bytes().to_vec(),
                None,
            ),
            "/app.js" => send_bytes(
                req,
                200,
                "application/javascript; charset=utf-8",
                ASSET_APP_JS.as_bytes().to_vec(),
                None,
            ),
            "/manifest.json" => send_bytes(
                req,
                200,
                "application/manifest+json; charset=utf-8",
                ASSET_MANIFEST_JSON.as_bytes().to_vec(),
                None,
            ),
            "/icon.svg" => send_bytes(
                req,
                200,
                "image/svg+xml; charset=utf-8",
                ASSET_ICON_SVG.as_bytes().to_vec(),
                None,
            ),
            _ => send_json(req, 404, json!({ "error": "Not found" }), &[]),
        }
        return;
    }

    // CSRF protection for all POST /api/* state-mutating calls
    if method == Method::Post && csrf_hdr.as_deref() != Some("1") {
        send_json(
            req,
            403,
            json!({ "error": "Missing X-Miqat-Request CSRF protection header." }),
            &[],
        );
        return;
    }

    if method == Method::Get && path == "/api/auth/status" {
        send_json(
            req,
            200,
            json!({
                "authorized": ctx.is_authorized(is_local, cookie_hdr.as_deref()),
                "is_local": is_local
            }),
            &[],
        );
        return;
    }

    if method == Method::Post && path == "/api/auth/verify" {
        // Idempotent reuse: if client already holds a valid session cookie, don't mint duplicate tokens
        if let Some(existing_tok) = ctx.extract_valid_cookie_token(cookie_hdr.as_deref()) {
            let cookie_val = format!(
                "miqat_session={existing_tok}; Path=/; Max-Age={COOKIE_MAX_AGE_30D}; HttpOnly; SameSite=Strict"
            );
            send_json(
                req,
                200,
                json!({ "ok": true, "message": "الجلسة موثوقة مسبقًا." }),
                &[("Set-Cookie", cookie_val)],
            );
            return;
        }
        let body = match read_json_body(&mut req) {
            Ok(v) => v,
            Err(e) => {
                send_json(req, 400, json!({ "error": e }), &[]);
                return;
            }
        };
        let pin = body.get("pin").and_then(|v| v.as_str()).unwrap_or("");
        let remember = body
            .get("remember")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let (ok, msg, token) = ctx.verify_pin(&remote_ip, pin, remember, &user_agent);
        if !ok {
            send_json(req, 401, json!({ "ok": false, "error": msg }), &[]);
            return;
        }
        let tok = token.unwrap_or_default();
        let max_age = if remember {
            format!("; Max-Age={COOKIE_MAX_AGE_30D}")
        } else {
            String::new()
        };
        let cookie_val = format!("miqat_session={tok}; Path=/{max_age}; HttpOnly; SameSite=Strict");
        send_json(
            req,
            200,
            json!({ "ok": true, "message": msg }),
            &[("Set-Cookie", cookie_val)],
        );
        return;
    }

    // Auth gate for all protected API endpoints
    if !ctx.is_authorized(is_local, cookie_hdr.as_deref()) {
        send_json(
            req,
            401,
            json!({ "error": "PIN required", "auth_required": true }),
            &[],
        );
        return;
    }

    match (method, path) {
        (Method::Get, "/api/status") => {
            send_json(req, 200, full_status_payload(&ctx, is_local), &[]);
        }
        (Method::Get, "/api/qr.svg") => {
            if !is_local {
                send_json(
                    req,
                    403,
                    json!({ "error": "QR code is only visible on the local PC." }),
                    &[],
                );
                return;
            }
            let info = ctx.lan_info(true);
            let target = if !info.pair_url.is_empty() {
                info.pair_url
            } else {
                info.url
            };
            if target.is_empty() {
                send_json(req, 400, json!({ "error": "LAN mode is disabled." }), &[]);
                return;
            }
            match render_qr_svg(&target) {
                Ok(svg) => send_bytes(req, 200, "image/svg+xml; charset=utf-8", svg.into_bytes(), None),
                Err(e) => send_json(req, 500, json!({ "error": e }), &[]),
            }
        }
        (Method::Get, "/api/clipboard") => match get_clipboard_text() {
            Ok(text) => send_json(req, 200, json!({ "ok": true, "text": text }), &[]),
            Err(e) => send_json(req, 500, json!({ "error": e }), &[]),
        },
        (Method::Post, "/api/clipboard") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
            match set_clipboard_text(text) {
                Ok(()) => send_json(req, 200, json!({ "ok": true }), &[]),
                Err(e) => send_json(req, 500, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/open-url") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let url = body.get("url").and_then(|v| v.as_str()).unwrap_or("");
            match open_url_on_pc(url) {
                Ok(opened) => send_json(req, 200, json!({ "ok": true, "url": opened }), &[]),
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Get, "/api/report/html") => {
            let status = ctx.power.get_status();
            let telemetry = ctx.power.telemetry_snapshot();
            let html = build_report_html(&status, &telemetry, ctx.lan_enabled());
            send_bytes(req, 200, "text/html; charset=utf-8", html.into_bytes(), None);
        }
        (Method::Get, "/api/report/pdf") => {
            let status = ctx.power.get_status();
            let telemetry = ctx.power.telemetry_snapshot();
            match render_report_pdf(&status, &telemetry, ctx.lan_enabled()) {
                Ok(bytes) => send_bytes(
                    req,
                    200,
                    "application/pdf",
                    bytes,
                    Some("miqat-power-report.pdf"),
                ),
                Err(e) => send_json(req, 500, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/preview") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("shutdown");
            let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("duration");
            let secs = if mode == "clock" {
                let target = body.get("target_time").and_then(|v| v.as_str()).unwrap_or("23:00");
                match compute_seconds_until_clock(target, Local::now().naive_local()) {
                    Ok(s) => s,
                    Err(e) => {
                        send_json(req, 400, json!({ "error": e }), &[]);
                        return;
                    }
                }
            } else {
                body.get("seconds").and_then(|v| v.as_u64()).unwrap_or(900)
            };
            let force = body.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let comment = body.get("comment").and_then(|v| v.as_str()).unwrap_or("");
            match build_command_preview(action, secs, force, comment) {
                Ok(cmd) => send_json(req, 200, json!({ "command": cmd, "seconds": secs }), &[]),
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/schedule") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("shutdown");
            let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("duration");
            let secs = if mode == "clock" {
                let target = body.get("target_time").and_then(|v| v.as_str()).unwrap_or("23:00");
                match compute_seconds_until_clock(target, Local::now().naive_local()) {
                    Ok(s) => s,
                    Err(e) => {
                        send_json(req, 400, json!({ "error": e }), &[]);
                        return;
                    }
                }
            } else {
                body.get("seconds").and_then(|v| v.as_u64()).unwrap_or(900)
            };
            let force = body.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let comment = body.get("comment").and_then(|v| v.as_str()).unwrap_or("");
            let replace = body
                .get("replace_existing")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            match ctx.power.schedule(action, secs, force, comment, replace) {
                Ok(_) => send_json(req, 200, full_status_payload(&ctx, is_local), &[]),
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/schedule/adjust") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let delta = body.get("delta_seconds").and_then(|v| v.as_i64()).unwrap_or(300);
            match ctx.power.adjust_active_timer(delta) {
                Ok(_) => send_json(req, 200, full_status_payload(&ctx, is_local), &[]),
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/smart-guard") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let kind = body.get("kind").and_then(|v| v.as_str()).unwrap_or("idle");
            let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("shutdown");
            let threshold = body
                .get("threshold_percent")
                .and_then(|v| v.as_u64())
                .unwrap_or(15) as u32;
            let target_secs = body
                .get("target_seconds")
                .and_then(|v| v.as_u64())
                .unwrap_or(900);
            let force = body.get("force").and_then(|v| v.as_bool()).unwrap_or(false);

            match ctx
                .power
                .schedule_smart_guard(kind, action, threshold, target_secs, force)
            {
                Ok(_) => send_json(req, 200, full_status_payload(&ctx, is_local), &[]),
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/smart-guard/cancel") => {
            ctx.power.cancel_smart_guard();
            send_json(req, 200, full_status_payload(&ctx, is_local), &[]);
        }
        (Method::Post, "/api/awake") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let enabled = body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            ctx.power.set_awake_mode(enabled);
            send_json(req, 200, full_status_payload(&ctx, is_local), &[]);
        }
        (Method::Post, "/api/abort") => match ctx.power.abort() {
            Ok(_) => send_json(req, 200, full_status_payload(&ctx, is_local), &[]),
            Err(e) => send_json(req, 500, json!({ "error": e }), &[]),
        },
        (Method::Post, "/api/media") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let command = body.get("command").and_then(|v| v.as_str()).unwrap_or("");
            match ctx.power.trigger_remote_command(command) {
                Ok(res) => send_json(req, 200, res, &[]),
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/input") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let kind = body.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            match ctx.power.handle_input_control(kind, &body) {
                Ok(()) => send_json(req, 200, json!({ "ok": true }), &[]),
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/macro") => {
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let preset = body.get("preset").and_then(|v| v.as_str()).unwrap_or("");
            let res = match preset {
                "cinema_sleep" => {
                    let _ = ctx.power.trigger_remote_command("volume_down");
                    let _ = ctx.power.trigger_remote_command("volume_down");
                    let _ = ctx.power.trigger_remote_command("screen_off");
                    ctx.power
                        .schedule("shutdown", 1800, false, "روتين النوم السينمائي (30د)", true)
                        .map(|_| "تم تفعيل وضع النوم السينمائي (إغلاق بعد 30د + إطفاء الشاشة)")
                }
                "night_render" => {
                    ctx.power.set_awake_mode(true);
                    ctx.power
                        .schedule_smart_guard("cpu_quiet", "shutdown", 12, 180, false)
                        .map(|_| "تم تفعيل وضع التحميل والرندر الليلي (يقظة حتى هدوء المعالج <12% لـ 3 دقائق)")
                }
                "instant_privacy" => {
                    let _ = ctx.power.trigger_remote_command("volume_mute");
                    let _ = ctx.power.schedule("lock", 0, false, "قفل الخصوصية الفوري", true);
                    let _ = ctx.power.trigger_remote_command("screen_off");
                    Ok("تم كتم الصوت وقفل الشاشة وإطفاؤها فورًا")
                }
                "deep_focus" => {
                    ctx.power.set_awake_mode(true);
                    ctx.power.cancel_smart_guard();
                    Ok("تم تفعيل جلسة التركيز والعمل المستمر (منع السكون)")
                }
                _ => Err("روتين غير معروف.".to_string()),
            };
            match res {
                Ok(msg) => {
                    let mut st = full_status_payload(&ctx, is_local);
                    st["macro_message"] = json!(msg);
                    send_json(req, 200, st, &[]);
                }
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/lan") => {
            if !is_local {
                send_json(
                    req,
                    403,
                    json!({ "error": "LAN settings can only be changed locally." }),
                    &[],
                );
                return;
            }
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let enabled = body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            match ctx.set_lan_enabled(enabled, true) {
                Ok(info) => send_json(req, 200, json!({ "lan": info }), &[]),
                Err(e) => send_json(req, 500, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/settings/autostart") => {
            if !is_local {
                send_json(
                    req,
                    403,
                    json!({ "error": "Autostart can only be changed locally." }),
                    &[],
                );
                return;
            }
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let enabled = body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            let actual = set_autostart_enabled(enabled);
            send_json(
                req,
                200,
                json!({ "autostart": actual, "lan": ctx.lan_info(true) }),
                &[],
            );
        }
        (Method::Post, "/api/settings/pin") => {
            if !is_local {
                send_json(
                    req,
                    403,
                    json!({ "error": "PIN can only be changed locally." }),
                    &[],
                );
                return;
            }
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let custom = body.get("pin").and_then(|v| v.as_str());
            match ctx.config.set_pin(custom) {
                Ok(pin) => send_json(req, 200, json!({ "pin": pin, "lan": ctx.lan_info(true) }), &[]),
                Err(e) => send_json(req, 400, json!({ "error": e }), &[]),
            }
        }
        (Method::Post, "/api/settings/revoke-device") => {
            if !is_local {
                send_json(
                    req,
                    403,
                    json!({ "error": "Devices can only be revoked locally." }),
                    &[],
                );
                return;
            }
            let body = match read_json_body(&mut req) {
                Ok(v) => v,
                Err(e) => {
                    send_json(req, 400, json!({ "error": e }), &[]);
                    return;
                }
            };
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            ctx.config.revoke_device_by_id(id);
            send_json(req, 200, json!({ "ok": true, "lan": ctx.lan_info(true) }), &[]);
        }
        (Method::Post, "/api/settings/revoke-devices") => {
            if !is_local {
                send_json(
                    req,
                    403,
                    json!({ "error": "Devices can only be revoked locally." }),
                    &[],
                );
                return;
            }
            ctx.config.revoke_all_tokens();
            send_json(req, 200, json!({ "ok": true, "lan": ctx.lan_info(true) }), &[]);
        }
        _ => send_json(req, 404, json!({ "error": "Not found" }), &[]),
    }
}
