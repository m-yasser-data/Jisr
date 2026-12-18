//! Versioned Axum HTTP/TLS & WebSocket API (`/api/v1/*`, `/ws/*`), Zero-Trust middleware,
//! and static embedded PWA assets (`web/*`).

use crate::ai_brain::{AiError, AiOrchestrator, AiProviderDraft};
use crate::audio_relay::{list_audio_output_devices, AudioClientGuard, AudioRelayHub};
use crate::continuity::{
    action_label_ar, build_command_preview, compute_seconds_until_clock, ClipboardWsEvent,
    ContinuityManager,
};
use crate::deck::{DeckConfig, DeckManager};
use crate::files::{
    DownloadError, FileCageManager, FileWsEvent, FolderKind, OpenFolderError, UploadError,
};
use crate::input::{InputController, VoiceInputError};
use crate::mcp::{McpDispatchOutcome, McpRuntime};
use crate::mic_uplink::{list_uplink_devices, MicUplinkHub};
use crate::net_bridge::NetBridgeManager;
use crate::reports::{build_report_html, render_report_pdf};
use crate::security::{
    ct_eq_str, get_autostart_enabled, random_hex_128, set_autostart_enabled, AuthError,
    SecurityManager, TrustedDeviceView, HEADER_CACHE_NO_STORE, HEADER_CSP_POLICY,
    HEADER_FRAME_DENY, HEADER_NOSNIFF, HEADER_REFERRER_NO,
};
use crate::telemetry::{KillError, TelemetryHub};
use axum::body::{to_bytes, Body};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequest, Path, RawQuery, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::sync::{broadcast, watch};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const OPEN_FOLDER_PATH: &str = "/api/files/open-folder";
const ASSET_INDEX_HTML: &str = include_str!("../web/index.html");
const ASSET_STYLES_CSS: &str = include_str!("../web/styles.css");
const ASSET_APP_JS: &str = include_str!("../web/app.js");
const ASSET_AUDIO_WORKLET_JS: &str = include_str!("../web/audio-worklet.js");
const ASSET_MANIFEST_JSON: &str = include_str!("../web/manifest.json");
const ASSET_ICON_SVG: &str = include_str!("../web/icon.svg");

pub struct TrayRuntimeFlags {
    pub net_bridge_enabled: AtomicBool,
    pub audio_relay_enabled: AtomicBool,
    pub http_port: AtomicU16,
    pub lan_port: AtomicU16,
}

#[derive(Clone)]
pub struct AppState {
    pub security: Arc<SecurityManager>,
    pub continuity: Arc<ContinuityManager>,
    pub deck: Arc<DeckManager>,
    pub input: Arc<InputController>,
    pub telemetry: Arc<TelemetryHub>,
    pub audio: Arc<AudioRelayHub>,
    pub mic: Arc<MicUplinkHub>,
    pub files: Arc<FileCageManager>,
    pub net_bridge: Arc<NetBridgeManager>,
    pub ai_brain: Arc<AiOrchestrator>,
    pub mcp: Arc<McpRuntime>,
    pub tray_flags: Arc<TrayRuntimeFlags>,
    pub shutdown_tx: watch::Sender<bool>,
}

#[derive(Serialize)]
struct ApiMeta {
    version: &'static str,
    timestamp: String,
    request_id: String,
}

#[derive(Serialize)]
struct ApiEnvelope<T: Serialize> {
    ok: bool,
    data: T,
    meta: ApiMeta,
}

#[derive(Serialize)]
struct ApiErrorBody {
    code: &'static str,
    message: String,
}

fn new_meta() -> ApiMeta {
    ApiMeta {
        version: "v1",
        timestamp: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        request_id: format!("req_{}", &random_hex_128()[..12]),
    }
}

fn api_ok<T: Serialize>(status: StatusCode, data: T) -> Response {
    let env = ApiEnvelope {
        ok: true,
        data,
        meta: new_meta(),
    };
    (status, Json(env)).into_response()
}

fn api_err(status: StatusCode, code: &'static str, message: impl Into<String>) -> Response {
    let env = ApiEnvelope {
        ok: false,
        data: ApiErrorBody {
            code,
            message: message.into(),
        },
        meta: new_meta(),
    };
    (status, Json(env)).into_response()
}

fn auth_err_response(err: AuthError) -> Response {
    match err {
        AuthError::Unauthorized => api_err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "مطلوب توثيق الجلسة أو رمز إقران صالح.",
        ),
        AuthError::Forbidden(reason) => api_err(StatusCode::FORBIDDEN, "FORBIDDEN", reason),
        AuthError::RateLimited { retry_after_secs } => {
            let mut resp = api_err(
                StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMITED",
                format!("تم تجاوز المحاولات المسموحة. حاول مجددًا بعد {retry_after_secs} ثانية."),
            );
            if let Ok(val) = HeaderValue::from_str(&retry_after_secs.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, val);
            }
            resp
        }
    }
}

enum CallerAuth {
    LocalConsole,
    Device(TrustedDeviceView),
}

fn has_presented_credential(headers: &HeaderMap, check_session: bool) -> bool {
    if headers.get("x-jisr-console").is_some() {
        return true;
    }
    let Some(raw_cookie) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    for part in raw_cookie.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if !val.is_empty()
                && (key == "jisr_console" || (check_session && key == "jisr_session"))
            {
                return true;
            }
        }
    }
    false
}

fn require_session_or_console(
    state: &AppState,
    peer_ip: IpAddr,
    headers: &HeaderMap,
) -> Result<CallerAuth, Response> {
    if let Err(retry_after_secs) = state.security.check_rate_limit(peer_ip) {
        return Err(auth_err_response(AuthError::RateLimited { retry_after_secs }));
    }
    if state.security.is_local_console_request(peer_ip, headers) {
        return Ok(CallerAuth::LocalConsole);
    }
    let cookie_hdr = headers.get(header::COOKIE).and_then(|v| v.to_str().ok());
    if let Some(dev) = state.security.authenticate_cookie(cookie_hdr) {
        return Ok(CallerAuth::Device(dev));
    }
    if has_presented_credential(headers, true) {
        state.security.audit(
            "AUTH_SESSION_FAILED",
            Some(peer_ip),
            None,
            "Invalid or revoked session/console credential",
        );
        if let Some(retry_after_secs) = state.security.record_auth_failure(peer_ip, "session_auth")
        {
            return Err(auth_err_response(AuthError::RateLimited { retry_after_secs }));
        }
    }
    Err(api_err(
        StatusCode::UNAUTHORIZED,
        "UNAUTHORIZED",
        "يلزم ربط الجهاز عبر كود الإقران أولاً.",
    ))
}

fn require_local_console(
    state: &AppState,
    peer_ip: IpAddr,
    headers: &HeaderMap,
) -> Result<(), Response> {
    if let Err(retry_after_secs) = state.security.check_rate_limit(peer_ip) {
        return Err(auth_err_response(AuthError::RateLimited { retry_after_secs }));
    }
    if state.security.is_local_console_request(peer_ip, headers) {
        Ok(())
    } else {
        if has_presented_credential(headers, false) {
            state.security.audit(
                "CONSOLE_CREDENTIAL_REJECTED",
                Some(peer_ip),
                None,
                "Invalid local console credential on privileged endpoint",
            );
            if let Some(retry_after_secs) =
                state.security.record_auth_failure(peer_ip, "console_auth")
            {
                return Err(auth_err_response(AuthError::RateLimited { retry_after_secs }));
            }
        }
        Err(api_err(
            StatusCode::FORBIDDEN,
            "FORBIDDEN_CONSOLE_ONLY",
            "هذا الإجراء متاح فقط من وحدة التحكم المحلية على الكمبيوتر.",
        ))
    }
}

fn compute_base_url(state: &AppState) -> String {
    let scheme = if state.security.policy().network.tls_enabled {
        "https"
    } else {
        "http"
    };
    let port = state.tray_flags.http_port.load(Ordering::SeqCst);
    if let Some(lan_ip) = state.security.active_lan_ip() {
        format!("{scheme}://{lan_ip}:{port}")
    } else {
        format!("{scheme}://127.0.0.1:{port}")
    }
}

fn build_lan_summary(state: &AppState, include_devices: bool) -> Value {
    let enabled = state.security.is_lan_active();
    let port = state.tray_flags.http_port.load(Ordering::SeqCst);
    let url = if enabled {
        state
            .security
            .active_lan_ip()
            .map(|ip| {
                let scheme = if state.security.policy().network.tls_enabled {
                    "https"
                } else {
                    "http"
                };
                format!("{scheme}://{ip}:{port}")
            })
            .unwrap_or_default()
    } else {
        String::new()
    };
    let devices = state.security.list_devices();
    let trusted_devices = devices.len();
    json!({
        "enabled": enabled,
        "port": if enabled { Some(port) } else { None },
        "url": url,
        "tls_enabled": state.security.policy().network.tls_enabled,
        "autostart": get_autostart_enabled(),
        "trusted_devices": trusted_devices,
        "devices": if include_devices { json!(devices) } else { json!([]) }
    })
}

fn build_full_status(state: &AppState, is_local_console: bool) -> Value {
    let status = state.continuity.get_status();
    let lan_ip = state
        .security
        .active_lan_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let telemetry = state.telemetry.snapshot(lan_ip);
    let pomodoro = state.telemetry.get_pomodoro();
    json!({
        "app_version": APP_VERSION,
        "timer": status.timer,
        "smart_guard": status.smart_guard,
        "awake_mode": status.awake_mode,
        "external_shutdown": status.external_shutdown,
        "history": status.history,
        "clipboard": state.continuity.clipboard_snapshot(),
        "telemetry": &*telemetry,
        "pomodoro": pomodoro,
        "lan": build_lan_summary(state, is_local_console),
        "runtime_flags": {
            "net_bridge_enabled": state.tray_flags.net_bridge_enabled.load(Ordering::SeqCst),
            "audio_relay_enabled": state.tray_flags.audio_relay_enabled.load(Ordering::SeqCst),
            "mic_uplink_enabled": state.mic.is_enabled(),
            "night_mode": state.ai_brain.is_night_mode(),
            "proxy_port": state.tray_flags.lan_port.load(Ordering::SeqCst)
        },
        "is_local_console": is_local_console,
        "panic_locked": state.security.is_panic_locked()
    })
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        // Embedded Static PWA Assets
        .route("/", get(serve_index))
        .route("/index.html", get(serve_index))
        .route("/styles.css", get(serve_styles))
        .route("/app.js", get(serve_app_js))
        .route("/audio-worklet.js", get(serve_audio_worklet))
        .route("/manifest.json", get(serve_manifest))
        .route("/icon.svg", get(serve_icon))
        .route("/pair", get(serve_pair_page))
        // Public & Bootstrap Auth Routes
        .route("/api/v1/health", get(get_health))
        .route("/api/v1/schema", get(get_schema))
        .route("/api/v1/auth/status", get(get_auth_status))
        .route("/api/v1/auth/console", post(post_auth_console))
        .route("/api/v1/auth/qr.svg", get(get_pairing_qr_svg))
        .route(
            "/api/v1/auth/pairing-code",
            get(get_pairing_code).post(post_rotate_pairing_code),
        )
        .route("/api/v1/auth/pair", post(post_pair_device))
        .route("/api/v1/auth/ws-ticket", post(post_issue_ws_ticket))
        // Device Management & Panic Lock (Local Console Only)
        .route("/api/v1/auth/devices", get(get_devices))
        .route("/api/v1/auth/devices/:id/revoke", post(post_revoke_device))
        .route("/api/v1/auth/devices/revoke-all", post(post_revoke_all_devices))
        .route("/api/v1/auth/panic-lock", post(post_panic_lock))
        .route("/api/v1/auth/panic-unlock", post(post_panic_unlock))
        .route("/api/v1/settings/lan", post(post_settings_lan))
        .route("/api/v1/settings/autostart", post(post_settings_autostart))
        // Power & Continuity
        .route("/api/v1/status", get(get_status))
        .route("/api/v1/readiness", get(get_readiness))
        .route("/api/v1/power/challenge", post(post_power_challenge))
        .route("/api/v1/power/preview", post(post_power_preview))
        .route("/api/v1/power/schedule", post(post_power_schedule))
        .route("/api/v1/power/adjust", post(post_power_adjust))
        .route("/api/v1/power/smart-guard", post(post_power_smart_guard))
        .route(
            "/api/v1/power/smart-guard/cancel",
            post(post_power_smart_guard_cancel),
        )
        .route("/api/v1/power/abort", post(post_power_abort))
        .route("/api/v1/power/awake", post(post_power_awake))
        .route("/api/v1/clipboard", get(get_clipboard).post(post_clipboard))
        .route("/api/v1/clipboard/clear", post(post_clipboard_clear))
        .route(
            "/api/v1/clipboard/privacy-pause",
            post(post_clipboard_privacy_pause),
        )
        .route("/api/v1/continuity/share-drop", post(post_share_drop))
        .route("/api/continuity/share-drop", post(post_share_drop))
        .route(
            "/api/v1/continuity/voice-to-cursor",
            post(post_voice_to_cursor),
        )
        .route(
            "/api/continuity/voice-to-cursor",
            post(post_voice_to_cursor),
        )
        .route("/api/v1/open-url", post(post_open_url))
        .route("/api/v1/scratchpad", get(get_scratchpad).put(put_scratchpad))
        // Input & Stream Deck
        .route("/api/v1/input", post(post_input))
        .route("/api/v1/media", post(post_media))
        .route("/api/v1/deck", get(get_deck).put(put_deck))
        .route("/api/v1/deck/run", post(post_deck_run))
        // Telemetry, Processes, Pomodoro & Reports
        .route("/api/v1/telemetry", get(get_telemetry))
        .route("/api/v1/telemetry/export", get(get_telemetry_export))
        .route("/api/v1/processes/:pid/kill", post(post_kill_process))
        .route("/api/v1/pomodoro", get(get_pomodoro).post(post_pomodoro))
        .route("/api/v1/reports/html", get(get_report_html))
        .route("/api/v1/reports/pdf", get(get_report_pdf))
        // Wave 2 & 4B Real-Time Engines: Audio Hub, Mic Uplink, Streaming Files & Net-Bridge
        .route("/api/v1/audio/devices", get(get_audio_devices))
        .route(
            "/api/v1/audio/status",
            get(get_audio_status).post(post_audio_status),
        )
        .route(
            "/api/v1/mic/status",
            get(get_mic_status).post(post_mic_status),
        )
        .route("/api/v1/mic/selftest", post(post_mic_selftest))
        .route("/api/v1/files", get(get_files_list))
        .route(
            OPEN_FOLDER_PATH,
            post(post_open_folder).layer(DefaultBodyLimit::max(64)),
        )
        .route(
            "/api/v1/files/upload",
            post(post_files_upload).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/v1/files/download/:name", get(get_files_download))
        .route(
            "/api/v1/net-bridge",
            get(get_net_bridge).post(post_net_bridge),
        )
        // Wave 2 AI Orchestrator & Local MCP Server
        .route("/api/v1/ai/command", post(post_ai_command))
        .route("/api/v1/ai/providers", get(get_ai_providers).put(put_ai_providers))
        .route("/api/v1/ai/providers/test", post(post_test_ai_provider))
        .route("/api/v1/ai/confirm", post(post_ai_confirm))
        .route("/mcp", post(post_mcp))
        // WebSockets
        .route("/ws/telemetry", get(ws_telemetry))
        .route("/ws/input", get(ws_input))
        .route("/ws/audio", get(ws_audio))
        .route("/ws/mic", get(ws_mic))
        .route("/ws/files", get(ws_files))
        .route("/ws/clipboard", get(ws_clipboard))
        // Middleware Pipeline (Inner -> Outer; outer executes first on request)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            panic_lock_gate_mw,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            host_origin_shield_mw,
        ))
        .layer(middleware::from_fn(security_headers_mw))
        .with_state(state)
}

// =============================================================================
// Middleware Pipeline
// =============================================================================

async fn security_headers_mw(req: Request, next: Next) -> Response {
    let cache_policy = match req.uri().path() {
        "/" | "/index.html" | "/pair" => Some("no-store, no-cache, must-revalidate"),
        "/app.js" | "/audio-worklet.js" | "/styles.css" | "/manifest.json" | "/icon.svg" => {
            Some("no-cache")
        }
        path if path.starts_with("/api/") => Some(HEADER_CACHE_NO_STORE),
        _ => None,
    };
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static(HEADER_NOSNIFF),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static(HEADER_FRAME_DENY),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static(HEADER_REFERRER_NO),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(HEADER_CSP_POLICY),
    );
    if let Some(policy) = cache_policy {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(policy));
    }
    resp
}

async fn host_origin_shield_mw(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if let Some(ConnectInfo(peer_addr)) = req.extensions().get::<ConnectInfo<SocketAddr>>() {
        let peer_ip = peer_addr.ip();
        if !peer_ip.is_loopback() && state.security.policy().network.enforce_rfc1918_only {
            let allowed_rfc1918 = match peer_ip {
                IpAddr::V4(v4) => SecurityManager::validate_rfc1918_ipv4(v4),
                IpAddr::V6(_) => false,
            };
            if !allowed_rfc1918 {
                return api_err(
                    StatusCode::FORBIDDEN,
                    "FORBIDDEN_PEER",
                    "Non-RFC1918 peer address rejected.",
                );
            }
        }
    }

    let host_hdr = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let origin_hdr = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let bound_lan_ip = state.security.active_lan_ip();
    let http_port = state.tray_flags.http_port.load(Ordering::SeqCst);

    if !state
        .security
        .is_allowed_host(host_hdr.as_deref(), bound_lan_ip, http_port)
    {
        return api_err(
            StatusCode::FORBIDDEN,
            "FORBIDDEN_HOST",
            "Forbidden Host header (DNS rebinding guard).",
        );
    }

    // Reject Origin: null on ALL requests and mismatched Origin on state-mutating methods.
    // Missing Origin (None) is allowed solely on POST /mcp (which enforces Bearer/Console token auth).
    let is_mutating = matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::DELETE | Method::PATCH
    );
    let origin_is_null = origin_hdr
        .as_deref()
        .map(|o| o.trim().eq_ignore_ascii_case("null"))
        .unwrap_or(false);
    let is_mcp_post = *req.method() == Method::POST && req.uri().path() == "/mcp";
    let origin_ok = if is_mcp_post && origin_hdr.is_none() {
        true
    } else {
        !is_mutating
            || state.security.is_allowed_origin(
                origin_hdr.as_deref(),
                host_hdr.as_deref(),
                bound_lan_ip,
                http_port,
            )
    };
    if origin_is_null || !origin_ok {
        return api_err(
            StatusCode::FORBIDDEN,
            "FORBIDDEN_ORIGIN",
            "Forbidden Origin header.",
        );
    }

    let path = req.uri().path();
    if is_mutating
        && path.starts_with("/api/")
        && (path == OPEN_FOLDER_PATH || state.security.policy().auth.require_csrf_header)
    {
        let csrf_ok = req
            .headers()
            .get("x-jisr-client")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.trim() == "1")
            .unwrap_or(false);
        if !csrf_ok {
            return api_err(
                StatusCode::FORBIDDEN,
                "MISSING_CSRF_HEADER",
                "Missing X-Jisr-Client: 1 CSRF protection header.",
            );
        }
    }

    next.run(req).await
}

async fn panic_lock_gate_mw(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if state.security.is_panic_locked() {
        let method = req.method().clone();
        let path = req.uri().path().to_string();
        let allowed = (method == Method::GET
            && matches!(
                path.as_str(),
                "/" | "/index.html"
                    | "/styles.css"
                    | "/app.js"
                    | "/audio-worklet.js"
                    | "/manifest.json"
                    | "/icon.svg"
                    | "/api/v1/health"
                    | "/api/v1/auth/status"
            ))
            || (method == Method::POST
                && matches!(
                    path.as_str(),
                    "/api/v1/auth/console" | "/api/v1/auth/panic-unlock"
                ));
        if !allowed {
            return api_err(
                StatusCode::SERVICE_UNAVAILABLE,
                "PANIC_LOCKED",
                "تم تفعيل القفل الطارئ. يمكن فك القفل من وحدة التحكم المحلية فقط.",
            );
        }
    }

    next.run(req).await
}

// =============================================================================
// Static Embedded PWA & Pairing View
// =============================================================================

async fn serve_index() -> impl IntoResponse {
    static HTML: OnceLock<String> = OnceLock::new();
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        HTML.get_or_init(|| ASSET_INDEX_HTML.replace("__JISR_VERSION__", APP_VERSION))
            .as_str(),
    )
}

async fn serve_styles() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        ASSET_STYLES_CSS,
    )
}

async fn serve_app_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        ASSET_APP_JS,
    )
}

async fn serve_audio_worklet() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        ASSET_AUDIO_WORKLET_JS,
    )
}

async fn serve_manifest() -> impl IntoResponse {
    static MANIFEST: OnceLock<String> = OnceLock::new();
    (
        [(
            header::CONTENT_TYPE,
            "application/manifest+json; charset=utf-8",
        )],
        MANIFEST
            .get_or_init(|| ASSET_MANIFEST_JSON.replace("/icon.svg", &format!("/icon.svg?v={APP_VERSION}")))
            .as_str(),
    )
}

async fn serve_icon() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")],
        ASSET_ICON_SVG,
    )
}

async fn serve_pair_page(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }

    let base_url = compute_base_url(&state);
    let (code, remaining_secs) = state.security.get_or_issue_pairing_code(false);
    let pair_url = format!("{}/#pair={code}", base_url.trim_end_matches('/'));
    let lan_note = if state.security.is_lan_active() {
        "الشبكة المحلية نشطة — امسح الكود من كاميرا التابلت أو الموبايل."
    } else {
        "وضع USB / المحلي نشط — شغّل adb reverse tcp:8765 tcp:8765 أو فعّل LAN من الإعدادات."
    };

    let html = format!(
        r##"<!DOCTYPE html>
<html lang="ar" dir="rtl" data-theme="dark">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>جِسر // ربط جهاز جديد (QR Pairing)</title>
  <link rel="stylesheet" href="/styles.css?v={APP_VERSION}" />
</head>
<body class="pair-standalone-body">
  <main class="card pair-standalone-card">
    <div class="badge badge-accent mono">إقران آمن لمرة واحدة // {remaining_secs} ثانية</div>
    <h1 class="overlay-title">ربط جهاز جديد بجِسر</h1>
    <p class="card-sub">{lan_note}</p>
    <div class="qr-paper pair-standalone-qr">
      <img src="/api/v1/auth/qr.svg" alt="Jisr Pairing QR Code" width="240" height="240" />
    </div>
    <div class="cmd-preview-bar"><code class="cmd-preview-code mono ltr">{pair_url}</code></div>
    <div class="cta-row pair-standalone-actions">
      <a href="/pair" class="btn btn-primary">تحديث الكود</a>
      <a href="/" class="btn btn-secondary">لوحة التحكم الرئيسية</a>
    </div>
  </main>
</body>
</html>"##
    );

    Html(html).into_response()
}

// =============================================================================
// Public & Auth Endpoints
// =============================================================================

async fn get_health(State(state): State<AppState>) -> Response {
    api_ok(
        StatusCode::OK,
        json!({
            "app": "jisr",
            "version": APP_VERSION,
            "wave": "5",
            "panic_locked": state.security.is_panic_locked()
        }),
    )
}

async fn get_schema() -> Response {
    api_ok(
        StatusCode::OK,
        json!({
            "version": "v1",
            "wave": "5",
            "routes": [
                "GET /api/v1/health",
                "GET /api/v1/schema",
                "GET /api/v1/auth/status",
                "POST /api/v1/auth/console",
                "GET /pair",
                "GET /api/v1/auth/qr.svg",
                "GET /api/v1/auth/pairing-code",
                "POST /api/v1/auth/pairing-code",
                "POST /api/v1/auth/pair",
                "POST /api/v1/auth/ws-ticket",
                "GET /api/v1/auth/devices",
                "POST /api/v1/auth/devices/:id/revoke",
                "POST /api/v1/auth/devices/revoke-all",
                "POST /api/v1/auth/panic-lock",
                "POST /api/v1/auth/panic-unlock",
                "POST /api/v1/settings/lan",
                "POST /api/v1/settings/autostart",
                "GET /api/v1/status",
                "GET /api/v1/readiness",
                "GET /api/v1/telemetry/export?format=csv|json",
                "POST /api/v1/power/challenge",
                "POST /api/v1/power/preview",
                "POST /api/v1/power/schedule",
                "POST /api/v1/power/adjust",
                "POST /api/v1/power/smart-guard",
                "POST /api/v1/power/smart-guard/cancel",
                "POST /api/v1/power/abort",
                "POST /api/v1/power/awake",
                "GET /api/v1/clipboard",
                "POST /api/v1/clipboard",
                "POST /api/v1/clipboard/clear",
                "POST /api/v1/clipboard/privacy-pause",
                "POST /api/continuity/share-drop",
                "POST /api/v1/continuity/voice-to-cursor",
                "POST /api/v1/open-url",
                "GET /api/v1/scratchpad",
                "PUT /api/v1/scratchpad",
                "POST /api/v1/input",
                "POST /api/v1/media",
                "GET /api/v1/deck",
                "PUT /api/v1/deck",
                "POST /api/v1/deck/run",
                "GET /api/v1/telemetry",
                "POST /api/v1/processes/:pid/kill",
                "GET /api/v1/pomodoro",
                "POST /api/v1/pomodoro",
                "GET /api/v1/reports/html",
                "GET /api/v1/reports/pdf",
                "GET /api/v1/audio/devices",
                "GET /api/v1/audio/status",
                "POST /api/v1/audio/status",
                "GET /api/v1/mic/status",
                "POST /api/v1/mic/status",
                "POST /api/v1/mic/selftest",
                "GET /api/v1/files",
                "POST /api/files/open-folder",
                "POST /api/v1/files/upload",
                "GET /api/v1/files/download/:name",
                "GET /api/v1/net-bridge",
                "POST /api/v1/net-bridge",
                "POST /api/v1/ai/command",
                "POST /api/v1/ai/confirm",
                "POST /mcp"
            ],
            "websockets": ["/ws/telemetry", "/ws/input", "/ws/audio", "/ws/mic", "/ws/files", "/ws/clipboard"]
        }),
    )
}

async fn get_auth_status(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let is_local_console = state
        .security
        .is_local_console_request(peer_addr.ip(), &headers);
    let cookie_hdr = headers.get(header::COOKIE).and_then(|v| v.to_str().ok());
    let authorized = is_local_console || state.security.authenticate_cookie(cookie_hdr).is_some();

    api_ok(
        StatusCode::OK,
        json!({
            "authorized": authorized,
            "is_local_console": is_local_console,
            "panic_locked": state.security.is_panic_locked(),
            "lan_enabled": state.security.is_lan_active(),
            "tls_enabled": state.security.policy().network.tls_enabled,
            "pairing_required": !authorized
        }),
    )
}

#[derive(Deserialize)]
struct ConsoleAuthRequest {
    console_token: String,
}

async fn post_auth_console(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    Json(body): Json<ConsoleAuthRequest>,
) -> Response {
    if let Err(err) = state
        .security
        .verify_console_capability(peer_addr.ip(), &body.console_token)
    {
        return auth_err_response(err);
    }

    let cookie = state.security.build_console_cookie_header();
    let mut resp = api_ok(
        StatusCode::OK,
        json!({
            "authorized": true,
            "is_local_console": true
        }),
    );
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    resp
}

async fn get_pairing_qr_svg(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let base_url = compute_base_url(&state);
    match state.security.pairing_qr_svg(&base_url) {
        Ok((svg, _pair_url, _rem)) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")],
            svg,
        )
            .into_response(),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, "QR_ERROR", e),
    }
}

async fn get_pairing_code(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let (code, remaining_secs) = state.security.get_or_issue_pairing_code(false);
    let base_url = compute_base_url(&state);
    let pair_url = format!("{}/#pair={code}", base_url.trim_end_matches('/'));
    api_ok(
        StatusCode::OK,
        json!({
            "code": code,
            "pair_url": pair_url,
            "ttl_secs": state.security.policy().auth.pairing_code_ttl_secs,
            "expires_in_secs": remaining_secs
        }),
    )
}

async fn post_rotate_pairing_code(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let (code, remaining_secs) = state.security.get_or_issue_pairing_code(true);
    let base_url = compute_base_url(&state);
    let pair_url = format!("{}/#pair={code}", base_url.trim_end_matches('/'));
    api_ok(
        StatusCode::OK,
        json!({
            "code": code,
            "pair_url": pair_url,
            "ttl_secs": state.security.policy().auth.pairing_code_ttl_secs,
            "expires_in_secs": remaining_secs
        }),
    )
}

#[derive(Deserialize)]
struct PairRequest {
    code: String,
    device_label: Option<String>,
    remember: Option<bool>,
}

async fn post_pair_device(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<PairRequest>,
) -> Response {
    let remember = body.remember.unwrap_or(true);
    let ua_fallback = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("Tablet");
    let label = body
        .device_label
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(ua_fallback);

    match state
        .security
        .verify_and_consume_pairing_code(peer_addr.ip(), &body.code, label, remember)
    {
        Ok((raw_token, device, max_age_secs)) => {
            let cookie = state
                .security
                .build_session_cookie_header(&raw_token, max_age_secs);
            let mut resp = api_ok(
                StatusCode::OK,
                json!({
                    "device": device,
                    "message": "تم ربط الجهاز بنجاح."
                }),
            );
            if let Ok(val) = HeaderValue::from_str(&cookie) {
                resp.headers_mut().insert(header::SET_COOKIE, val);
            }
            resp
        }
        Err(err) => auth_err_response(err),
    }
}

async fn post_issue_ws_ticket(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let device_id = match caller {
        CallerAuth::LocalConsole => "local_console".to_string(),
        CallerAuth::Device(dev) => dev.id,
    };
    let (ticket, expires_in_secs) = state.security.issue_ws_ticket(peer_addr.ip(), &device_id);
    api_ok(
        StatusCode::OK,
        json!({
            "ticket": ticket,
            "expires_in_secs": expires_in_secs
        }),
    )
}

// =============================================================================
// Device Management, Panic Lock & Settings (Local Console Only)
// =============================================================================

async fn get_devices(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    api_ok(
        StatusCode::OK,
        json!({ "devices": state.security.list_devices() }),
    )
}

async fn post_revoke_device(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let revoked = state.security.revoke_device(&id);
    api_ok(
        StatusCode::OK,
        json!({
            "revoked": revoked,
            "devices": state.security.list_devices()
        }),
    )
}

async fn post_revoke_all_devices(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let revoked_count = state.security.revoke_all_devices();
    api_ok(
        StatusCode::OK,
        json!({
            "revoked_count": revoked_count,
            "devices": state.security.list_devices()
        }),
    )
}

async fn post_panic_lock(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    state.security.trigger_panic_lock("local_console_api");
    state.continuity.handle_panic_lock();
    state.ai_brain.clear_pending_nonces();
    state.net_bridge.handle_panic_lock();
    state.audio.handle_panic_lock();
    state.mic.handle_panic_lock();
    api_ok(StatusCode::OK, json!({ "panic_locked": true }))
}

async fn post_panic_unlock(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    state.security.unlock_panic_lock("local_console_api");
    api_ok(StatusCode::OK, json!({ "panic_locked": false }))
}

#[derive(Deserialize)]
struct LanSettingRequest {
    enabled: bool,
}

async fn post_settings_lan(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<LanSettingRequest>,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state
        .security
        .set_lan_active(body.enabled, "local_console_api")
    {
        Ok(_) => api_ok(
            StatusCode::OK,
            json!({ "lan": build_lan_summary(&state, true) }),
        ),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "LAN_POLICY_BLOCKED", e),
    }
}

#[derive(Deserialize)]
struct AutostartSettingRequest {
    enabled: bool,
}

async fn post_settings_autostart(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<AutostartSettingRequest>,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let autostart = set_autostart_enabled(body.enabled);
    state.security.audit(
        "AUTOSTART_UPDATED",
        Some(peer_addr.ip()),
        None,
        &format!("enabled={autostart}"),
    );
    api_ok(
        StatusCode::OK,
        json!({
            "autostart": autostart,
            "lan": build_lan_summary(&state, true)
        }),
    )
}

// =============================================================================
// Power, Continuity, Clipboard, URL & Scratchpad Endpoints
// =============================================================================

async fn get_status(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_local = matches!(caller, CallerAuth::LocalConsole);
    api_ok(StatusCode::OK, build_full_status(&state, is_local))
}

async fn get_readiness(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }

    let (devices, _) = list_uplink_devices();
    let virtual_mic = devices.into_iter().find(|device| {
        let name = device.name.to_ascii_lowercase();
        name.contains("vb-cable") || name.contains("cable input")
    });
    let (providers, primary_id, fallback_id) = state.ai_brain.ai_provider_summaries();
    let primary = primary_id
        .as_ref()
        .and_then(|id| providers.iter().find(|provider| &provider.id == id));
    let fallback_configured = fallback_id
        .as_ref()
        .is_some_and(|id| providers.iter().any(|provider| &provider.id == id));
    let ai_configured = primary.is_some_and(|provider| {
        provider.has_key
            || reqwest::Url::parse(&provider.endpoint)
                .ok()
                .and_then(|endpoint| endpoint.host_str().map(|host| host.to_ascii_lowercase()))
                .is_some_and(|host| host == "localhost" || host == "127.0.0.1" || host == "::1")
    });
    let is_loopback = peer_addr.ip().is_loopback();

    api_ok(
        StatusCode::OK,
        json!({
            "connection": {
                "kind": if is_loopback { "loopback_usb" } else { "lan_http" },
                "is_loopback": is_loopback,
                "transport": "http"
            },
            "microphone": {
                "vb_cable_detected": virtual_mic.is_some(),
                "device_name": virtual_mic.map(|device| device.name)
            },
            "assistant": {
                "configured": ai_configured,
                "provider": primary.map(|provider| provider.name.as_str()),
                "model": primary.map(|provider| provider.model.as_str()),
                "fallback_configured": fallback_configured
            },
            "active_port": state.tray_flags.http_port.load(Ordering::SeqCst),
            "panic_locked": state.security.is_panic_locked()
        }),
    )
}

fn caller_id_of(caller: &CallerAuth) -> String {
    match caller {
        CallerAuth::LocalConsole => "local_console".to_string(),
        CallerAuth::Device(dev) => dev.id.clone(),
    }
}

#[derive(Deserialize)]
struct PowerChallengeRequest {
    action: Option<String>,
}

async fn post_power_challenge(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<PowerChallengeRequest>,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let caller_id = caller_id_of(&caller);
    let action = body.action.as_deref().unwrap_or("shutdown").trim();
    match state.continuity.issue_power_nonce(&caller_id, action) {
        Ok((nonce, ttl_secs)) => {
            state.security.audit(
                "POWER_CONFIRM_CHALLENGE",
                Some(peer_addr.ip()),
                Some(&caller_id),
                &format!("action={action} ttl={ttl_secs}s"),
            );
            api_ok(
                StatusCode::OK,
                json!({
                    "confirm_nonce": nonce,
                    "action": action,
                    "action_ar": action_label_ar(action),
                    "expires_in_secs": ttl_secs
                }),
            )
        }
        Err(e) => api_err(StatusCode::BAD_REQUEST, "INVALID_ACTION", e),
    }
}

#[derive(Deserialize)]
struct PowerScheduleRequest {
    action: Option<String>,
    mode: Option<String>,
    seconds: Option<u64>,
    target_time: Option<String>,
    force: Option<bool>,
    comment: Option<String>,
    replace_existing: Option<bool>,
    confirm_nonce: Option<String>,
}

fn resolve_schedule_seconds(body: &PowerScheduleRequest) -> Result<u64, String> {
    let mode = body.mode.as_deref().unwrap_or("duration");
    if mode == "clock" {
        let target = body.target_time.as_deref().unwrap_or("23:00");
        compute_seconds_until_clock(target, chrono::Local::now().naive_local())
    } else {
        Ok(body.seconds.unwrap_or(900))
    }
}

async fn post_power_preview(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<PowerScheduleRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let action = body.action.as_deref().unwrap_or("shutdown");
    let secs = match resolve_schedule_seconds(&body) {
        Ok(s) => s,
        Err(e) => return api_err(StatusCode::BAD_REQUEST, "INVALID_TIME", e),
    };
    let force = body.force.unwrap_or(false);
    let comment = body.comment.as_deref().unwrap_or("");
    match build_command_preview(action, secs, force, comment) {
        Ok(command) => api_ok(
            StatusCode::OK,
            json!({ "command": command, "seconds": secs }),
        ),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "INVALID_ACTION", e),
    }
}

async fn post_power_schedule(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<PowerScheduleRequest>,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_local = matches!(caller, CallerAuth::LocalConsole);
    let caller_id = caller_id_of(&caller);
    let action = body.action.as_deref().unwrap_or("shutdown");

    let raw_nonce = body.confirm_nonce.as_deref().unwrap_or("").trim();
    if raw_nonce.is_empty() {
        return api_err(
            StatusCode::FORBIDDEN,
            "CONFIRM_NONCE_REQUIRED",
            "يتطلب تنفيذ أو جدولة أمر الطاقة رمز تأكيد صالح (confirm_nonce).",
        );
    }
    if let Err(err) = state
        .continuity
        .consume_power_nonce(&caller_id, action, raw_nonce)
    {
        state.security.audit(
            "POWER_CONFIRM_REJECTED",
            Some(peer_addr.ip()),
            Some(&caller_id),
            &format!("action={action}"),
        );
        return api_err(StatusCode::FORBIDDEN, "INVALID_CONFIRM_NONCE", err);
    }

    let secs = match resolve_schedule_seconds(&body) {
        Ok(s) => s,
        Err(e) => return api_err(StatusCode::BAD_REQUEST, "INVALID_TIME", e),
    };
    let force = body.force.unwrap_or(false);
    let comment = body.comment.as_deref().unwrap_or("");
    let replace = body.replace_existing.unwrap_or(true);

    match state
        .continuity
        .schedule(action, secs, force, comment, replace)
    {
        Ok(_) => {
            state.security.audit(
                "POWER_ACTION_EXECUTED",
                Some(peer_addr.ip()),
                Some(&caller_id),
                &format!("action={action} secs={secs} force={force}"),
            );
            api_ok(StatusCode::OK, build_full_status(&state, is_local))
        }
        Err(e) => api_err(StatusCode::BAD_REQUEST, "SCHEDULE_FAILED", e),
    }
}

#[derive(Deserialize)]
struct AdjustTimerRequest {
    delta_seconds: Option<i64>,
}

async fn post_power_adjust(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<AdjustTimerRequest>,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_local = matches!(caller, CallerAuth::LocalConsole);
    let delta = body.delta_seconds.unwrap_or(300);
    match state.continuity.adjust_active_timer(delta) {
        Ok(_) => api_ok(StatusCode::OK, build_full_status(&state, is_local)),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "ADJUST_FAILED", e),
    }
}

#[derive(Deserialize)]
struct SmartGuardRequest {
    kind: Option<String>,
    action: Option<String>,
    threshold_percent: Option<u32>,
    target_seconds: Option<u64>,
    force: Option<bool>,
    confirm_nonce: Option<String>,
}

async fn post_power_smart_guard(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<SmartGuardRequest>,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_local = matches!(caller, CallerAuth::LocalConsole);
    let caller_id = caller_id_of(&caller);
    let kind = body.kind.as_deref().unwrap_or("idle");
    let action = body.action.as_deref().unwrap_or("shutdown");

    let raw_nonce = body.confirm_nonce.as_deref().unwrap_or("").trim();
    if raw_nonce.is_empty() {
        return api_err(
            StatusCode::FORBIDDEN,
            "CONFIRM_NONCE_REQUIRED",
            "يتطلب الحارس الذكي رمز تأكيد صالح (confirm_nonce).",
        );
    }
    if let Err(err) = state
        .continuity
        .consume_power_nonce(&caller_id, action, raw_nonce)
    {
        return api_err(StatusCode::FORBIDDEN, "INVALID_CONFIRM_NONCE", err);
    }

    let threshold = body.threshold_percent.unwrap_or(15);
    let target_secs = body.target_seconds.unwrap_or(900);
    let force = body.force.unwrap_or(false);

    match state
        .continuity
        .schedule_smart_guard(kind, action, threshold, target_secs, force)
    {
        Ok(_) => api_ok(StatusCode::OK, build_full_status(&state, is_local)),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "SMART_GUARD_FAILED", e),
    }
}

async fn post_power_smart_guard_cancel(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_local = matches!(caller, CallerAuth::LocalConsole);
    state.continuity.cancel_smart_guard();
    api_ok(StatusCode::OK, build_full_status(&state, is_local))
}

async fn post_power_abort(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_local = matches!(caller, CallerAuth::LocalConsole);
    match state.continuity.abort() {
        Ok(_) => api_ok(StatusCode::OK, build_full_status(&state, is_local)),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, "ABORT_FAILED", e),
    }
}

#[derive(Deserialize)]
struct AwakeRequest {
    enabled: bool,
}

async fn post_power_awake(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<AwakeRequest>,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_local = matches!(caller, CallerAuth::LocalConsole);
    state.continuity.set_awake_mode(body.enabled);
    api_ok(StatusCode::OK, build_full_status(&state, is_local))
}

async fn get_clipboard(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let snapshot = state.continuity.clipboard_snapshot();
    match state.continuity.get_clipboard_text() {
        Ok(text) => api_ok(
            StatusCode::OK,
            json!({
                "text": text,
                "snapshot": snapshot
            }),
        ),
        Err(e) => api_err(StatusCode::FORBIDDEN, "CLIPBOARD_SECRET_BLOCKED", e),
    }
}

#[derive(Deserialize)]
struct ClipboardRequest {
    text: String,
}

async fn post_clipboard(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<ClipboardRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state.continuity.set_clipboard_text(&body.text) {
        Ok(()) => api_ok(
            StatusCode::OK,
            json!({
                "ok": true,
                "snapshot": state.continuity.clipboard_snapshot()
            }),
        ),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, "CLIPBOARD_WRITE_ERR", e),
    }
}

async fn post_clipboard_clear(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    state.continuity.clear_clipboard_history();
    api_ok(
        StatusCode::OK,
        json!({
            "cleared": true,
            "snapshot": state.continuity.clipboard_snapshot()
        }),
    )
}

#[derive(Deserialize)]
struct ClipboardPrivacyPauseRequest {
    paused: bool,
    duration_secs: Option<u64>,
}

async fn post_clipboard_privacy_pause(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<ClipboardPrivacyPauseRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let snapshot = state
        .continuity
        .set_clipboard_privacy_pause(body.paused, body.duration_secs);
    api_ok(StatusCode::OK, json!({ "snapshot": snapshot }))
}

#[derive(Deserialize)]
struct ShareDropRequest {
    content: Option<String>,
    text: Option<String>,
    url: Option<String>,
    open_if_url: Option<bool>,
}

async fn post_share_drop(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<ShareDropRequest>,
) -> Response {
    if state.security.is_panic_locked() {
        return api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "PANIC_LOCKED",
            "تم إيقاف المشاركة السريعة بسبب تفعيل القفل الطارئ.",
        );
    }
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let raw = body
        .content
        .or(body.text)
        .or(body.url)
        .unwrap_or_default();
    let open_if_url = body.open_if_url.unwrap_or(false);
    match state.continuity.handle_share_drop(&raw, open_if_url) {
        Ok(outcome) => api_ok(
            StatusCode::OK,
            json!({
                "drop": outcome,
                "snapshot": state.continuity.clipboard_snapshot()
            }),
        ),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "UNSAFE_URI_SCHEME", e),
    }
}

#[derive(Deserialize)]
struct VoiceToCursorRequest {
    text: String,
    lang: Option<String>,
}

async fn post_voice_to_cursor(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<VoiceToCursorRequest>,
) -> Response {
    if state.security.is_panic_locked() {
        return api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "PANIC_LOCKED",
            "تم إيقاف الإملاء الصوتي بسبب تفعيل القفل الطارئ.",
        );
    }
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let caller_id = caller_id_of(&caller);
    let raw_lang = body.lang.as_deref().unwrap_or("ar-EG").trim();
    let lang = if raw_lang.eq_ignore_ascii_case("en-US") {
        "en-US"
    } else {
        "ar-EG"
    };

    match state.input.voice_to_cursor(&body.text) {
        Ok(chars) => {
            state.security.audit(
                "VOICE_TO_CURSOR_OK",
                Some(peer_addr.ip()),
                Some(&caller_id),
                &format!("lang={lang} chars={chars}"),
            );
            api_ok(
                StatusCode::OK,
                json!({
                    "typed": true,
                    "chars": chars,
                    "lang": lang
                }),
            )
        }
        Err(VoiceInputError::Empty) => api_err(
            StatusCode::BAD_REQUEST,
            "EMPTY_VOICE_TEXT",
            "النص الصوتي المرسل فارغ.",
        ),
        Err(VoiceInputError::ForbiddenProcess(proc_name)) => {
            state.security.audit(
                "VOICE_TO_CURSOR_BLOCKED_PROCESS",
                Some(peer_addr.ip()),
                Some(&caller_id),
                &format!("target={proc_name}"),
            );
            api_err(
                StatusCode::FORBIDDEN,
                "FORBIDDEN_TARGET_PROCESS",
                format!("محظور الإملاء الصوتي داخل نافذة نظام أو طرفية محمية ({proc_name})."),
            )
        }
    }
}

#[derive(Deserialize)]
struct OpenUrlRequest {
    url: String,
}

async fn post_open_url(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<OpenUrlRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state.continuity.open_url_on_pc(&body.url) {
        Ok(url) => api_ok(StatusCode::OK, json!({ "url": url })),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "INVALID_URL", e),
    }
}

async fn get_scratchpad(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state.continuity.get_scratchpad() {
        Ok(data) => api_ok(StatusCode::OK, data),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, "SCRATCHPAD_READ_ERR", e),
    }
}

#[derive(Deserialize)]
struct ScratchpadPutRequest {
    content: String,
}

async fn put_scratchpad(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<ScratchpadPutRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state.continuity.save_scratchpad(&body.content) {
        Ok(data) => api_ok(StatusCode::OK, data),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "SCRATCHPAD_WRITE_ERR", e),
    }
}

// =============================================================================
// Input, Media & Stream Deck Endpoints
// =============================================================================

async fn post_input(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let kind = body.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    match state.input.handle_input_control(kind, &body) {
        Ok(()) => api_ok(StatusCode::OK, json!({ "dispatched": true })),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "INVALID_INPUT", e),
    }
}

#[derive(Deserialize)]
struct MediaRequest {
    command: String,
}

async fn post_media(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<MediaRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state.input.trigger_remote_command(&body.command) {
        Ok(res) => {
            if body.command == "screen_off" {
                state.continuity.record_screen_off_event();
            }
            api_ok(StatusCode::OK, res)
        }
        Err(e) => api_err(StatusCode::BAD_REQUEST, "INVALID_MEDIA_COMMAND", e),
    }
}

async fn get_deck(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    api_ok(StatusCode::OK, state.deck.get_config())
}

async fn put_deck(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(cfg): Json<DeckConfig>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state.deck.save_config(cfg) {
        Ok(saved) => api_ok(StatusCode::OK, saved),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "INVALID_DECK_CONFIG", e),
    }
}

#[derive(Deserialize)]
struct DeckRunRequest {
    preset: Option<String>,
    button_id: Option<String>,
}

async fn post_deck_run(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<DeckRunRequest>,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_local = matches!(caller, CallerAuth::LocalConsole);

    let res = if let Some(btn_id) = body.button_id.as_deref().filter(|s| !s.trim().is_empty()) {
        state
            .deck
            .run_deck_button(btn_id, &state.continuity, &state.input)
    } else if let Some(preset) = body.preset.as_deref().filter(|s| !s.trim().is_empty()) {
        state
            .deck
            .run_macro(preset, &state.continuity, &state.input)
    } else {
        Err("يجب تحديد preset أو button_id لتنفيذ الإجراء.".to_string())
    };

    match res {
        Ok(message) => api_ok(
            StatusCode::OK,
            json!({
                "message": message,
                "status": build_full_status(&state, is_local)
            }),
        ),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "DECK_RUN_FAILED", e),
    }
}

// =============================================================================
// Telemetry, Safe Process Killer, Pomodoro & Reports
// =============================================================================

async fn get_telemetry(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let lan_ip = state
        .security
        .active_lan_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    api_ok(StatusCode::OK, &*state.telemetry.snapshot(lan_ip))
}

async fn get_telemetry_export(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }

    let formats: Vec<&str> = raw_query
        .as_deref()
        .unwrap_or_default()
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter_map(|(key, value)| (key == "format").then_some(value))
        .collect();
    if formats.len() != 1 || !matches!(formats[0], "csv" | "json") {
        return api_err(
            StatusCode::BAD_REQUEST,
            "INVALID_FORMAT",
            "صيغة التصدير غير صالحة؛ استخدم format=csv أو format=json.",
        );
    }

    let (body, content_type, filename) = if formats[0] == "csv" {
        (
            crate::telemetry::performance_samples_csv(&state.telemetry.performance_history()),
            "text/csv; charset=utf-8",
            "jisr-telemetry.csv",
        )
    } else {
        let body = serde_json::to_string(&state.telemetry.performance_history())
            .unwrap_or_else(|_| "[]".to_string());
        (
            body,
            "application/json; charset=utf-8",
            "jisr-telemetry.json",
        )
    };
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = StatusCode::OK;
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static(if filename == "jisr-telemetry.csv" {
            "attachment; filename=\"jisr-telemetry.csv\""
        } else {
            "attachment; filename=\"jisr-telemetry.json\""
        }),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

async fn post_kill_process(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(pid): Path<u32>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state.telemetry.kill_process(pid) {
        Ok(killed_name) => {
            state.security.audit(
                "PROCESS_KILLED",
                Some(peer_addr.ip()),
                None,
                &format!("pid={pid} name={killed_name}"),
            );
            api_ok(
                StatusCode::OK,
                json!({
                    "pid": pid,
                    "killed_name": killed_name
                }),
            )
        }
        Err(KillError::ForbiddenCritical(name)) => api_err(
            StatusCode::FORBIDDEN,
            "FORBIDDEN_CRITICAL_PROCESS",
            format!("محظور إنهاء عملية نظام حرجة: {name}"),
        ),
        Err(KillError::NotFound(missing_pid)) => api_err(
            StatusCode::NOT_FOUND,
            "PROCESS_NOT_FOUND",
            format!("العملية رقم {missing_pid} غير موجودة."),
        ),
        Err(KillError::Failed(msg)) => {
            api_err(StatusCode::INTERNAL_SERVER_ERROR, "PROCESS_KILL_FAILED", msg)
        }
    }
}

async fn get_pomodoro(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    api_ok(StatusCode::OK, state.telemetry.get_pomodoro())
}

#[derive(Deserialize)]
struct PomodoroRequest {
    action: String,
    focus_minutes: Option<u32>,
    break_minutes: Option<u32>,
}

async fn post_pomodoro(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<PomodoroRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    match state
        .telemetry
        .control_pomodoro(&body.action, body.focus_minutes, body.break_minutes)
    {
        Ok(pomo) => api_ok(StatusCode::OK, pomo),
        Err(e) => api_err(StatusCode::BAD_REQUEST, "POMODORO_ERROR", e),
    }
}

async fn get_report_html(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let status = state.continuity.get_status();
    let lan_ip = state
        .security
        .active_lan_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let telemetry = state.telemetry.snapshot(lan_ip);
    let html = build_report_html(&status, &telemetry, state.security.is_lan_active());
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        html,
    )
        .into_response()
}

async fn get_report_pdf(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let status = state.continuity.get_status();
    let lan_ip = state
        .security
        .active_lan_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let telemetry = state.telemetry.snapshot(lan_ip);
    let include_ai = extract_query_param(raw_query.as_deref(), "ai")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let ai_summary = if include_ai {
        state
            .ai_brain
            .summarize_for_pdf_report(&status, &telemetry)
            .await
    } else {
        None
    };
    match render_report_pdf(
        &status,
        &telemetry,
        state.security.is_lan_active(),
        ai_summary.as_deref(),
    ) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/pdf"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"jisr-health-report.pdf\"",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, "PDF_RENDER_FAILED", e),
    }
}

// =============================================================================
// WebSocket Endpoints (15s Single-Use IP+Device-Bound Ticket + Strict Origin)
// =============================================================================

fn extract_ticket_from_raw_query(raw: Option<&str>) -> String {
    let Some(q) = raw else {
        return String::new();
    };
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "ticket" {
                return v.trim().to_string();
            }
        }
    }
    String::new()
}

fn verify_ws_upgrade(
    state: &AppState,
    peer_ip: IpAddr,
    headers: &HeaderMap,
    raw_query: Option<&str>,
) -> Result<String, Response> {
    if !peer_ip.is_loopback() && state.security.policy().network.enforce_rfc1918_only {
        let allowed_rfc1918 = match peer_ip {
            IpAddr::V4(v4) => SecurityManager::validate_rfc1918_ipv4(v4),
            IpAddr::V6(_) => false,
        };
        if !allowed_rfc1918 {
            return Err(api_err(
                StatusCode::FORBIDDEN,
                "FORBIDDEN_PEER",
                "Non-RFC1918 peer address rejected.",
            ));
        }
    }

    let origin_hdr = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    let host_hdr = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let lan_ip = state.security.active_lan_ip();
    let port = state.tray_flags.http_port.load(Ordering::SeqCst);

    if !state
        .security
        .is_allowed_ws_origin(origin_hdr, host_hdr, lan_ip, port)
    {
        return Err(api_err(
            StatusCode::FORBIDDEN,
            "FORBIDDEN_WS_ORIGIN",
            "WebSocket connection requires a valid non-null same-origin header.",
        ));
    }

    let raw_ticket = extract_ticket_from_raw_query(raw_query);
    state
        .security
        .consume_ws_ticket(peer_ip, &raw_ticket)
        .map_err(auth_err_response)
}

async fn ws_telemetry(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    let device_id = match verify_ws_upgrade(&state, peer_addr.ip(), &headers, raw_query.as_deref()) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    ws.on_upgrade(move |socket| handle_ws_telemetry(socket, state, device_id))
}

async fn handle_ws_telemetry(mut socket: WebSocket, state: AppState, device_id: String) {
    let mut panic_rx = state.security.subscribe_panic();
    let mut rev_rx = state.security.subscribe_revocations();
    let mut telemetry_rx = state.telemetry.subscribe();

    let lan_ip = state
        .security
        .active_lan_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let initial = state.telemetry.snapshot(lan_ip);
    if let Ok(text) = serde_json::to_string(&*initial) {
        if socket.send(Message::Text(text)).await.is_err() {
            return;
        }
    }

    loop {
        tokio::select! {
            _ = panic_rx.recv() => {
                let _ = socket.send(Message::Close(None)).await;
                break;
            }
            rev = rev_rx.recv() => {
                if matches!(rev, Ok(None)) || matches!(&rev, Ok(Some(id)) if id == &device_id) {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            }
            res = telemetry_rx.recv() => {
                match res {
                    Ok(snap) => {
                        if let Ok(text) = serde_json::to_string(&*snap) {
                            if socket.send(Message::Text(text)).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn ws_input(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    let device_id = match verify_ws_upgrade(&state, peer_addr.ip(), &headers, raw_query.as_deref()) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    ws.on_upgrade(move |socket| handle_ws_input(socket, state, device_id))
}

async fn handle_ws_input(mut socket: WebSocket, state: AppState, device_id: String) {
    let mut panic_rx = state.security.subscribe_panic();
    let mut rev_rx = state.security.subscribe_revocations();

    loop {
        tokio::select! {
            _ = panic_rx.recv() => {
                let _ = socket.send(Message::Close(None)).await;
                break;
            }
            rev = rev_rx.recv() => {
                if matches!(rev, Ok(None)) || matches!(&rev, Ok(Some(id)) if id == &device_id) {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Binary(data))) => {
                        let _ = state.input.handle_binary_frame(&data);
                    }
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                            if let Some(kind) = val.get("kind").and_then(|v| v.as_str()) {
                                let _ = state.input.handle_input_control(kind, &val);
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

// =============================================================================
// Wave 2 Real-Time Engines: AudioRelay, Streaming Files & Net-Bridge
// =============================================================================

async fn get_audio_devices(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let capture_devices = list_audio_output_devices();
    let (uplink_devices, virtual_cable_detected) = list_uplink_devices();
    api_ok(
        StatusCode::OK,
        json!({
            "capture_devices": capture_devices,
            "uplink_devices": uplink_devices,
            "virtual_cable_detected": virtual_cable_detected
        }),
    )
}

async fn get_audio_status(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    api_ok(StatusCode::OK, state.audio.status())
}

#[derive(Deserialize)]
struct AudioStatusUpdateRequest {
    enabled: Option<bool>,
    auto_dim: Option<bool>,
    speaker_mode: Option<String>,
    codec: Option<String>,
    latency_preset: Option<String>,
    device_name: Option<String>,
}

async fn post_audio_status(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<AudioStatusUpdateRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let speaker_arg = body.speaker_mode.clone().or_else(|| {
        body.auto_dim.map(|d| {
            if d {
                "dim_1_percent".to_string()
            } else {
                "keep".to_string()
            }
        })
    });
    let dev_arg = body.device_name.as_ref().map(|d| {
        let t = d.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("default") {
            None
        } else {
            Some(t)
        }
    });

    if let Err(e) = state.audio.configure(
        dev_arg,
        body.codec.as_deref(),
        body.latency_preset.as_deref(),
        speaker_arg.as_deref(),
        "api",
    ) {
        let code = if e.contains("Feedback Loop") {
            "FEEDBACK_LOOP_BLOCKED"
        } else {
            "AUDIO_CONFIG_ERROR"
        };
        return api_err(StatusCode::CONFLICT, code, e);
    }

    if let Some(enabled) = body.enabled {
        if let Err(e) = state.audio.set_enabled(enabled, "api") {
            let code = if e.contains("Feedback Loop") {
                "FEEDBACK_LOOP_BLOCKED"
            } else {
                "AUDIO_ENABLE_BLOCKED"
            };
            return api_err(StatusCode::CONFLICT, code, e);
        }
    }
    api_ok(StatusCode::OK, state.audio.status())
}

async fn get_mic_status(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    api_ok(StatusCode::OK, state.mic.status())
}

#[derive(Deserialize)]
struct MicStatusUpdateRequest {
    enabled: Option<bool>,
    muted: Option<bool>,
    mode: Option<String>,
    sample_rate: Option<u32>,
    gain: Option<f32>,
    noise_gate: Option<f32>,
    target_device: Option<String>,
}

async fn post_mic_status(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<MicStatusUpdateRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let dev_arg = body.target_device.as_ref().map(|d| {
        let t = d.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("default") {
            None
        } else {
            Some(t)
        }
    });
    if let Err(e) = state.mic.configure(
        body.muted,
        body.mode.as_deref(),
        body.sample_rate,
        body.gain,
        body.noise_gate,
        dev_arg,
        "api",
    ) {
        let code = if e.contains("Feedback Loop") {
            "FEEDBACK_LOOP_BLOCKED"
        } else {
            "MIC_CONFIG_ERROR"
        };
        return api_err(StatusCode::CONFLICT, code, e);
    }
    if let Some(enabled) = body.enabled {
        if let Err(e) = state.mic.set_enabled(enabled, "api") {
            let code = if e.contains("Feedback Loop") {
                "FEEDBACK_LOOP_BLOCKED"
            } else {
                "MIC_ENABLE_BLOCKED"
            };
            return api_err(StatusCode::CONFLICT, code, e);
        }
    }
    api_ok(StatusCode::OK, state.mic.status())
}

async fn post_mic_selftest(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    api_ok(StatusCode::OK, state.mic.selftest_device())
}

async fn post_open_folder(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer.ip(), req.headers()) {
        return resp;
    }
    if req.uri().query().is_some() {
        return api_err(StatusCode::BAD_REQUEST, "INVALID_FOLDER", "الطلب لا يقبل معاملات إضافية.");
    }
    let kind = match Json::<FolderKind>::from_request(req, &state).await {
        Ok(Json(kind)) => kind,
        Err(rejection) => {
            return api_err(rejection.status(), "INVALID_FOLDER", "اختار مجلد المستلم أو الإرسال فقط.");
        }
    };
    let files = Arc::clone(&state.files);
    match tokio::task::spawn_blocking(move || files.open_folder(kind)).await {
        Ok(Ok(())) => api_ok(StatusCode::OK, json!({ "launched": true })),
        Ok(Err(OpenFolderError::PanicLocked)) => api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "PANIC_LOCKED",
            "فتح المجلدات متوقف بسبب القفل الطارئ.",
        ),
        Ok(Err(OpenFolderError::Unavailable)) => api_err(
            StatusCode::CONFLICT,
            "FOLDER_UNAVAILABLE",
            "المجلد مش متاح أو مساره اتغيّر. راجع المجلد على الكمبيوتر.",
        ),
        Ok(Err(OpenFolderError::LaunchFailed)) | Err(_) => api_err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "FOLDER_LAUNCH_FAILED",
            "تعذّر فتح المجلد على الكمبيوتر.",
        ),
    }
}

async fn get_files_list(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    api_ok(StatusCode::OK, state.files.snapshot())
}

fn extract_query_param(raw_query: Option<&str>, key: &str) -> Option<String> {
    let q = raw_query?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                let trimmed = v.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

async fn post_files_upload(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    RawQuery(raw_query): RawQuery,
    req: Request,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), req.headers()) {
        return resp;
    }

    let raw_name = req
        .headers()
        .get("x-file-name")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| extract_query_param(raw_query.as_deref(), "name"))
        .unwrap_or_default();

    if raw_name.is_empty() {
        return api_err(
            StatusCode::BAD_REQUEST,
            "INVALID_FILENAME",
            "يجب تحديد اسم الملف عبر X-File-Name أو معامل name.",
        );
    }

    let content_length = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok());

    match state
        .files
        .handle_stream_upload(&raw_name, content_length, req.into_body(), Some(peer_addr.ip()))
        .await
    {
        Ok(entry) => api_ok(
            StatusCode::OK,
            json!({
                "file": entry,
                "snapshot": state.files.snapshot()
            }),
        ),
        Err(UploadError::BadFilename(msg)) => {
            api_err(StatusCode::BAD_REQUEST, "INVALID_FILENAME", msg)
        }
        Err(UploadError::PayloadTooLarge(msg)) => {
            api_err(StatusCode::PAYLOAD_TOO_LARGE, "FILE_TOO_LARGE", msg)
        }
        Err(UploadError::InsufficientStorage(msg)) => {
            api_err(StatusCode::INSUFFICIENT_STORAGE, "INSUFFICIENT_DISK_SPACE", msg)
        }
        Err(UploadError::PanicLocked) => api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "PANIC_LOCKED",
            "تم إيقاف الرفع بسبب القفل الطارئ.",
        ),
        Err(UploadError::IoError(msg)) => {
            api_err(StatusCode::INTERNAL_SERVER_ERROR, "FILE_UPLOAD_FAILED", msg)
        }
    }
}

async fn get_files_download(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(name): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(caller) => caller,
        Err(resp) => return resp,
    };
    let tracking = extract_query_param(query.as_deref(), "transfer")
        .filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|id| (caller_id_of(&caller), id));
    match state
        .files
        .stream_download(&name, Some(peer_addr.ip()), tracking)
        .await
    {
        Ok(resp) => resp,
        Err(DownloadError::BadFilename(msg)) => {
            api_err(StatusCode::BAD_REQUEST, "INVALID_FILENAME", msg)
        }
        Err(DownloadError::NotFound(msg)) => {
            api_err(StatusCode::NOT_FOUND, "FILE_NOT_FOUND", msg)
        }
        Err(DownloadError::IoError(msg)) => api_err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "FILE_DOWNLOAD_FAILED",
            msg,
        ),
    }
}

async fn get_net_bridge(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    api_ok(StatusCode::OK, state.net_bridge.status())
}

#[derive(Deserialize)]
struct NetBridgeUpdateRequest {
    enabled: Option<bool>,
    bind_mode: Option<String>,
}

async fn post_net_bridge(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<NetBridgeUpdateRequest>,
) -> Response {
    if let Err(resp) = require_session_or_console(&state, peer_addr.ip(), &headers) {
        return resp;
    }
    let effective_bind_mode = body
        .bind_mode
        .as_deref()
        .map(|m| m.trim().to_ascii_lowercase())
        .unwrap_or_else(|| state.net_bridge.current_bind_mode());
    if effective_bind_mode == "lan" {
        if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) {
            return resp;
        }
    }
    match state
        .net_bridge
        .configure(body.enabled, body.bind_mode.as_deref(), "api")
    {
        Ok(status) => api_ok(StatusCode::OK, status),
        Err(msg) => api_err(StatusCode::BAD_REQUEST, "NET_BRIDGE_CONFIG_FAILED", msg),
    }
}

async fn ws_audio(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    let device_id = match verify_ws_upgrade(&state, peer_addr.ip(), &headers, raw_query.as_deref()) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if !state.audio.is_enabled() {
        return api_err(
            StatusCode::CONFLICT,
            "AUDIO_RELAY_DISABLED",
            "بث الصوت متوقف حاليًا.",
        );
    }
    ws.on_upgrade(move |socket| handle_ws_audio(socket, state, device_id))
}

async fn handle_ws_audio(mut socket: WebSocket, state: AppState, device_id: String) {
    let mut panic_rx = state.security.subscribe_panic();
    let mut rev_rx = state.security.subscribe_revocations();
    let (_client_guard, mut pcm_rx, mut meta_rx): (
        AudioClientGuard,
        broadcast::Receiver<bytes::Bytes>,
        watch::Receiver<Option<crate::audio_relay::AudioStreamMeta>>,
    ) = state.audio.register_client();

    let mut meta_opt = meta_rx.borrow().clone().filter(|m| m.sample_rate > 0);
    if meta_opt.is_none() {
        let wait_fut = async {
            loop {
                tokio::select! {
                    _ = panic_rx.recv() => return None,
                    rev = rev_rx.recv() => {
                        if matches!(rev, Ok(None)) || matches!(&rev, Ok(Some(id)) if id == &device_id) {
                            return None;
                        }
                    }
                    chg = meta_rx.changed() => {
                        if chg.is_err() {
                            return None;
                        }
                        if let Some(m) = meta_rx.borrow().clone().filter(|m| m.sample_rate > 0) {
                            return Some(m);
                        }
                    }
                }
            }
        };
        meta_opt = tokio::time::timeout(std::time::Duration::from_secs(2), wait_fut)
            .await
            .ok()
            .flatten();
    }

    let Some(meta) = meta_opt else {
        let err_msg = json!({
            "type": "error",
            "code": "AUDIO_NOT_READY",
            "message": "تعذر تشغيل التقاط صوت النظام."
        });
        let _ = socket.send(Message::Text(err_msg.to_string())).await;
        let _ = socket.send(Message::Close(None)).await;
        return;
    };

    let meta_msg = json!({
        "type": "meta",
        "sample_rate": meta.sample_rate,
        "channels": meta.channels,
        "format": meta.format,
        "codec": meta.codec,
        "frame_ms": meta.frame_ms,
        "latency_preset": meta.latency_preset,
        "target_lead_ms": meta.target_lead_ms,
        "max_lead_ms": meta.max_lead_ms,
        "speaker_mode": meta.speaker_mode,
        "auto_dim": meta.auto_dim,
    });
    if socket.send(Message::Text(meta_msg.to_string())).await.is_err() {
        return;
    }

    let mut stats_tick = tokio::time::interval(std::time::Duration::from_millis(250));

    loop {
        tokio::select! {
            _ = panic_rx.recv() => {
                let _ = socket.send(Message::Close(None)).await;
                break;
            }
            rev = rev_rx.recv() => {
                if matches!(rev, Ok(None)) || matches!(&rev, Ok(Some(id)) if id == &device_id) {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            }
            _ = stats_tick.tick() => {
                let st = state.audio.status();
                let stats_msg = json!({
                    "type": "stats",
                    "vu_level": st.vu_level,
                    "bitrate_kbps": st.bitrate_kbps,
                    "dropped_frames": st.dropped_frames,
                    "codec": st.codec,
                    "latency_preset": st.latency_preset,
                    "speaker_mode": st.speaker_mode,
                });
                if socket.send(Message::Text(stats_msg.to_string())).await.is_err() {
                    break;
                }
            }
            chg = meta_rx.changed() => {
                if chg.is_err() {
                    break;
                }
                let maybe_updated = meta_rx.borrow().clone().filter(|m| m.sample_rate > 0);
                if let Some(updated) = maybe_updated {
                    let msg = json!({
                        "type": "meta",
                        "sample_rate": updated.sample_rate,
                        "channels": updated.channels,
                        "format": updated.format,
                        "codec": updated.codec,
                        "frame_ms": updated.frame_ms,
                        "latency_preset": updated.latency_preset,
                        "target_lead_ms": updated.target_lead_ms,
                        "max_lead_ms": updated.max_lead_ms,
                        "speaker_mode": updated.speaker_mode,
                        "auto_dim": updated.auto_dim,
                    });
                    if socket.send(Message::Text(msg.to_string())).await.is_err() {
                        break;
                    }
                } else if !state.audio.is_enabled() {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            }
            res = pcm_rx.recv() => {
                match res {
                    Ok(chunk) => {
                        if socket.send(Message::Binary(chunk.to_vec())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        state.audio.record_dropped_frames(skipped);
                        continue;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn ws_mic(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    let device_id = match verify_ws_upgrade(&state, peer_addr.ip(), &headers, raw_query.as_deref()) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if !state.mic.is_enabled() {
        return api_err(
            StatusCode::CONFLICT,
            "MIC_DISABLED",
            "مايك التابلت مقفول (Zero-Ghost-Mic). يجب التفعيل الصريح أولاً.",
        );
    }
    ws.on_upgrade(move |socket| handle_ws_mic(socket, state, device_id))
}

async fn handle_ws_mic(mut socket: WebSocket, state: AppState, device_id: String) {
    let mut panic_rx = state.security.subscribe_panic();
    let mut rev_rx = state.security.subscribe_revocations();
    let _mic_guard = match state.mic.register_client() {
        Ok(g) => g,
        Err(err) => {
            let msg = json!({
                "type": "error",
                "code": "MIC_BUSY_OR_DISABLED",
                "message": err
            });
            let _ = socket.send(Message::Text(msg.to_string())).await;
            let _ = socket.send(Message::Close(None)).await;
            return;
        }
    };

    let init_msg = json!({
        "type": "ready",
        "status": state.mic.status()
    });
    if socket.send(Message::Text(init_msg.to_string())).await.is_err() {
        return;
    }

    let mut vu_tick = tokio::time::interval(std::time::Duration::from_millis(120));

    loop {
        tokio::select! {
            _ = panic_rx.recv() => {
                let _ = socket.send(Message::Close(None)).await;
                break;
            }
            rev = rev_rx.recv() => {
                if matches!(rev, Ok(None)) || matches!(&rev, Ok(Some(id)) if id == &device_id) {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            }
            _ = vu_tick.tick() => {
                if !state.mic.is_enabled() {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
                let st = state.mic.status();
                let msg = json!({
                    "type": "vu",
                    "vu_level": st.vu_level,
                    "live": st.live,
                    "muted": st.muted
                });
                if socket.send(Message::Text(msg.to_string())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Binary(data))) => {
                        if state.mic.ingest_binary_frame(&data).is_err() && !state.mic.is_enabled() {
                            let _ = socket.send(Message::Close(None)).await;
                            break;
                        }
                    }
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                            let typ = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                            if typ == "stop" {
                                let _ = socket.send(Message::Close(None)).await;
                                break;
                            } else if typ == "mute" {
                                let muted = val.get("muted").and_then(|v| v.as_bool());
                                let _ = state.mic.configure(muted, None, None, None, None, None, "ws_mic");
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn ws_files(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    let device_id = match verify_ws_upgrade(&state, peer_addr.ip(), &headers, raw_query.as_deref()) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    ws.on_upgrade(move |socket| handle_ws_files(socket, state, device_id))
}

async fn handle_ws_files(mut socket: WebSocket, state: AppState, device_id: String) {
    let mut panic_rx = state.security.subscribe_panic();
    let mut rev_rx = state.security.subscribe_revocations();
    let mut files_rx = state.files.subscribe();

    let snap = state.files.snapshot();
    let initial = FileWsEvent::Snapshot {
        drops: snap.drops,
        send: snap.send,
    };
    if let Ok(text) = serde_json::to_string(&initial) {
        if socket.send(Message::Text(text)).await.is_err() {
            return;
        }
    }

    loop {
        tokio::select! {
            _ = panic_rx.recv() => {
                let _ = socket.send(Message::Close(None)).await;
                break;
            }
            rev = rev_rx.recv() => {
                if matches!(rev, Ok(None)) || matches!(&rev, Ok(Some(id)) if id == &device_id) {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            }
            res = files_rx.recv() => {
                match res {
                    Ok(FileWsEvent::DownloadProgress { device_id: owner, .. })
                        if owner != device_id => continue,
                    Ok(ev) => {
                        if let Ok(text) = serde_json::to_string(&ev) {
                            if socket.send(Message::Text(text)).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn ws_clipboard(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    let device_id = match verify_ws_upgrade(&state, peer_addr.ip(), &headers, raw_query.as_deref()) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    ws.on_upgrade(move |socket| handle_ws_clipboard(socket, state, device_id))
}

async fn handle_ws_clipboard(mut socket: WebSocket, state: AppState, device_id: String) {
    let mut panic_rx = state.security.subscribe_panic();
    let mut rev_rx = state.security.subscribe_revocations();
    let mut clip_rx = state.continuity.subscribe_clipboard();

    let initial = ClipboardWsEvent::Snapshot(state.continuity.clipboard_snapshot());
    if let Ok(text) = serde_json::to_string(&initial) {
        if socket.send(Message::Text(text)).await.is_err() {
            return;
        }
    }

    loop {
        tokio::select! {
            _ = panic_rx.recv() => {
                let _ = socket.send(Message::Close(None)).await;
                break;
            }
            rev = rev_rx.recv() => {
                if matches!(rev, Ok(None)) || matches!(&rev, Ok(Some(id)) if id == &device_id) {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            }
            res = clip_rx.recv() => {
                match res {
                    Ok(ev) => {
                        if let Ok(text) = serde_json::to_string(&ev) {
                            if socket.send(Message::Text(text)).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

// =============================================================================
// Wave 2 AI Orchestrator & Local MCP HTTP Transport
// =============================================================================

#[derive(Deserialize)]
struct AiCommandRequest {
    prompt: String,
}

#[derive(Deserialize)]
struct AiConfirmRequest {
    confirm_nonce: String,
}

fn ai_err_response(err: AiError) -> Response {
    match err {
        AiError::BadInput(msg) => api_err(StatusCode::BAD_REQUEST, "AI_BAD_INPUT", msg),
        AiError::PanicLocked => api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "PANIC_LOCKED",
            "تم إيقاف أوامر الذكاء الاصطناعي بسبب تفعيل القفل الطارئ.",
        ),
        AiError::InvalidOrExpiredNonce(msg) => {
            api_err(StatusCode::BAD_REQUEST, "INVALID_CONFIRM_NONCE", msg)
        }
        AiError::ProcessMismatch(msg) => {
            api_err(StatusCode::CONFLICT, "PROCESS_IDENTITY_MISMATCH", msg)
        }
        AiError::ExecutionFailed(msg) => {
            api_err(StatusCode::BAD_REQUEST, "AI_EXECUTION_FAILED", msg)
        }
    }
}

#[derive(Deserialize)]
struct AiProvidersUpdateRequest {
    providers: Vec<AiProviderDraft>,
    primary_id: Option<String>,
    fallback_id: Option<String>,
}

async fn get_ai_providers(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) { return resp; }
    let (providers, primary_id, fallback_id) = state.ai_brain.ai_provider_summaries();
    api_ok(StatusCode::OK, json!({ "providers": providers, "primary_id": primary_id, "fallback_id": fallback_id }))
}

async fn put_ai_providers(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<AiProvidersUpdateRequest>,
) -> Response {
    let csrf_ok = headers.get("x-jisr-client").and_then(|v| v.to_str().ok()).map(|v| v.trim() == "1").unwrap_or(false);
    if !csrf_ok { return api_err(StatusCode::FORBIDDEN, "MISSING_CSRF_HEADER", "يلزم ترويسة الحماية X-Jisr-Client: 1."); }
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) { return resp; }
    match state.ai_brain.update_ai_providers(body.providers, body.primary_id, body.fallback_id) {
        Ok(()) => {
            let (providers, primary_id, fallback_id) = state.ai_brain.ai_provider_summaries();
            api_ok(StatusCode::OK, json!({ "message": "تم حفظ إعدادات المزودين وتحديثها فورًا.", "providers": providers, "primary_id": primary_id, "fallback_id": fallback_id }))
        }
        Err(message) => api_err(StatusCode::BAD_REQUEST, "AI_PROVIDER_INVALID", message),
    }
}

async fn post_test_ai_provider(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(draft): Json<AiProviderDraft>,
) -> Response {
    let csrf_ok = headers.get("x-jisr-client").and_then(|v| v.to_str().ok()).map(|v| v.trim() == "1").unwrap_or(false);
    if !csrf_ok { return api_err(StatusCode::FORBIDDEN, "MISSING_CSRF_HEADER", "يلزم ترويسة الحماية X-Jisr-Client: 1."); }
    if let Err(resp) = require_local_console(&state, peer_addr.ip(), &headers) { return resp; }
    match state.ai_brain.test_ai_provider(draft).await {
        Ok(message) => api_ok(StatusCode::OK, json!({ "success": true, "message": message })),
        Err(message) => api_ok(StatusCode::OK, json!({ "success": false, "message": message })),
    }
}

async fn post_ai_command(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<AiCommandRequest>,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let caller_id = match caller {
        CallerAuth::LocalConsole => "local_console".to_string(),
        CallerAuth::Device(dev) => dev.id,
    };

    // The AI brain receives only the existing safe file-cage manager; no shell runner is exposed.
    state.ai_brain.set_file_manager(Arc::clone(&state.files));
    match state
        .ai_brain
        .handle_prompt(&caller_id, &body.prompt, Some(peer_addr.ip()))
        .await
    {
        Ok(res) => api_ok(StatusCode::OK, res),
        Err(err) => ai_err_response(err),
    }
}

async fn post_ai_confirm(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<AiConfirmRequest>,
) -> Response {
    let caller = match require_session_or_console(&state, peer_addr.ip(), &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let caller_id = match caller {
        CallerAuth::LocalConsole => "local_console".to_string(),
        CallerAuth::Device(dev) => dev.id,
    };

    match state
        .ai_brain
        .confirm_action(&caller_id, &body.confirm_nonce, Some(peer_addr.ip()))
    {
        Ok(res) => api_ok(StatusCode::OK, res),
        Err(err) => ai_err_response(err),
    }
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, token) = raw.split_once(' ')?;
    if scheme.eq_ignore_ascii_case("bearer") {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    None
}

async fn post_mcp(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    req: Request,
) -> Response {
    let headers = req.headers();
    let peer_ip = peer_addr.ip();
    let has_origin = headers.get(header::ORIGIN).is_some();

    let caller_id = if has_origin {
        if state.security.policy().auth.require_csrf_header {
            let csrf_ok = headers
                .get("x-jisr-client")
                .and_then(|v| v.to_str().ok())
                .map(|v| v.trim() == "1")
                .unwrap_or(false);
            if !csrf_ok {
                return api_err(
                    StatusCode::FORBIDDEN,
                    "MISSING_CSRF_HEADER",
                    "Missing X-Jisr-Client: 1 CSRF protection header.",
                );
            }
        }
        match require_session_or_console(&state, peer_ip, headers) {
            Ok(CallerAuth::LocalConsole) => "local_console".to_string(),
            Ok(CallerAuth::Device(dev)) => dev.id,
            Err(resp) => {
                if let Some(bearer) = extract_bearer_token(headers) {
                    match state.security.authenticate_bearer_token(peer_ip, bearer) {
                        Ok(id) => id,
                        Err(err) => return auth_err_response(err),
                    }
                } else {
                    return resp;
                }
            }
        }
    } else {
        // Missing Origin (headless/native MCP client): strictly forbid Cookie auth;
        // accept ONLY Authorization: Bearer <token> or X-Jisr-Console: <token> on loopback.
        if let Some(bearer) = extract_bearer_token(headers) {
            match state.security.authenticate_bearer_token(peer_ip, bearer) {
                Ok(id) => id,
                Err(err) => return auth_err_response(err),
            }
        } else if let Some(console_hdr) = headers
            .get("x-jisr-console")
            .and_then(|v| v.to_str().ok())
        {
            if let Err(retry_after_secs) = state.security.check_rate_limit(peer_ip) {
                return auth_err_response(AuthError::RateLimited { retry_after_secs });
            }
            if peer_ip.is_loopback()
                && ct_eq_str(console_hdr.trim(), state.security.local_console_token())
            {
                "local_console".to_string()
            } else {
                state.security.audit(
                    "MCP_CONSOLE_AUTH_FAILED",
                    Some(peer_ip),
                    None,
                    "Invalid X-Jisr-Console header on POST /mcp",
                );
                if let Some(retry_after_secs) =
                    state.security.record_auth_failure(peer_ip, "mcp_console")
                {
                    return auth_err_response(AuthError::RateLimited { retry_after_secs });
                }
                return auth_err_response(AuthError::Unauthorized);
            }
        } else if headers.get(header::COOKIE).is_some() {
            return api_err(
                StatusCode::UNAUTHORIZED,
                "COOKIE_AUTH_FORBIDDEN",
                "Cookie authentication is not allowed on POST /mcp without Origin; use Authorization: Bearer <token>.",
            );
        } else {
            return auth_err_response(AuthError::Unauthorized);
        }
    };

    let body_bytes = match to_bytes(req.into_body(), 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => {
            return api_err(
                StatusCode::PAYLOAD_TOO_LARGE,
                "MCP_PAYLOAD_TOO_LARGE",
                "MCP request body exceeds 1 MiB limit.",
            );
        }
    };
    let Ok(body_str) = std::str::from_utf8(&body_bytes) else {
        return api_err(
            StatusCode::BAD_REQUEST,
            "MCP_INVALID_UTF8",
            "MCP request body must be valid UTF-8 JSON.",
        );
    };

    match state
        .mcp
        .handle_raw_request(body_str, Some(peer_ip), Some(&caller_id))
        .await
    {
        McpDispatchOutcome::Notification => (StatusCode::ACCEPTED, Body::empty()).into_response(),
        McpDispatchOutcome::Response(val) => (StatusCode::OK, Json(val)).into_response(),
    }
}
