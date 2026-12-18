//! Zero-Knowledge BYOK AI Orchestrator (`src/ai_brain.rs`):
//! - Pre-compiled `regex::Regex` scrubber via `OnceLock` (paths, emails, JWTs, Bearer tokens, API keys, long numbers)
//! - Ephemeral RAM-only Process Aliasing (`proc_1` -> `(pid, name)`); outbound payloads carry only `proc_N`, CPU%, RAM MB
//! - Strict `enum SafeCommand` whitelist with ZERO raw shell execution
//! - 128-bit single-use `confirm_nonce` (30s TTL) bound to `caller_id` via `hmac::Hmac<Sha256>` + `subtle::ConstantTimeEq`
//! - PID-reuse guard binding `(pid, expected_process_name)` inside `PendingAiAction` and re-verifying live OS process name
//! - BYOK `reqwest::Client` (`15s` timeout, rustls `ring`) with defensive markdown fence stripping & Arabic offline fallback
//! - ASCII-safe `summarize_for_pdf_report` for `GET /api/v1/reports/pdf?ai=1`

use crate::continuity::{ContinuityManager, PowerStatus};
use crate::deck::DeckManager;
use crate::files::FileCageManager;
use crate::input::InputController;
use crate::security::{ct_eq_str, random_hex_128, SecurityManager};
use crate::telemetry::{KillError, TelemetryHub, TelemetrySnapshot};
use hmac::{Hmac, Mac};
use rand::rngs::OsRng;
use rand::RngCore;
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use sysinfo::{Pid, ProcessesToUpdate, System};

type HmacSha256 = Hmac<Sha256>;

const MAX_PENDING_ACTIONS: usize = 64;
const MAX_PROMPT_CHARS: usize = 4000;
const AI_HTTP_TIMEOUT_SECS: u64 = 15;

struct ScrubRegexes {
    jwt: Regex,
    bearer: Regex,
    api_key: Regex,
    password_kv: Regex,
    email: Regex,
    win_path: Regex,
    unc_path: Regex,
    unix_path: Regex,
    long_num: Regex,
}

static SCRUB_REGEXES: OnceLock<ScrubRegexes> = OnceLock::new();

fn scrub_regexes() -> &'static ScrubRegexes {
    SCRUB_REGEXES.get_or_init(|| ScrubRegexes {
        jwt: Regex::new(
            r"(?-u:\b)eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}(?-u:\b)",
        )
        .expect("valid jwt regex"),
        bearer: Regex::new(r"(?-u:\b)[Bb][Ee][Aa][Rr][Ee][Rr][ \t\r\n]+[A-Za-z0-9._~+/=-]{6,}")
            .expect("valid bearer regex"),
        api_key: Regex::new(
            r"(?-u:\b)(?:sk-[A-Za-z0-9_-]{6,}|gsk_[A-Za-z0-9_-]{6,}|or-[A-Za-z0-9_-]{6,}|ghp_[A-Za-z0-9]{6,}|gho_[A-Za-z0-9]{6,}|github_pat_[A-Za-z0-9_]{8,}|AIza[0-9A-Za-z_-]{10,}|xoxb-[0-9A-Za-z-]{8,}|glpat-[0-9A-Za-z_-]{8,})(?-u:\b)",
        )
        .expect("valid api key regex"),
        password_kv: Regex::new(
            r#"(?-u:\b)(?i-u:password|passwd|pwd|secret|api[_-]?key|access[_-]?token)[ \t]*([:=])[ \t]*([^ \t\r\n,;'"`]{3,})"#,
        )
        .expect("valid password kv regex"),
        email: Regex::new(r"(?-u:\b)[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}(?-u:\b)")
            .expect("valid email regex"),
        win_path: Regex::new(r#"(^|[ \t\r\n"'(=])([A-Za-z]:[\\/][^ \t\r\n"'<>|*?]*)"#)
            .expect("valid windows path regex"),
        unc_path: Regex::new(
            r#"(^|[ \t\r\n"'(=])(\\\\[^ \t\r\n\\"'<>|*?]+\\[^ \t\r\n"'<>|*?]*)"#,
        )
        .expect("valid unc path regex"),
        unix_path: Regex::new(
            r#"(^|[ \t\r\n"'(=])((?:~|/(?:home|Users|etc|var|tmp|opt|usr|root|mnt|srv|bin|sbin|lib|dev|proc|sys|Volumes|Applications|Library))(?:/[^ \t\r\n"'<>|*?]*)*|(?:/[A-Za-z0-9._-]+){2,}/?)"#,
        )
        .expect("valid unix path regex"),
        long_num: Regex::new(r"(?-u:\b)[0-9]{9,19}(?-u:\b)").expect("valid long num regex"),
    })
}

/// Returns true if `input` matches high-risk secret patterns (JWTs, Bearer tokens, API keys, password assignments).
pub fn contains_sensitive_secret(input: &str) -> bool {
    let rx = scrub_regexes();
    rx.jwt.is_match(input)
        || rx.bearer.is_match(input)
        || rx.api_key.is_match(input)
        || rx.password_kv.is_match(input)
}

/// Scrubs PII, local paths, emails, JWTs, Bearer tokens, API keys, passwords, and sensitive numeric sequences.
pub fn scrub_text(input: &str) -> String {
    let rx = scrub_regexes();
    let s1 = rx.jwt.replace_all(input, "[JWT]");
    let s2 = rx.bearer.replace_all(&s1, "Bearer [TOKEN]");
    let s3 = rx.api_key.replace_all(&s2, "[API_KEY]");
    let s3p = rx.password_kv.replace_all(&s3, "${1}${2}[REDACTED]");
    let s4 = rx.email.replace_all(&s3p, "[EMAIL]");
    let s5 = rx.win_path.replace_all(&s4, "${1}[PATH]");
    let s6 = rx.unc_path.replace_all(&s5, "${1}[PATH]");
    let s7 = rx.unix_path.replace_all(&s6, "${1}[PATH]");
    let s8 = rx.long_num.replace_all(&s7, "[NUM]");
    s8.into_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SafeCommand {
    ScheduleShutdown {
        action: String,
        seconds: u64,
        #[serde(default)]
        force: bool,
    },
    AbortPower,
    SetVolume {
        command: String,
    },
    ToggleNightMode {
        enabled: bool,
    },
    ToggleAwake {
        enabled: bool,
    },
    StartPomodoro {
        action: String,
        #[serde(default)]
        focus_minutes: Option<u32>,
        #[serde(default)]
        break_minutes: Option<u32>,
    },
    RunDeckMacro {
        preset: String,
    },
    RunDeckAction {
        action_id: String,
    },
    SmartGuard {
        action: String,
        threshold_percent: u32,
        seconds: u64,
    },
    OpenUrl {
        url: String,
    },
    ClipboardSet {
        text: String,
    },
    ScratchpadAppend {
        content: String,
    },
    OpenFolder {
        folder: String,
    },
    MultiStepPlan {
        steps: Vec<SafeCommand>,
    },
    KillAliasedProcess {
        alias: String,
    },
    ReplyOnly {
        message_ar: String,
    },
}

#[derive(Debug, Clone)]
struct AliasedProcessEntry {
    pid: u32,
    name: String,
    cpu_percent: f32,
    memory_mb: f64,
    critical: bool,
}

#[derive(Debug, Clone, Serialize)]
struct OutboundProcessView {
    alias: String,
    cpu_percent: f32,
    memory_mb: f64,
}

#[derive(Clone)]
struct PendingAiAction {
    nonce: String,
    hmac_tag: [u8; 32],
    caller_id: String,
    command: SafeCommand,
    bound_process: Option<(u32, String)>,
    summary_ar: String,
    expires_at: Instant,
    used: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiCommandResponse {
    pub mode: String,
    pub requires_confirmation: bool,
    pub confirm_nonce: Option<String>,
    pub expires_in_secs: Option<u64>,
    pub action_summary_ar: String,
    pub reply_ar: String,
    pub command: Option<SafeCommand>,
    pub used_fallback: bool,
    pub scrubbed_prompt: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<AiStepResult>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiStepResult {
    pub index: usize,
    pub status: String,
    pub action_summary_ar: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiConfirmResponse {
    pub executed: bool,
    pub action_summary_ar: String,
    pub reply_ar: String,
    pub command: SafeCommand,
}

#[derive(Debug)]
pub enum AiError {
    BadInput(String),
    PanicLocked,
    InvalidOrExpiredNonce(String),
    ProcessMismatch(String),
    ExecutionFailed(String),
}

#[derive(Deserialize)]
struct LlmChatResponse {
    choices: Vec<LlmChoice>,
}

#[derive(Deserialize)]
struct LlmChoice {
    message: LlmMessage,
}

#[derive(Deserialize)]
struct LlmMessage {
    content: Option<String>,
}

#[derive(Deserialize)]
struct LlmParsedPayload {
    #[serde(flatten)]
    command: SafeCommand,
    #[serde(default)]
    summary_ar: Option<String>,
    #[serde(default)]
    reply_ar: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct StoredAiProvider {
    id: String,
    name: String,
    endpoint: String,
    model: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    preset: bool,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct StoredAiProviderState {
    providers: Vec<StoredAiProvider>,
    primary_id: Option<String>,
    fallback_id: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct AiProviderSummary {
    pub id: String,
    pub name: String,
    pub endpoint: String,
    pub model: String,
    pub has_key: bool,
    pub preset: bool,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct AiProviderDraft {
    pub id: Option<String>,
    pub name: String,
    pub endpoint: String,
    pub model: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_key: bool,
    #[serde(default)]
    pub preset: bool,
}

#[derive(Default)]
pub struct AiProviderManager {
    state: Mutex<StoredAiProviderState>,
    path: Mutex<std::path::PathBuf>,
}

impl AiProviderManager {
    fn new() -> Self {
        let path = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("config").join("ai_providers.json")))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default().join("config").join("ai_providers.json"));
        let mut state = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<StoredAiProviderState>(&bytes).ok())
            .unwrap_or_else(|| StoredAiProviderState {
                providers: Self::presets(),
                primary_id: None,
                fallback_id: None,
            });
        state.providers.retain(|provider| Self::validate_endpoint(&provider.endpoint).is_ok());
        if state.primary_id.as_ref().is_some_and(|id| !state.providers.iter().any(|p| &p.id == id)) {
            state.primary_id = None;
        }
        if state.fallback_id.as_ref().is_some_and(|id| !state.providers.iter().any(|p| &p.id == id)) {
            state.fallback_id = None;
        }
        Self { state: Mutex::new(state), path: Mutex::new(path) }
    }

    fn presets() -> Vec<StoredAiProvider> {
        [
            ("nvidia-nim", "NVIDIA NIM (Nemotron)", "https://integrate.api.nvidia.com/v1/chat/completions", "nvidia/llama-3.1-nemotron-70b-instruct"),
            ("openrouter-free", "OpenRouter (:free)", "https://openrouter.ai/api/v1/chat/completions", "meta-llama/llama-3.3-70b-instruct:free"),
            ("groq", "Groq", "https://api.groq.com/openai/v1/chat/completions", "llama-3.3-70b-versatile"),
            ("cerebras", "Cerebras", "https://api.cerebras.ai/v1/chat/completions", "llama3.3-70b"),
            ("ollama-local", "Ollama محلي", "http://127.0.0.1:11434/v1/chat/completions", "qwen2.5:7b"),
        ].into_iter().map(|(id, name, endpoint, model)| StoredAiProvider {
            id: format!("preset-{id}"),
            name: name.to_string(),
            endpoint: endpoint.to_string(),
            model: model.to_string(),
            api_key: String::new(),
            preset: true,
        }).collect()
    }

    fn selected_pair(&self) -> (Option<StoredAiProvider>, Option<StoredAiProvider>) {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let primary = state.primary_id.as_ref().and_then(|id| state.providers.iter().find(|p| &p.id == id)).cloned();
        let fallback = state.fallback_id.as_ref().and_then(|id| state.providers.iter().find(|p| &p.id == id)).cloned();
        (primary, fallback)
    }

    pub fn summaries(&self) -> (Vec<AiProviderSummary>, Option<String>, Option<String>) {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let providers = state.providers.iter().map(|p| AiProviderSummary {
            id: p.id.clone(), name: p.name.clone(), endpoint: p.endpoint.clone(),
            model: p.model.clone(), has_key: !p.api_key.is_empty(), preset: p.preset,
        }).collect();
        (providers, state.primary_id.clone(), state.fallback_id.clone())
    }

    pub fn validate_endpoint(endpoint: &str) -> Result<(), String> {
        let url = reqwest::Url::parse(endpoint.trim()).map_err(|_| "صيغة الرابط غير صحيحة.")?;
        if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
            return Err("الرابط لا يقبل بيانات دخول أو معاملات إضافية.".to_string());
        }
        match url.scheme() {
            "https" => Ok(()),
            "http" if url.host_str().is_some_and(|host| host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1") => Ok(()),
            _ => Err("يُسمح بـ HTTPS للخدمات الخارجية، أو HTTP على localhost/127.0.0.1 فقط.".to_string()),
        }
    }

    pub fn replace(&self, drafts: Vec<AiProviderDraft>, primary_id: Option<String>, fallback_id: Option<String>) -> Result<(), String> {
        if drafts.len() > 32 { return Err("الحد الأقصى 32 مزودًا.".to_string()); }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = Vec::with_capacity(drafts.len());
        for (index, draft) in drafts.into_iter().enumerate() {
            let name = draft.name.trim();
            let endpoint = draft.endpoint.trim();
            let model = draft.model.trim();
            if name.is_empty() || name.len() > 80 || model.is_empty() || model.len() > 160 || endpoint.len() > 2048 {
                return Err("الاسم أو الموديل أو الرابط غير صالح.".to_string());
            }
            Self::validate_endpoint(endpoint)?;
            let id = draft.id.filter(|id| !id.trim().is_empty()).unwrap_or_else(|| {
                format!("custom-{}-{index}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos())
            });
            if next.iter().any(|p: &StoredAiProvider| p.id == id) { return Err("معرّف مزود مكرر.".to_string()); }
            let previous = state.providers.iter().find(|p| p.id == id);
            let mut api_key = if draft.clear_key { String::new() } else {
                draft.api_key.as_deref().map(str::trim).filter(|key| !key.is_empty())
                    .map(str::to_string).or_else(|| previous.map(|p| p.api_key.clone())).unwrap_or_default()
            };
            if api_key.len() > 4096 { api_key.clear(); return Err("مفتاح API أطول من المسموح.".to_string()); }
            next.push(StoredAiProvider {
                id, name: name.to_string(), endpoint: endpoint.to_string(), model: model.to_string(),
                api_key, preset: draft.preset,
            });
        }
        for selected in [primary_id.as_ref(), fallback_id.as_ref()].into_iter().flatten() {
            if !next.iter().any(|provider| &provider.id == selected) { return Err("المزود الأساسي أو الاحتياطي غير موجود في القائمة.".to_string()); }
        }
        if primary_id.is_some() && primary_id == fallback_id { return Err("اختر مزودًا احتياطيًا مختلفًا عن الأساسي.".to_string()); }
        let next_state = StoredAiProviderState { providers: next, primary_id, fallback_id };
        let bytes = serde_json::to_vec_pretty(&next_state).map_err(|_| "تعذر تجهيز إعدادات المزودين.")?;
        let path = self.path.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(|_| "تعذر إنشاء مجلد إعدادات المزودين.")?; }
        std::fs::write(path, bytes).map_err(|_| "تعذر حفظ إعدادات المزودين على الجهاز.")?;
        *state = next_state;
        Ok(())
    }

    pub async fn test(&self, draft: AiProviderDraft, client: &Client) -> Result<String, String> {
        Self::validate_endpoint(&draft.endpoint)?;
        let saved_key = draft.id.as_ref().and_then(|id| {
            self.state.lock().unwrap_or_else(|e| e.into_inner()).providers.iter()
                .find(|provider| &provider.id == id).map(|provider| provider.api_key.clone())
        });
        let api_key = draft.api_key.as_deref().map(str::trim).filter(|key| !key.is_empty())
            .map(str::to_string).or(saved_key).unwrap_or_default();
        let mut request = client.post(draft.endpoint.trim()).json(&serde_json::json!({
            "model": draft.model.trim(), "messages": [{"role": "user", "content": "أجب بكلمة واحدة: متصل"}], "max_tokens": 12
        }));
        if !api_key.trim().is_empty() { request = request.bearer_auth(api_key.trim()); }
        match request.send().await {
            Ok(response) if response.status().is_success() => Ok(format!("تم الاتصال بنجاح بمزود {}.", draft.name.trim())),
            Ok(response) => Err(format!("فشل الاتصال بالمزود: HTTP {}.", response.status().as_u16())),
            Err(error) if error.is_timeout() => Err("انتهت مهلة الاتصال بالمزود.".to_string()),
            Err(_) => Err("تعذر الاتصال بالمزود؛ راجع الرابط والشبكة ومفتاح API.".to_string()),
        }
    }
}

pub struct AiOrchestrator {
    security: Arc<SecurityManager>,
    continuity: Arc<ContinuityManager>,
    deck: Arc<DeckManager>,
    input: Arc<InputController>,
    telemetry: Arc<TelemetryHub>,
    files: Mutex<Option<Arc<FileCageManager>>>,
    http_client: Client,
    hmac_key: [u8; 32],
    process_aliases: Mutex<HashMap<String, AliasedProcessEntry>>,
    pending_actions: Mutex<Vec<PendingAiAction>>,
    night_mode: AtomicBool,
    offline_only: AtomicBool,
    providers: AiProviderManager,
}

impl AiOrchestrator {
    pub fn new(
        security: Arc<SecurityManager>,
        continuity: Arc<ContinuityManager>,
        deck: Arc<DeckManager>,
        input: Arc<InputController>,
        telemetry: Arc<TelemetryHub>,
    ) -> Arc<Self> {
        crate::security::install_ring_default_provider();

        let mut hmac_key = [0u8; 32];
        OsRng.fill_bytes(&mut hmac_key);

        let http_client = Client::builder()
            .timeout(Duration::from_secs(AI_HTTP_TIMEOUT_SECS))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| Client::new());

        Arc::new(Self {
            security,
            continuity,
            deck,
            input,
            telemetry,
            files: Mutex::new(None),
            http_client,
            hmac_key,
            process_aliases: Mutex::new(HashMap::new()),
            pending_actions: Mutex::new(Vec::new()),
            night_mode: AtomicBool::new(false),
            offline_only: AtomicBool::new(false),
            providers: AiProviderManager::new(),
        })
    }

    pub fn ai_provider_summaries(&self) -> (Vec<AiProviderSummary>, Option<String>, Option<String>) {
        self.providers.summaries()
    }

    pub fn update_ai_providers(&self, drafts: Vec<AiProviderDraft>, primary_id: Option<String>, fallback_id: Option<String>) -> Result<(), String> {
        self.providers.replace(drafts, primary_id, fallback_id)
    }

    #[doc(hidden)]
    pub fn set_ai_provider_path_for_test(&self, path: std::path::PathBuf) {
        *self.providers.path.lock().unwrap_or_else(|e| e.into_inner()) = path;
    }

    pub async fn test_ai_provider(&self, draft: AiProviderDraft) -> Result<String, String> {
        self.providers.test(draft, &self.http_client).await
    }

    #[doc(hidden)]
    pub fn set_offline_for_test(&self, offline: bool) {
        self.offline_only.store(offline, Ordering::SeqCst);
    }

    pub fn set_file_manager(&self, files: Arc<FileCageManager>) {
        if let Ok(mut guard) = self.files.lock() {
            *guard = Some(files);
        }
    }

    #[doc(hidden)]
    pub fn force_expire_nonces_for_test(&self) {
        if let Ok(mut guard) = self.pending_actions.lock() {
            if let Some(past) = Instant::now().checked_sub(Duration::from_secs(1)) {
                for item in guard.iter_mut() {
                    item.expires_at = past;
                }
            } else {
                let now = Instant::now();
                for item in guard.iter_mut() {
                    item.expires_at = now;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    #[doc(hidden)]
    pub fn outbound_aliases_for_test(&self, snap: &TelemetrySnapshot) -> serde_json::Value {
        let aliases = self.refresh_aliases(snap);
        serde_json::to_value(aliases).unwrap_or_else(|_| json!([]))
    }

    pub fn clear_pending_nonces(&self) {
        if let Ok(mut guard) = self.pending_actions.lock() {
            guard.clear();
        }
    }

    pub fn is_night_mode(&self) -> bool {
        self.night_mode.load(Ordering::SeqCst)
    }

    pub fn apply_night_mode(&self, enabled: bool) -> Result<bool, String> {
        if enabled {
            let _ = self.input.trigger_remote_command("screen_off")?;
            self.continuity.record_screen_off_event();
        } else {
            let _ = self
                .input
                .handle_input_control("move", &json!({ "dx": 1, "dy": 0 }));
        }
        self.night_mode.store(enabled, Ordering::SeqCst);
        Ok(enabled)
    }

    fn compute_nonce_tag(&self, caller_id: &str, nonce: &str) -> [u8; 32] {
        let mut mac =
            HmacSha256::new_from_slice(&self.hmac_key).expect("HMAC accepts 32-byte key");
        mac.update(caller_id.as_bytes());
        mac.update(b":");
        mac.update(nonce.as_bytes());
        let out = mac.finalize().into_bytes();
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&out);
        arr
    }

    fn refresh_aliases(&self, snap: &TelemetrySnapshot) -> Vec<OutboundProcessView> {
        if !self.security.policy().ai_brain.enable_process_aliasing {
            if let Ok(mut guard) = self.process_aliases.lock() {
                guard.clear();
            }
            return Vec::new();
        }

        let mut map = HashMap::new();
        let mut outbound = Vec::new();
        for (idx, proc_item) in snap.top_processes.iter().take(6).enumerate() {
            let alias = format!("proc_{}", idx + 1);
            map.insert(
                alias.clone(),
                AliasedProcessEntry {
                    pid: proc_item.pid,
                    name: proc_item.name.clone(),
                    cpu_percent: proc_item.cpu_percent,
                    memory_mb: proc_item.memory_mb,
                    critical: proc_item.critical,
                },
            );
            outbound.push(OutboundProcessView {
                alias,
                cpu_percent: proc_item.cpu_percent,
                memory_mb: proc_item.memory_mb,
            });
        }

        if let Ok(mut guard) = self.process_aliases.lock() {
            *guard = map;
        }
        outbound
    }

    fn lookup_alias(&self, alias: &str) -> Option<AliasedProcessEntry> {
        let normalized = alias.trim().to_ascii_lowercase();
        self.process_aliases
            .lock()
            .ok()
            .and_then(|g| g.get(&normalized).cloned())
    }

    pub async fn handle_prompt(
        &self,
        caller_id: &str,
        raw_prompt: &str,
        peer_ip: Option<IpAddr>,
    ) -> Result<AiCommandResponse, AiError> {
        if self.security.is_panic_locked() {
            self.clear_pending_nonces();
            return Err(AiError::PanicLocked);
        }

        let trimmed: String = raw_prompt.trim().chars().take(MAX_PROMPT_CHARS).collect();
        if trimmed.is_empty() {
            return Err(AiError::BadInput("الرجاء إدخال أمر أو سؤال واضح.".to_string()));
        }

        let policy = self.security.policy().ai_brain.clone();
        let scrubbed_prompt = if policy.scrub_pii_and_secrets {
            scrub_text(&trimmed)
        } else {
            trimmed.clone()
        };

        let snap = self.telemetry.snapshot("127.0.0.1".to_string());
        let aliased_outbound = self.refresh_aliases(&snap);
        let power_status = self.continuity.get_status();

        let offline_only = self.offline_only.load(Ordering::SeqCst);
        let (selected_primary, _) = self.providers.selected_pair();
        let provider_selected = selected_primary.is_some();
        let api_key = if offline_only {
            String::new()
        } else if let Some(provider) = selected_primary.as_ref() {
            provider.api_key.clone()
        } else {
            std::env::var("JISR_AI_API_KEY")
                .unwrap_or_default()
                .trim()
                .to_string()
        };

        let (command, summary_override, reply_override, used_fallback) =
            if policy.enabled && !offline_only && (provider_selected || !api_key.is_empty()) {
                match self
                    .query_byok_llm(
                        &api_key,
                        &scrubbed_prompt,
                        &snap,
                        &power_status,
                        &aliased_outbound,
                    )
                    .await
                {
                    Ok((cmd, sum_ar, rep_ar)) => (cmd, sum_ar, rep_ar, false),
                    Err(err_msg) => {
                        self.security.audit(
                            "AI_BYOK_FALLBACK",
                            peer_ip,
                            Some(caller_id),
                            &format!("reason={}", scrub_text(&err_msg)),
                        );
                        let cmd = offline_fallback_parse(
                            &scrubbed_prompt,
                            &snap,
                            &power_status,
                            &aliased_outbound,
                        );
                        (cmd, None, None, true)
                    }
                }
            } else {
                let cmd = offline_fallback_parse(
                    &scrubbed_prompt,
                    &snap,
                    &power_status,
                    &aliased_outbound,
                );
                (cmd, None, None, true)
            };

        let normalized = self.validate_and_normalize_command(command)?;

        if let SafeCommand::MultiStepPlan { steps } = normalized.clone() {
            return self.execute_multi_step_plan(
                caller_id,
                steps,
                used_fallback,
                scrubbed_prompt,
                peer_ip,
            );
        }

        match normalized {
            SafeCommand::ScheduleShutdown { .. } | SafeCommand::KillAliasedProcess { .. } => {
                self.issue_confirmation_challenge(
                    caller_id,
                    normalized,
                    summary_override,
                    used_fallback,
                    scrubbed_prompt,
                    peer_ip,
                )
            }
            SafeCommand::RunDeckMacro { ref preset }
                if matches!(
                    preset.as_str(),
                    "cinema_sleep" | "night_render" | "instant_privacy"
                ) =>
            {
                self.issue_confirmation_challenge(
                    caller_id,
                    normalized,
                    summary_override,
                    used_fallback,
                    scrubbed_prompt,
                    peer_ip,
                )
            }
            SafeCommand::SmartGuard { .. } => self.issue_confirmation_challenge(
                caller_id, normalized, summary_override, used_fallback, scrubbed_prompt, peer_ip,
            ),
            SafeCommand::RunDeckAction { ref action_id }
                if self.deck.get_config().pages.iter().flat_map(|page| page.buttons.iter())
                    .any(|button| button.id == *action_id && button.kind == "macro") =>
            {
                self.issue_confirmation_challenge(
                    caller_id, normalized, summary_override, used_fallback, scrubbed_prompt, peer_ip,
                )
            }
            other => self.execute_safe_command_now(
                caller_id,
                other,
                summary_override,
                reply_override,
                used_fallback,
                scrubbed_prompt,
                peer_ip,
            ),
        }
    }

    fn execute_multi_step_plan(
        &self,
        caller_id: &str,
        steps: Vec<SafeCommand>,
        used_fallback: bool,
        scrubbed_prompt: String,
        peer_ip: Option<IpAddr>,
    ) -> Result<AiCommandResponse, AiError> {
        let plan = SafeCommand::MultiStepPlan { steps: steps.clone() };
        let mut results = Vec::with_capacity(steps.len());
        let mut first_nonce = None;

        for (index, step) in steps.into_iter().enumerate() {
            if self.security.is_panic_locked() {
                self.clear_pending_nonces();
                results.push(AiStepResult {
                    index: index + 1,
                    status: "failed".to_string(),
                    action_summary_ar: "أوقف Panic Lock تنفيذ الخطة.".to_string(),
                    confirm_nonce: None,
                    error: Some("PANIC_LOCKED".to_string()),
                });
                break;
            }
            let normalized = match self.validate_and_normalize_command(step) {
                Ok(command) => command,
                Err(err) => {
                    results.push(AiStepResult {
                        index: index + 1,
                        status: "failed".to_string(),
                        action_summary_ar: "رُفضت خطوة غير معتمدة".to_string(),
                        confirm_nonce: None,
                        error: Some(format!("{err:?}")),
                    });
                    continue;
                }
            };
            if matches!(&normalized, SafeCommand::MultiStepPlan { .. }) {
                return Err(AiError::BadInput("لا يُسمح بتداخل الخطط متعددة الخطوات.".to_string()));
            }
            let confirmation_required = matches!(
                normalized,
                SafeCommand::ScheduleShutdown { .. } | SafeCommand::KillAliasedProcess { .. }
            ) || matches!(
                &normalized,
                SafeCommand::RunDeckMacro { preset }
                    if matches!(preset.as_str(), "cinema_sleep" | "night_render" | "instant_privacy")
            ) || matches!(normalized, SafeCommand::SmartGuard { .. })
                || matches!(
                    &normalized,
                    SafeCommand::RunDeckAction { action_id }
                        if self.deck.get_config().pages.iter().flat_map(|page| page.buttons.iter())
                            .any(|button| button.id == *action_id && button.kind == "macro")
                );

            if confirmation_required {
                match self.issue_confirmation_challenge(
                    caller_id,
                    normalized,
                    None,
                    used_fallback,
                    scrubbed_prompt.clone(),
                    peer_ip,
                ) {
                    Ok(challenge) => {
                        let nonce = challenge.confirm_nonce;
                        if first_nonce.is_none() {
                            first_nonce = nonce.clone();
                        }
                        results.push(AiStepResult {
                            index: index + 1,
                            status: "pending_confirmation".to_string(),
                            action_summary_ar: challenge.action_summary_ar,
                            confirm_nonce: nonce,
                            error: None,
                        });
                    }
                    Err(err) => results.push(AiStepResult {
                        index: index + 1,
                        status: "failed".to_string(),
                        action_summary_ar: "تعذر تجهيز خطوة تحتاج تأكيدًا".to_string(),
                        confirm_nonce: None,
                        error: Some(format!("{err:?}")),
                    }),
                }
                continue;
            }

            match self.execute_safe_command_now(
                caller_id,
                normalized,
                None,
                None,
                used_fallback,
                scrubbed_prompt.clone(),
                peer_ip,
            ) {
                Ok(done) => results.push(AiStepResult {
                    index: index + 1,
                    status: "executed".to_string(),
                    action_summary_ar: done.reply_ar,
                    confirm_nonce: None,
                    error: None,
                }),
                Err(err) => results.push(AiStepResult {
                    index: index + 1,
                    status: "failed".to_string(),
                    action_summary_ar: "فشلت الخطوة".to_string(),
                    confirm_nonce: None,
                    error: Some(format!("{err:?}")),
                }),
            }
        }

        let requires_confirmation = results.iter().any(|step| step.status == "pending_confirmation");
        let succeeded = results.iter().filter(|step| step.status == "executed").count();
        let pending = results.iter().filter(|step| step.status == "pending_confirmation").count();
        let failed = results.iter().filter(|step| step.status == "failed").count();
        let reply_ar = format!("الخطة: تم تنفيذ {succeeded}، في انتظار التأكيد {pending}، فشل {failed}.");
        Ok(AiCommandResponse {
            mode: "multi_step".to_string(),
            requires_confirmation,
            confirm_nonce: first_nonce,
            expires_in_secs: if requires_confirmation { Some(self.security.policy().ai_brain.confirm_nonce_ttl_secs) } else { None },
            action_summary_ar: "خطة متعددة الخطوات".to_string(),
            reply_ar,
            command: Some(plan),
            used_fallback,
            scrubbed_prompt,
            steps: results,
        })
    }

    fn validate_and_normalize_command(&self, cmd: SafeCommand) -> Result<SafeCommand, AiError> {
        match cmd {
            SafeCommand::ScheduleShutdown {
                action,
                seconds,
                force,
            } => {
                let act = action.trim().to_ascii_lowercase();
                if !matches!(
                    act.as_str(),
                    "shutdown" | "restart" | "sleep" | "hibernate" | "lock"
                ) {
                    return Ok(SafeCommand::ReplyOnly {
                        message_ar: "أمر الطاقة غير مدعوم في قائمة الأمان المسموحة.".to_string(),
                    });
                }
                Ok(SafeCommand::ScheduleShutdown {
                    action: act,
                    seconds: seconds.clamp(0, 86_400),
                    force,
                })
            }
            SafeCommand::AbortPower => Ok(SafeCommand::AbortPower),
            SafeCommand::MultiStepPlan { steps } => {
                if !(1..=5).contains(&steps.len()) || steps.iter().any(|step| matches!(step, SafeCommand::MultiStepPlan { .. })) {
                    return Err(AiError::BadInput("الخطة يجب أن تحتوي من خطوة إلى خمس خطوات مباشرة فقط.".to_string()));
                }
                Ok(SafeCommand::MultiStepPlan { steps })
            }
            SafeCommand::SetVolume { command } => {
                let c = command.trim().to_ascii_lowercase();
                if !matches!(c.as_str(), "volume_up" | "volume_down" | "volume_mute" | "media_play_pause" | "media_next" | "media_prev" | "screen_off" | "display_off") {
                    return Ok(SafeCommand::ReplyOnly {
                        message_ar: "أمر الصوت غير مدعوم.".to_string(),
                    });
                }
                let c = if c == "display_off" { "screen_off".to_string() } else { c };
                Ok(SafeCommand::SetVolume { command: c })
            }
            SafeCommand::ToggleNightMode { enabled } => {
                Ok(SafeCommand::ToggleNightMode { enabled })
            }
            SafeCommand::ToggleAwake { enabled } => Ok(SafeCommand::ToggleAwake { enabled }),
            SafeCommand::StartPomodoro {
                action,
                focus_minutes,
                break_minutes,
            } => {
                let act = action.trim().to_ascii_lowercase();
                let clean_act = if matches!(act.as_str(), "start" | "pause" | "reset" | "skip") {
                    act
                } else {
                    "start".to_string()
                };
                Ok(SafeCommand::StartPomodoro {
                    action: clean_act,
                    focus_minutes: focus_minutes.map(|m| m.clamp(5, 90)),
                    break_minutes: break_minutes.map(|m| m.clamp(1, 30)),
                })
            }
            SafeCommand::RunDeckMacro { preset } => {
                let p = preset.trim().to_ascii_lowercase();
                if !matches!(
                    p.as_str(),
                    "cinema_sleep" | "night_render" | "instant_privacy" | "deep_focus"
                ) {
                    return Ok(SafeCommand::ReplyOnly {
                        message_ar: "الروتين المطلوب غير موجود ضمن الاختصارات المعتمدة.".to_string(),
                    });
                }
                Ok(SafeCommand::RunDeckMacro { preset: p })
            }
            SafeCommand::RunDeckAction { action_id } => {
                let id = action_id.trim();
                let registered = self.deck.get_config().pages.iter()
                    .flat_map(|page| page.buttons.iter())
                    .any(|button| button.id == id);
                if id.is_empty() || id.len() > 80 || !registered {
                    return Err(AiError::BadInput("معرّف اختصار لوحة التحكم غير معتمد.".to_string()));
                }
                Ok(SafeCommand::RunDeckAction { action_id: id.to_string() })
            }
            SafeCommand::SmartGuard { action, threshold_percent, seconds } => {
                let action = action.trim().to_ascii_lowercase();
                if !matches!(action.as_str(), "shutdown" | "restart" | "sleep" | "lock") {
                    return Err(AiError::BadInput("إجراء الحارس الذكي غير مدعوم.".to_string()));
                }
                Ok(SafeCommand::SmartGuard {
                    action,
                    threshold_percent: threshold_percent.clamp(1, 100),
                    seconds: seconds.clamp(1, 86_400),
                })
            }
            SafeCommand::OpenUrl { url } => {
                let url = url.trim();
                let lower = url.to_ascii_lowercase();
                if url.len() > 2048 || !(lower.starts_with("https://") || lower.starts_with("http://")) {
                    return Err(AiError::BadInput("يُسمح فقط بروابط HTTP أو HTTPS.".to_string()));
                }
                Ok(SafeCommand::OpenUrl { url: url.to_string() })
            }
            SafeCommand::ClipboardSet { text } => {
                if text.len() > 16_384 {
                    return Err(AiError::BadInput("النص أطول من الحد المسموح للحافظة.".to_string()));
                }
                Ok(SafeCommand::ClipboardSet { text })
            }
            SafeCommand::ScratchpadAppend { content } => {
                if content.len() > 16_384 {
                    return Err(AiError::BadInput("النص أطول من الحد المسموح للمفكرة.".to_string()));
                }
                Ok(SafeCommand::ScratchpadAppend { content })
            }
            SafeCommand::OpenFolder { folder } => {
                let folder = folder.trim().to_ascii_lowercase();
                if !matches!(folder.as_str(), "drops" | "send") {
                    return Err(AiError::BadInput("المجلدات المتاحة للمساعد هي Drops أو Send فقط.".to_string()));
                }
                Ok(SafeCommand::OpenFolder { folder })
            }
            SafeCommand::KillAliasedProcess { alias } => {
                let clean = alias.trim().to_ascii_lowercase();
                let Some(entry) = self.lookup_alias(&clean) else {
                    return Ok(SafeCommand::ReplyOnly {
                        message_ar: format!(
                            "الاسم المستعار ({clean}) غير موجود في قائمة العمليات النشطة حاليًا."
                        ),
                    });
                };
                if entry.critical {
                    return Ok(SafeCommand::ReplyOnly {
                        message_ar: format!(
                            "محظور إنهاء العملية المستعارة ({clean}) لأنها عملية نظام حرجة."
                        ),
                    });
                }
                Ok(SafeCommand::KillAliasedProcess { alias: clean })
            }
            SafeCommand::ReplyOnly { message_ar } => {
                let safe_msg = scrub_text(message_ar.trim());
                Ok(SafeCommand::ReplyOnly {
                    message_ar: if safe_msg.is_empty() {
                        "تمت معالجة الطلب بنجاح.".to_string()
                    } else {
                        safe_msg
                    },
                })
            }
        }
    }

    fn issue_confirmation_challenge(
        &self,
        caller_id: &str,
        command: SafeCommand,
        summary_override: Option<String>,
        used_fallback: bool,
        scrubbed_prompt: String,
        peer_ip: Option<IpAddr>,
    ) -> Result<AiCommandResponse, AiError> {
        if self.security.is_panic_locked() {
            self.clear_pending_nonces();
            return Err(AiError::PanicLocked);
        }
        let mut bound_process: Option<(u32, String)> = None;
        let default_summary = match &command {
            SafeCommand::ScheduleShutdown {
                action,
                seconds,
                force,
            } => {
                let act_ar = crate::continuity::action_label_ar(action);
                let force_note = if *force { " (إجباري)" } else { "" };
                if *seconds == 0 {
                    format!("تنفيذ {act_ar} فورًا{force_note}")
                } else if *seconds >= 60 {
                    format!(
                        "جدولة {act_ar} بعد {} دقيقة و{} ثانية{force_note}",
                        seconds / 60,
                        seconds % 60
                    )
                } else {
                    format!("جدولة {act_ar} بعد {seconds} ثانية{force_note}")
                }
            }
            SafeCommand::KillAliasedProcess { alias } => {
                let entry = self.lookup_alias(alias).ok_or_else(|| {
                    AiError::ExecutionFailed("العملية المستعارة لم تعد متاحة.".to_string())
                })?;
                if entry.critical {
                    return Err(AiError::ExecutionFailed(
                        "محظور إنهاء عملية نظام حرجة.".to_string(),
                    ));
                }
                bound_process = Some((entry.pid, entry.name.clone()));
                format!(
                    "إنهاء العملية ({alias} — استهلاك المعالج {:.1}% / الذاكرة {:.1} MB)",
                    entry.cpu_percent, entry.memory_mb
                )
            }
            SafeCommand::RunDeckMacro { preset } => match preset.as_str() {
                "cinema_sleep" => {
                    "تشغيل روتين النوم السينمائي (خفض الصوت + إطفاء الشاشة + إغلاق بعد 30 دقيقة)"
                        .to_string()
                }
                "night_render" => {
                    "تشغيل روتين الرندر الليلي (وضع اليقظة + إغلاق عند هدوء المعالج <12%)"
                        .to_string()
                }
                "instant_privacy" => {
                    "تشغيل روتين الخصوصية الفورية (كتم الصوت + قفل الشاشة وإطفائها)".to_string()
                }
                _ => format!("تشغيل الروتين ({preset})"),
            },
            _ => "تأكيد إجراء حساس".to_string(),
        };

        let summary_ar = summary_override
            .map(|s| scrub_text(&s))
            .filter(|s| !s.is_empty())
            .unwrap_or(default_summary);

        let nonce = random_hex_128();
        let hmac_tag = self.compute_nonce_tag(caller_id, &nonce);
        let ttl_secs = self
            .security
            .policy()
            .ai_brain
            .confirm_nonce_ttl_secs
            .clamp(5, 300);
        let expires_at = Instant::now() + Duration::from_secs(ttl_secs);

        if let Ok(mut guard) = self.pending_actions.lock() {
            let now = Instant::now();
            guard.retain(|p| !p.used && now <= p.expires_at);
            if guard.len() >= MAX_PENDING_ACTIONS {
                let excess = (guard.len() + 1) - MAX_PENDING_ACTIONS;
                guard.drain(0..excess);
            }
            guard.push(PendingAiAction {
                nonce: nonce.clone(),
                hmac_tag,
                caller_id: caller_id.to_string(),
                command: command.clone(),
                bound_process,
                summary_ar: summary_ar.clone(),
                expires_at,
                used: false,
            });
        }

        self.security.audit(
            "AI_CONFIRM_CHALLENGE",
            peer_ip,
            Some(caller_id),
            &format!("summary={} ttl={}s", summary_ar, ttl_secs),
        );

        Ok(AiCommandResponse {
            mode: "confirm_required".to_string(),
            requires_confirmation: true,
            confirm_nonce: Some(nonce),
            expires_in_secs: Some(ttl_secs),
            action_summary_ar: summary_ar.clone(),
            reply_ar: format!("يتطلب هذا الإجراء تأكيدًا صريحًا خلال {ttl_secs} ثانية: {summary_ar}"),
            command: Some(command),
            used_fallback,
            scrubbed_prompt,
            steps: Vec::new(),
        })
    }

    fn execute_safe_command_now(
        &self,
        caller_id: &str,
        command: SafeCommand,
        summary_override: Option<String>,
        reply_override: Option<String>,
        used_fallback: bool,
        scrubbed_prompt: String,
        peer_ip: Option<IpAddr>,
    ) -> Result<AiCommandResponse, AiError> {
        if self.security.is_panic_locked() {
            self.clear_pending_nonces();
            return Err(AiError::PanicLocked);
        }
        let (mode, action_summary_ar, default_reply) = match &command {
            SafeCommand::AbortPower => {
                self.continuity
                    .abort()
                    .map_err(AiError::ExecutionFailed)?;
                (
                    "executed",
                    "إلغاء أي مؤقت إغلاق نشط".to_string(),
                    "تم إلغاء مؤقت الطاقة النشط بنجاح.".to_string(),
                )
            }
            SafeCommand::SetVolume { command: vol_cmd } => {
                let res = self
                    .input
                    .trigger_remote_command(vol_cmd)
                    .map_err(AiError::ExecutionFailed)?;
                if vol_cmd == "screen_off" {
                    self.continuity.record_screen_off_event();
                }
                let lbl = res
                    .get("label_ar")
                    .and_then(|v| v.as_str())
                    .unwrap_or("تحكم بالصوت");
                (
                    "executed",
                    lbl.to_string(),
                    format!("تم تنفيذ: {lbl}."),
                )
            }
            SafeCommand::ToggleNightMode { enabled } => {
                self.apply_night_mode(*enabled)
                    .map_err(AiError::ExecutionFailed)?;
                let msg = if *enabled {
                    "تم تفعيل الوضع الليلي وإطفاء شاشة الكمبيوتر."
                } else {
                    "تم إيقاف الوضع الليلي وتنشيط الشاشة."
                };
                ("executed", msg.to_string(), msg.to_string())
            }
            SafeCommand::ToggleAwake { enabled } => {
                self.continuity.set_awake_mode(*enabled);
                let msg = if *enabled {
                    "تم تفعيل وضع اليقظة لمنع سكون الجهاز."
                } else {
                    "تم إيقاف وضع اليقظة."
                };
                ("executed", msg.to_string(), msg.to_string())
            }
            SafeCommand::StartPomodoro {
                action,
                focus_minutes,
                break_minutes,
            } => {
                let pomo = self
                    .telemetry
                    .control_pomodoro(action, *focus_minutes, *break_minutes)
                    .map_err(AiError::ExecutionFailed)?;
                let msg = format!(
                    "تم تحديث مؤقت التركيز ({}) — المتبقي {} دقيقة.",
                    pomo.phase,
                    pomo.remaining_seconds / 60
                );
                ("executed", msg.clone(), msg)
            }
            SafeCommand::OpenUrl { url } => {
                let message = self.continuity.open_url_on_pc(url).map_err(AiError::ExecutionFailed)?;
                ("executed", message.clone(), message)
            }
            SafeCommand::ClipboardSet { text } => {
                self.continuity.set_clipboard_text(text).map_err(AiError::ExecutionFailed)?;
                ("executed", "تم تحديث الحافظة".to_string(), "تم نسخ النص إلى حافظة الجهاز.".to_string())
            }
            SafeCommand::ScratchpadAppend { content } => {
                let existing = self.continuity.get_scratchpad().map_err(AiError::ExecutionFailed)?;
                let appended = if existing.content.is_empty() { content.clone() } else { format!("{}\n{}", existing.content, content) };
                self.continuity.save_scratchpad(&appended).map_err(AiError::ExecutionFailed)?;
                ("executed", "تمت الإضافة إلى المفكرة".to_string(), "تمت إضافة النص إلى المفكرة.".to_string())
            }
            SafeCommand::OpenFolder { folder } => {
                let files = self.files.lock().map_err(|_| AiError::ExecutionFailed("تعذر الوصول الآمن إلى مدير الملفات.".to_string()))?
                    .clone().ok_or_else(|| AiError::ExecutionFailed("مدير الملفات غير متاح.".to_string()))?;
                let kind = match folder.as_str() {
                    "drops" => crate::files::FolderKind::Drops,
                    "send" => crate::files::FolderKind::Send,
                    _ => return Err(AiError::BadInput("المجلد غير معتمد.".to_string())),
                };
                files.open_folder(kind).map_err(|error| AiError::ExecutionFailed(format!("{error:?}")))?;
                let message = if folder == "drops" { "تم فتح مجلد Drops." } else { "تم فتح مجلد Send." }.to_string();
                ("executed", message.clone(), message)
            }
            SafeCommand::RunDeckAction { action_id } => {
                let message = self.deck.run_deck_button(action_id, &self.continuity, &self.input)
                    .map_err(AiError::ExecutionFailed)?;
                ("executed", message.clone(), message)
            }
            SafeCommand::SmartGuard { action, threshold_percent, seconds } => {
                let status = self.continuity.schedule_smart_guard(
                    "cpu_quiet", action, *threshold_percent, *seconds, false,
                ).map_err(AiError::ExecutionFailed)?;
                let msg = format!("الحارس الذكي نشط: {}% لمدة {} ثانية قبل {}.", threshold_percent, seconds, crate::continuity::action_label_ar(action));
                let _ = status;
                ("executed", msg.clone(), msg)
            }
            SafeCommand::MultiStepPlan { .. } => return Err(AiError::BadInput("تعذر تنفيذ خطة متداخلة.".to_string())),
            SafeCommand::RunDeckMacro { preset } => {
                if matches!(
                    preset.as_str(),
                    "cinema_sleep" | "night_render" | "instant_privacy"
                ) {
                    unreachable!("Power-affecting deck macros require confirm_nonce")
                }
                let msg = self
                    .deck
                    .run_macro(preset, &self.continuity, &self.input)
                    .map_err(AiError::ExecutionFailed)?;
                ("executed", msg.clone(), msg)
            }
            SafeCommand::ReplyOnly { message_ar } => (
                if used_fallback {
                    "offline_fallback"
                } else {
                    "reply"
                },
                "رد معلوماتي فقط".to_string(),
                message_ar.clone(),
            ),
            SafeCommand::ScheduleShutdown { .. } | SafeCommand::KillAliasedProcess { .. } => {
                unreachable!("Sensitive actions require confirm_nonce")
            }
        };

        let summary_ar = summary_override
            .map(|s| scrub_text(&s))
            .filter(|s| !s.is_empty())
            .unwrap_or(action_summary_ar);
        let reply_ar = reply_override
            .map(|s| scrub_text(&s))
            .filter(|s| !s.is_empty())
            .unwrap_or(default_reply);

        self.security.audit(
            "AI_COMMAND_HANDLED",
            peer_ip,
            Some(caller_id),
            &format!("mode={mode} fallback={used_fallback} summary={summary_ar}"),
        );

        Ok(AiCommandResponse {
            mode: mode.to_string(),
            requires_confirmation: false,
            confirm_nonce: None,
            expires_in_secs: None,
            action_summary_ar: summary_ar,
            reply_ar,
            command: Some(command),
            used_fallback,
            scrubbed_prompt,
            steps: Vec::new(),
        })
    }

    pub fn confirm_action(
        &self,
        caller_id: &str,
        confirm_nonce: &str,
        peer_ip: Option<IpAddr>,
    ) -> Result<AiConfirmResponse, AiError> {
        if self.security.is_panic_locked() {
            self.clear_pending_nonces();
            self.security.audit(
                "AI_CONFIRM_BLOCKED_PANIC",
                peer_ip,
                Some(caller_id),
                "Blocked confirm during Panic Lock",
            );
            return Err(AiError::PanicLocked);
        }

        let trimmed = confirm_nonce.trim();
        if trimmed.is_empty() {
            return Err(AiError::InvalidOrExpiredNonce(
                "رمز التأكيد فارغ.".to_string(),
            ));
        }

        let expected_tag = self.compute_nonce_tag(caller_id, trimmed);
        let matched: Option<PendingAiAction> = {
            let mut guard = self
                .pending_actions
                .lock()
                .map_err(|_| AiError::ExecutionFailed("AI lock poisoned".to_string()))?;
            let now = Instant::now();
            guard.retain(|p| !p.used && now <= p.expires_at);

            let mut found_idx: Option<usize> = None;
            for (idx, item) in guard.iter().enumerate() {
                let nonce_ok = ct_eq_str(&item.nonce, trimmed);
                let caller_ok = ct_eq_str(&item.caller_id, caller_id);
                let tag_ok = bool::from(item.hmac_tag.ct_eq(&expected_tag));
                if nonce_ok && caller_ok && tag_ok && !item.used && now <= item.expires_at {
                    found_idx = Some(idx);
                    break;
                }
            }

            if let Some(idx) = found_idx {
                let mut action = guard.remove(idx);
                action.used = true;
                Some(action)
            } else {
                None
            }
        };

        let pending = matched.ok_or_else(|| {
            self.security.audit(
                "AI_CONFIRM_REJECTED",
                peer_ip,
                Some(caller_id),
                "Invalid, expired, reused, or caller-mismatched confirm_nonce",
            );
            AiError::InvalidOrExpiredNonce(
                "رمز التأكيد غير صالح أو انتهت صلاحيته (30 ثانية) أو تم استخدامه مسبقًا.".to_string(),
            )
        })?;

        // Re-check Panic Lock right before OS execution
        if self.security.is_panic_locked() {
            self.clear_pending_nonces();
            return Err(AiError::PanicLocked);
        }

        let reply_ar = match &pending.command {
            SafeCommand::ScheduleShutdown {
                action,
                seconds,
                force,
            } => {
                self.continuity
                    .schedule(action, *seconds, *force, "أمر ذكي مؤكد (AI)", true)
                    .map_err(AiError::ExecutionFailed)?;
                format!("تم التأكيد والتنفيذ: {}", pending.summary_ar)
            }
            SafeCommand::KillAliasedProcess { alias } => {
                let Some((pid, expected_name)) = pending.bound_process.as_ref() else {
                    return Err(AiError::ExecutionFailed(
                        "بيانات العملية غير مكتملة.".to_string(),
                    ));
                };

                // PID-reuse guard: re-verify live OS process name matches bound expected_process_name
                let mut sys = System::new();
                sys.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(*pid)]), true);
                let live_name = sys
                    .process(Pid::from_u32(*pid))
                    .map(|p| p.name().to_string_lossy().into_owned());

                match live_name {
                    Some(ref actual) if actual.eq_ignore_ascii_case(expected_name) => {}
                    Some(actual) => {
                        self.security.audit(
                            "AI_PID_REUSE_BLOCKED",
                            peer_ip,
                            Some(caller_id),
                            &format!(
                                "alias={alias} pid={pid} expected={expected_name} actual={actual}"
                            ),
                        );
                        return Err(AiError::ProcessMismatch(
                            "تم إلغاء التنفيذ: تغيّر اسم العملية لهذا المعرف (حماية إعادة استخدام PID)."
                                .to_string(),
                        ));
                    }
                    None => {
                        return Err(AiError::ProcessMismatch(
                            "العملية المطلوبة انتهت بالفعل قبل التأكيد.".to_string(),
                        ));
                    }
                }

                match self.telemetry.kill_process(*pid) {
                    Ok(_) => {
                        self.security.audit(
                            "AI_PROCESS_KILLED",
                            peer_ip,
                            Some(caller_id),
                            &format!("alias={alias} pid={pid}"),
                        );
                        format!("تم إنهاء العملية ({alias}) بنجاح بعد التحقق.")
                    }
                    Err(KillError::ForbiddenCritical(name)) => {
                        return Err(AiError::ExecutionFailed(format!(
                            "محظور إنهاء عملية نظام حرجة: {name}"
                        )));
                    }
                    Err(KillError::NotFound(_)) => {
                        return Err(AiError::ProcessMismatch(
                            "العملية لم تعد موجودة.".to_string(),
                        ));
                    }
                    Err(KillError::Failed(msg)) => {
                        return Err(AiError::ExecutionFailed(msg));
                    }
                }
            }
            SafeCommand::RunDeckMacro { preset } => {
                self.deck
                    .run_macro(preset, &self.continuity, &self.input)
                    .map_err(AiError::ExecutionFailed)?
            }
            SafeCommand::RunDeckAction { action_id } => self.deck
                .run_deck_button(action_id, &self.continuity, &self.input)
                .map_err(AiError::ExecutionFailed)?,
            SafeCommand::SmartGuard { action, threshold_percent, seconds } => {
                self.continuity.schedule_smart_guard(
                    "cpu_quiet", action, *threshold_percent, *seconds, false,
                ).map_err(AiError::ExecutionFailed)?;
                format!("تم تفعيل الحارس الذكي قبل {}.", crate::continuity::action_label_ar(action))
            }
            _ => "تم التأكيد.".to_string(),
        };

        self.security.audit(
            "AI_CONFIRM_EXECUTED",
            peer_ip,
            Some(caller_id),
            &format!("summary={}", pending.summary_ar),
        );

        Ok(AiConfirmResponse {
            executed: true,
            action_summary_ar: pending.summary_ar,
            reply_ar,
            command: pending.command,
        })
    }

    async fn query_byok_llm(
        &self,
        api_key: &str,
        scrubbed_prompt: &str,
        snap: &TelemetrySnapshot,
        power_status: &PowerStatus,
        aliased_processes: &[OutboundProcessView],
    ) -> Result<(SafeCommand, Option<String>, Option<String>), String> {
        let (selected_primary, selected_fallback) = self.providers.selected_pair();
        let api_key = selected_primary.as_ref().map(|provider| provider.api_key.clone()).unwrap_or_else(|| api_key.to_string());
        let endpoint = selected_primary.as_ref().map(|provider| provider.endpoint.clone()).unwrap_or_else(|| {
            std::env::var("JISR_AI_ENDPOINT")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "https://api.openai.com/v1/chat/completions".to_string())
        });
        let model = selected_primary.as_ref().map(|provider| provider.model.clone()).unwrap_or_else(|| {
            std::env::var("JISR_AI_MODEL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "gpt-4o-mini".to_string())
        });

        let system_prompt = r#"You are Jisr (جِسر), a safe, zero-knowledge PC assistant. Understand Egyptian colloquial Arabic and English; reply in the user's language, normally Egyptian Arabic.
Never invent, output, or execute shell commands, scripts, PowerShell, arbitrary paths, or unregistered actions. Output exactly one JSON object with no markdown and only these SafeCommand kinds. A plan must contain 1-5 sequential steps, each an object using one of these same safe kinds (no nested plans):
{"kind":"multi_step_plan","steps":[{"kind":"start_pomodoro","action":"start","focus_minutes":25,"break_minutes":5},{"kind":"set_volume","command":"volume_mute"}]}
Allowed kinds: schedule_shutdown(action shutdown|restart|sleep|lock, seconds 0..86400, force false); abort_power; set_volume(command volume_up|volume_down|volume_mute|media_play_pause|media_next|media_prev|screen_off); toggle_awake(enabled); start_pomodoro(action start|pause|reset|skip, focus_minutes 5..90, break_minutes 1..30); run_deck_action(action_id exact registered deck button id); run_deck_macro(preset only cinema_sleep|night_render|instant_privacy|deep_focus); smart_guard(action shutdown|restart|sleep|lock, threshold_percent 1..100, seconds 1..86400); open_url(url http:// or https:// only); clipboard_set(text); scratchpad_append(content); open_folder(folder drops|send only); kill_aliased_process(alias proc_N); reply_only(message_ar).
Power-affecting actions and any plan step that can trigger power must never be treated as already confirmed. The server will require its explicit confirm_nonce; do not claim it ran. Never imply success for unregistered action ids. For performance/health questions, use the supplied live telemetry numbers and do not invent values. Keep replies concise."#;

        let telemetry_context = json!({
            "cpu_percent": snap.cpu_percent,
            "ram_percent": snap.ram_percent,
            "ram_used_gb": snap.ram_used_gb,
            "ram_total_gb": snap.ram_total_gb,
            "disk_free_gb": snap.disks.iter().map(|disk| disk.free_gb).sum::<f64>(),
            "uptime_seconds": snap.uptime_seconds,
            "idle_seconds": snap.idle_seconds,
            "battery_percent": snap.battery_percent,
            "on_ac": snap.on_ac,
            "active_timer": power_status.timer.base.active,
            "timer_action": power_status.timer.base.action,
            "timer_remaining_seconds": power_status.timer.remaining_seconds,
            "smart_guard_active": power_status.smart_guard.active,
            "smart_guard_kind": power_status.smart_guard.kind,
            "awake_mode": power_status.awake_mode,
            "aliased_processes": aliased_processes
        });

        let user_msg = format!(
            "Telemetry (anonymized): {}\nUser request: {}",
            telemetry_context, scrubbed_prompt
        );

        let body = json!({
            "model": model,
            "temperature": 0.1,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_msg }
            ]
        });

        let mut primary_request = self.http_client.post(&endpoint).json(&body);
        if !api_key.is_empty() {
            primary_request = primary_request.bearer_auth(api_key);
        }
        let primary_result = primary_request.send().await;
        let should_fallback = matches!(&primary_result, Err(error) if error.is_timeout())
            || matches!(&primary_result, Ok(response) if response.status().as_u16() == 429);
        let resp = if should_fallback {
            if let Some(fallback) = selected_fallback {
                let mut fallback_body = body.clone();
                fallback_body["model"] = json!(fallback.model);
                let mut fallback_request = self.http_client.post(&fallback.endpoint).json(&fallback_body);
                if !fallback.api_key.is_empty() {
                    fallback_request = fallback_request.bearer_auth(fallback.api_key);
                }
                fallback_request.send().await.map_err(|e| format!("Fallback provider request failed: {e}"))?
            } else {
                primary_result.map_err(|e| format!("BYOK request failed: {e}"))?
            }
        } else {
            primary_result.map_err(|e| format!("BYOK request failed: {e}"))?
        };

        if !resp.status().is_success() {
            return Err(format!("BYOK HTTP status {}", resp.status()));
        }

        let parsed: LlmChatResponse = resp
            .json()
            .await
            .map_err(|e| format!("BYOK JSON decode failed: {e}"))?;
        let raw_content = parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .ok_or_else(|| "Empty LLM response".to_string())?;

        let stripped = strip_markdown_fences(&raw_content);
        let payload: LlmParsedPayload = serde_json::from_str(&stripped)
            .map_err(|e| format!("LLM command JSON parse failed: {e}"))?;

        Ok((payload.command, payload.summary_ar, payload.reply_ar))
    }

    /// Generates an ASCII-safe 3-line English diagnostic summary (zero PII/paths/PIDs)
    /// for `GET /api/v1/reports/pdf?ai=1`.
    pub async fn summarize_for_pdf_report(
        &self,
        status: &PowerStatus,
        telemetry: &TelemetrySnapshot,
    ) -> Option<String> {
        let deterministic = format!(
            "CPU load is {}% (avg {}%, peak {}%) and RAM usage is {}% ({:.1}/{:.1} GB). \
System uptime is {}h {}m with {}s user idle time. \
Power scheduler is {} and awake mode is {}.",
            telemetry.cpu_percent,
            telemetry.stats.cpu_avg,
            telemetry.stats.cpu_peak,
            telemetry.ram_percent,
            telemetry.ram_used_gb,
            telemetry.ram_total_gb,
            telemetry.uptime_seconds / 3600,
            (telemetry.uptime_seconds % 3600) / 60,
            telemetry.idle_seconds,
            if status.timer.base.active {
                "active"
            } else {
                "idle"
            },
            if status.awake_mode { "on" } else { "off" }
        );

        let offline_only = self.offline_only.load(Ordering::SeqCst);
        if offline_only || !self.security.policy().ai_brain.enabled {
            return Some(deterministic);
        }

        let api_key = std::env::var("JISR_AI_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        if api_key.is_empty() {
            return Some(deterministic);
        }

        let endpoint = std::env::var("JISR_AI_ENDPOINT")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "https://api.openai.com/v1/chat/completions".to_string());
        let model = std::env::var("JISR_AI_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "gpt-4o-mini".to_string());

        let aliased: Vec<OutboundProcessView> = telemetry
            .top_processes
            .iter()
            .take(4)
            .enumerate()
            .map(|(i, p)| OutboundProcessView {
                alias: format!("proc_{}", i + 1),
                cpu_percent: p.cpu_percent,
                memory_mb: p.memory_mb,
            })
            .collect();

        let anon_stats = json!({
            "cpu_percent": telemetry.cpu_percent,
            "cpu_avg": telemetry.stats.cpu_avg,
            "cpu_peak": telemetry.stats.cpu_peak,
            "ram_percent": telemetry.ram_percent,
            "ram_used_gb": telemetry.ram_used_gb,
            "ram_total_gb": telemetry.ram_total_gb,
            "uptime_seconds": telemetry.uptime_seconds,
            "idle_seconds": telemetry.idle_seconds,
            "timer_active": status.timer.base.active,
            "awake_mode": status.awake_mode,
            "top_aliased_processes": aliased
        });

        let body = json!({
            "model": model,
            "temperature": 0.2,
            "messages": [
                {
                    "role": "system",
                    "content": "Summarize these anonymized PC health metrics in exactly 3 short plain-ASCII English sentences. No markdown, no PII, no paths, no PIDs."
                },
                {
                    "role": "user",
                    "content": anon_stats.to_string()
                }
            ]
        });

        let Ok(resp) = self
            .http_client
            .post(&endpoint)
            .bearer_auth(&api_key)
            .json(&body)
            .send()
            .await
        else {
            return Some(deterministic);
        };

        if !resp.status().is_success() {
            return Some(deterministic);
        }

        let Ok(parsed) = resp.json::<LlmChatResponse>().await else {
            return Some(deterministic);
        };

        let Some(raw) = parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
        else {
            return Some(deterministic);
        };

        let scrubbed = scrub_text(&raw);
        let ascii_only: String = scrubbed
            .chars()
            .map(|c| {
                if c.is_ascii() && !c.is_control() {
                    c
                } else {
                    ' '
                }
            })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");

        if ascii_only.is_empty() {
            Some(deterministic)
        } else {
            Some(ascii_only)
        }
    }
}

fn strip_markdown_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_fence = if trimmed.starts_with("```") {
        let mut lines: Vec<&str> = trimmed.lines().collect();
        if !lines.is_empty() && lines[0].trim_start().starts_with("```") {
            lines.remove(0);
        }
        if !lines.is_empty() && lines[lines.len() - 1].trim() == "```" {
            lines.pop();
        }
        lines.join("\n")
    } else {
        trimmed.to_string()
    };

    let candidate = without_fence.trim();
    if let (Some(start), Some(end)) = (candidate.find('{'), candidate.rfind('}')) {
        if start <= end {
            return candidate[start..=end].to_string();
        }
    }
    candidate.to_string()
}

fn offline_fallback_parse(
    prompt: &str,
    snap: &TelemetrySnapshot,
    power_status: &PowerStatus,
    aliased: &[OutboundProcessView],
) -> SafeCommand {
    let lower = prompt.to_ascii_lowercase();

    let asks_status = ["تقيل", "تقيلة", "وضع الجهاز", "أداء الجهاز", "حالة الجهاز", "performance", "device status", "computer slow"]
        .iter().any(|phrase| lower.contains(phrase));
    if asks_status {
        let disk_free_gb = snap.disks.iter().map(|disk| disk.free_gb).sum::<f64>();
        return SafeCommand::ReplyOnly {
            message_ar: format!(
                "ملخص حي: CPU {}%، RAM {}% ({:.1}/{:.1} GB)، المساحة الحرة {:.1} GB. المؤقت {}{}، الحارس الذكي {}.",
                snap.cpu_percent,
                snap.ram_percent,
                snap.ram_used_gb,
                snap.ram_total_gb,
                disk_free_gb,
                if power_status.timer.base.active { "شغال" } else { "متوقف" },
                if power_status.timer.base.active { format!(" ({} ثانية)", power_status.timer.remaining_seconds) } else { String::new() },
                if power_status.smart_guard.active { "شغال" } else { "متوقف" },
            ),
        };
    }

    let asks_focus = lower.contains("pomodoro") || lower.contains("focus session") || prompt.contains("جلسة تركيز") || prompt.contains("بومودورو");
    let asks_mute = lower.contains("mute") || prompt.contains("كتم") || prompt.contains("اكتم");
    if asks_focus && asks_mute {
        let mut steps = vec![
            SafeCommand::StartPomodoro { action: "start".to_string(), focus_minutes: Some(25), break_minutes: Some(5) },
            SafeCommand::SetVolume { command: "volume_mute".to_string() },
        ];
        if lower.contains("shutdown") || lower.contains("shut down") || prompt.contains("اطفي الجهاز") || prompt.contains("اقفل الجهاز") {
            steps.push(SafeCommand::ScheduleShutdown { action: "shutdown".to_string(), seconds: 600, force: false });
        }
        return SafeCommand::MultiStepPlan { steps };
    }
    if prompt.contains("افتح مجلد المستلم") || prompt.contains("افتح مجلد الإرسال") || lower.contains("open send folder") {
        return SafeCommand::OpenFolder { folder: "send".to_string() };
    }
    if prompt.contains("افتح مجلد drops") || lower.contains("open drops folder") {
        return SafeCommand::OpenFolder { folder: "drops".to_string() };
    }
    if prompt.contains("لقطة شاشة") || lower.contains("screenshot") {
        return SafeCommand::RunDeckAction { action_id: "btn_screenshot".to_string() };
    }

    // 1. Abort active timer
    if lower.contains("abort")
        || lower.contains("cancel")
        || prompt.contains("الغاء")
        || prompt.contains("إلغاء")
        || prompt.contains("الغي")
        || prompt.contains("الغِ")
        || prompt.contains("وقف الإغلاق")
        || prompt.contains("وقف الاغلاق")
    {
        return SafeCommand::AbortPower;
    }

    // 2. Kill aliased process (`proc_N`)
    if lower.contains("kill")
        || lower.contains("terminate")
        || lower.contains("stop proc_")
        || prompt.contains("اقفل proc")
        || prompt.contains("انهي proc")
        || prompt.contains("أنهي proc")
        || prompt.contains("اقتل proc")
        || prompt.contains("وقف proc")
    {
        if let Some(alias) = extract_proc_alias(&lower) {
            return SafeCommand::KillAliasedProcess { alias };
        }
    }

    // 3. Deck macros
    if lower.contains("cinema") || prompt.contains("سينمائي") {
        return SafeCommand::RunDeckMacro {
            preset: "cinema_sleep".to_string(),
        };
    }
    if lower.contains("render") || prompt.contains("رندر") {
        return SafeCommand::RunDeckMacro {
            preset: "night_render".to_string(),
        };
    }
    if lower.contains("privacy") || prompt.contains("خصوصية") {
        return SafeCommand::RunDeckMacro {
            preset: "instant_privacy".to_string(),
        };
    }
    if lower.contains("deep focus") || prompt.contains("تركيز عميق") {
        return SafeCommand::RunDeckMacro {
            preset: "deep_focus".to_string(),
        };
    }

    // 4. Volume controls
    if lower.contains("mute") || prompt.contains("كتم") || prompt.contains("اكتم") {
        return SafeCommand::SetVolume {
            command: "volume_mute".to_string(),
        };
    }
    if lower.contains("volume up")
        || lower.contains("louder")
        || prompt.contains("علي الصوت")
        || prompt.contains("ارفع الصوت")
        || prompt.contains("زود الصوت")
    {
        return SafeCommand::SetVolume {
            command: "volume_up".to_string(),
        };
    }
    if lower.contains("volume down")
        || lower.contains("quieter")
        || prompt.contains("وطي الصوت")
        || prompt.contains("اخفض الصوت")
        || prompt.contains("قلل الصوت")
    {
        return SafeCommand::SetVolume {
            command: "volume_down".to_string(),
        };
    }

    // 5. Night mode / screen off
    if lower.contains("night")
        || prompt.contains("ليلي")
        || prompt.contains("الوضع الليل")
        || prompt.contains("اطفي الشاشة")
        || prompt.contains("إطفاء الشاشة")
    {
        let disable = lower.contains("off")
            || lower.contains("disable")
            || prompt.contains("ايقاف")
            || prompt.contains("إيقاف")
            || prompt.contains("افتح")
            || prompt.contains("شغل الشاشة");
        return SafeCommand::ToggleNightMode { enabled: !disable };
    }

    // 6. Awake mode
    if lower.contains("awake")
        || prompt.contains("اليقظة")
        || prompt.contains("صاحي")
        || prompt.contains("منع السكون")
    {
        let disable = lower.contains("off")
            || lower.contains("disable")
            || prompt.contains("ايقاف")
            || prompt.contains("إيقاف")
            || prompt.contains("وقف");
        return SafeCommand::ToggleAwake { enabled: !disable };
    }

    // 7. Pomodoro
    if lower.contains("pomodoro")
        || lower.contains("focus")
        || prompt.contains("بومودورو")
        || prompt.contains("تركيز")
    {
        let action = if lower.contains("pause") || prompt.contains("ايقاف مؤقت") || prompt.contains("وقف") {
            "pause"
        } else if lower.contains("reset") || prompt.contains("اعادة") || prompt.contains("إعادة") {
            "reset"
        } else if lower.contains("skip") || prompt.contains("تخطي") {
            "skip"
        } else {
            "start"
        };
        let mins = extract_first_number(&lower).map(|n| n.clamp(5, 90) as u32);
        return SafeCommand::StartPomodoro {
            action: action.to_string(),
            focus_minutes: mins,
            break_minutes: None,
        };
    }

    // 8. Power scheduling (shutdown / restart / sleep / hibernate / lock)
    let power_action = if lower.contains("restart")
        || lower.contains("reboot")
        || prompt.contains("ريستارت")
        || prompt.contains("اعادة تشغيل")
        || prompt.contains("إعادة تشغيل")
    {
        Some("restart")
    } else if lower.contains("hibernate") || prompt.contains("اسبات") || prompt.contains("إسبات") {
        Some("hibernate")
    } else if lower.contains("sleep") || prompt.contains("سكون") || prompt.contains("نام") {
        Some("sleep")
    } else if lower.contains("lock") || prompt.contains("قفل الشاشة") || prompt.contains("اقفل الشاشة") {
        Some("lock")
    } else if lower.contains("shutdown")
        || lower.contains("power off")
        || prompt.contains("اطفي")
        || prompt.contains("إيقاف التشغيل")
        || prompt.contains("ايقاف التشغيل")
        || prompt.contains("اقفل الجهاز")
        || prompt.contains("قفل الجهاز")
    {
        Some("shutdown")
    } else {
        None
    };

    if let Some(act) = power_action {
        let secs = parse_duration_seconds(&lower, prompt, act);
        return SafeCommand::ScheduleShutdown {
            action: act.to_string(),
            seconds: secs,
            force: false,
        };
    }

    // 9. Status / telemetry question
    if lower.contains("cpu")
        || lower.contains("ram")
        || lower.contains("status")
        || lower.contains("health")
        || prompt.contains("حالة")
        || prompt.contains("المعالج")
        || prompt.contains("الرام")
        || prompt.contains("الذاكرة")
        || prompt.contains("تقرير")
    {
        let top_proc = aliased
            .first()
            .map(|p| format!(" وأعلى عملية {} ({:.1}% معالج)", p.alias, p.cpu_percent))
            .unwrap_or_default();
        let timer_note = if power_status.timer.base.active {
            format!(
                " يوجد مؤقت نشط ({}) متبقي له {} ثانية.",
                power_status.timer.action_ar, power_status.timer.remaining_seconds
            )
        } else {
            " لا يوجد مؤقت إغلاق نشط حاليًا.".to_string()
        };
        return SafeCommand::ReplyOnly {
            message_ar: format!(
                "الوضع المحلي (بدون مفتاح ذكاء اصطناعي): المعالج {}% والذاكرة {}% ({:.1}/{:.1} GB){}.{}",
                snap.cpu_percent,
                snap.ram_percent,
                snap.ram_used_gb,
                snap.ram_total_gb,
                top_proc,
                timer_note
            ),
        };
    }

    SafeCommand::ReplyOnly {
        message_ar: "أنا شغال حاليًا في الوضع المحلي (بدون اتصال AI خارجي). تقدر تطلب مني: إغلاق أو إعادة تشغيل بعد مدة، إلغاء المؤقت، رفع/خفض/كتم الصوت، الوضع الليلي، وضع اليقظة، بومودورو، أو عرض حالة الجهاز.".to_string(),
    }
}

fn extract_proc_alias(lower: &str) -> Option<String> {
    for idx in 1..=6 {
        let token = format!("proc_{idx}");
        if lower.contains(&token) {
            return Some(token);
        }
    }
    None
}

fn extract_first_number(lower: &str) -> Option<u64> {
    let mut digits = String::new();
    for ch in lower.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u64>().ok()
    }
}

fn parse_duration_seconds(lower: &str, original: &str, action: &str) -> u64 {
    let Some(num) = extract_first_number(lower) else {
        return match action {
            "lock" | "sleep" | "hibernate" => 0,
            _ => 900,
        };
    };

    if lower.contains("hour")
        || lower.contains("hr")
        || original.contains("ساع")
    {
        num.saturating_mul(3600).clamp(0, 86_400)
    } else if lower.contains("sec")
        || original.contains("ثان")
        || original.contains("ثوان")
    {
        num.clamp(0, 86_400)
    } else {
        num.saturating_mul(60).clamp(0, 86_400)
    }
}
