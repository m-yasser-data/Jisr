//! Least-Privilege Local MCP Server (`src/mcp.rs`):
//! - JSON-RPC 2.0 runtime over `--mcp-stdio` (zero non-JSON-RPC bytes on stdout) and HTTP `POST /mcp`
//! - Protocol version `"2024-11-05"` (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/read`)
//! - Strict `[mcp]` policy flag enforcement from `config/security.toml`
//! - High-risk tools (`jisr_clipboard_read`, `jisr_clipboard_write`, `jisr_run_deck_macro`) disabled by default (`-32003` `"permission-denied"`)
//! - Destructive actions (`shutdown`, `kill_process`, `panic_lock`, `file_delete`, raw shell, file overwrite, security config mutation) permanently excluded (`-32003` `"permission-denied"`)
//! - Every `tools/call` and `resources/read` audited via `SecurityManager::audit("MCP_CALL", ...)`

use crate::ai_brain::AiOrchestrator;
use crate::continuity::ContinuityManager;
use crate::deck::DeckManager;
use crate::files::FileCageManager;
use crate::input::InputController;
use crate::reports::render_report_pdf;
use crate::security::SecurityManager;
use crate::telemetry::TelemetryHub;
use chrono::Local;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::net::IpAddr;
use std::sync::Arc;

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
const ERR_PARSE: i64 = -32700;
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;
const ERR_INTERNAL: i64 = -32603;
const ERR_PERMISSION_DENIED: i64 = -32003;

pub enum McpDispatchOutcome {
    Notification,
    Response(Value),
}

pub struct McpRuntime {
    security: Arc<SecurityManager>,
    continuity: Arc<ContinuityManager>,
    deck: Arc<DeckManager>,
    input: Arc<InputController>,
    telemetry: Arc<TelemetryHub>,
    files: Arc<FileCageManager>,
    ai_brain: Arc<AiOrchestrator>,
}

impl McpRuntime {
    pub fn new(
        security: Arc<SecurityManager>,
        continuity: Arc<ContinuityManager>,
        deck: Arc<DeckManager>,
        input: Arc<InputController>,
        telemetry: Arc<TelemetryHub>,
        files: Arc<FileCageManager>,
        ai_brain: Arc<AiOrchestrator>,
    ) -> Arc<Self> {
        Arc::new(Self {
            security,
            continuity,
            deck,
            input,
            telemetry,
            files,
            ai_brain,
        })
    }

    pub async fn handle_raw_request(
        &self,
        raw_json: &str,
        peer_ip: Option<IpAddr>,
        actor: Option<&str>,
    ) -> McpDispatchOutcome {
        let val: Value = match serde_json::from_str(raw_json) {
            Ok(v) => v,
            Err(e) => {
                return McpDispatchOutcome::Response(json_rpc_err(
                    Value::Null,
                    ERR_PARSE,
                    &format!("Parse error: {e}"),
                ));
            }
        };

        let Some(obj) = val.as_object() else {
            return McpDispatchOutcome::Response(json_rpc_err(
                Value::Null,
                ERR_INVALID_REQUEST,
                "Invalid Request: expected JSON object",
            ));
        };

        let has_id = obj.contains_key("id");
        let id = obj.get("id").cloned().unwrap_or(Value::Null);

        let jsonrpc_ok = obj
            .get("jsonrpc")
            .and_then(|v| v.as_str())
            .map(|s| s == "2.0")
            .unwrap_or(false);
        let Some(method) = obj.get("method").and_then(|v| v.as_str()) else {
            if !has_id {
                return McpDispatchOutcome::Notification;
            }
            return McpDispatchOutcome::Response(json_rpc_err(
                id,
                ERR_INVALID_REQUEST,
                "Invalid Request: missing method",
            ));
        };

        if !jsonrpc_ok {
            if !has_id {
                return McpDispatchOutcome::Notification;
            }
            return McpDispatchOutcome::Response(json_rpc_err(
                id,
                ERR_INVALID_REQUEST,
                "Invalid Request: jsonrpc must be \"2.0\"",
            ));
        }

        let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));

        // JSON-RPC 2.0 notification: no "id" member -> process silently & emit zero response bytes
        if !has_id {
            if method == "tools/call" || method == "resources/read" {
                let target = params
                    .get("name")
                    .or_else(|| params.get("uri"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown");
                self.security.audit(
                    "MCP_CALL",
                    peer_ip,
                    actor,
                    &format!("notification method={method} target={target}"),
                );
            }
            return McpDispatchOutcome::Notification;
        }

        let resp = match method {
            "initialize" => json_rpc_ok(
                id,
                json!({
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "jisr-mcp",
                        "version": "1.0.0"
                    }
                }),
            ),
            "notifications/initialized" | "ping" => json_rpc_ok(id, json!({})),
            "tools/list" => json_rpc_ok(id, json!({ "tools": self.list_enabled_tools() })),
            "tools/call" => self.handle_tools_call(id, &params, peer_ip, actor).await,
            "resources/list" => json_rpc_ok(id, json!({ "resources": list_resources() })),
            "resources/read" => self.handle_resources_read(id, &params, peer_ip, actor),
            _ => json_rpc_err(
                id,
                ERR_METHOD_NOT_FOUND,
                &format!("Method not found: {method}"),
            ),
        };

        McpDispatchOutcome::Response(resp)
    }

    fn list_enabled_tools(&self) -> Vec<Value> {
        let pol = &self.security.policy().mcp;
        let mut tools = Vec::new();

        if pol.allow_telemetry {
            tools.push(json!({
                "name": "jisr_get_telemetry",
                "description": "Read live PC telemetry (CPU, RAM, disks, network, uptime, battery, top processes, and Pomodoro state).",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }));
        }

        if pol.allow_volume {
            tools.push(json!({
                "name": "jisr_set_volume",
                "description": "Adjust host PC audio volume (volume_up, volume_down, or volume_mute).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "command": {
                            "type": "string",
                            "enum": ["volume_up", "volume_down", "volume_mute"]
                        }
                    },
                    "required": ["command"],
                    "additionalProperties": false
                }
            }));
        }

        if pol.allow_night_mode {
            tools.push(json!({
                "name": "jisr_toggle_night_mode",
                "description": "Toggle PC night mode (turns display off when enabled, wakes cursor when disabled).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "enabled": { "type": "boolean" }
                    },
                    "required": ["enabled"],
                    "additionalProperties": false
                }
            }));
        }

        if pol.allow_pomodoro {
            tools.push(json!({
                "name": "jisr_start_pomodoro",
                "description": "Control the Jisr Pomodoro focus timer (start, pause, reset, skip).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": {
                            "type": "string",
                            "enum": ["start", "pause", "reset", "skip"]
                        },
                        "focus_minutes": { "type": "integer", "minimum": 5, "maximum": 90 },
                        "break_minutes": { "type": "integer", "minimum": 1, "maximum": 30 }
                    },
                    "required": ["action"],
                    "additionalProperties": false
                }
            }));
        }

        if pol.allow_pdf_report {
            tools.push(json!({
                "name": "jisr_generate_pdf_report",
                "description": "Generate an A4 pure-Rust PC health PDF report and save it uniquely into Jisr_Send (respecting the 5 GB free HDD guard).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "include_ai_summary": { "type": "boolean" }
                    },
                    "additionalProperties": false
                }
            }));
        }

        if pol.allow_list_shared_files {
            tools.push(json!({
                "name": "jisr_list_shared_files",
                "description": "List safe files inside the Jisr_Drops and Jisr_Send cages.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }));
        }

        if pol.allow_clipboard_read {
            tools.push(json!({
                "name": "jisr_clipboard_read",
                "description": "Read text currently in the host PC clipboard.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }));
        }

        if pol.allow_clipboard_write {
            tools.push(json!({
                "name": "jisr_clipboard_write",
                "description": "Write plain text to the host PC clipboard.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string", "maxLength": 16384 }
                    },
                    "required": ["text"],
                    "additionalProperties": false
                }
            }));
        }

        if pol.allow_deck_macros {
            tools.push(json!({
                "name": "jisr_run_deck_macro",
                "description": "Run a preset Jisr Stream Deck macro.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "preset": {
                            "type": "string",
                            "enum": ["cinema_sleep", "night_render", "instant_privacy", "deep_focus"]
                        }
                    },
                    "required": ["preset"],
                    "additionalProperties": false
                }
            }));
        }

        tools
    }

    async fn handle_tools_call(
        &self,
        id: Value,
        params: &Value,
        peer_ip: Option<IpAddr>,
        actor: Option<&str>,
    ) -> Value {
        let Some(tool_name) = params.get("name").and_then(|v| v.as_str()) else {
            return json_rpc_err(id, ERR_INVALID_PARAMS, "Missing tool name");
        };
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        self.security.audit(
            "MCP_CALL",
            peer_ip,
            actor,
            &format!("tools/call name={tool_name}"),
        );

        if self.security.is_panic_locked() {
            return json_rpc_err(
                id,
                ERR_PERMISSION_DENIED,
                "permission-denied: Panic Lock is active",
            );
        }

        if is_permanently_excluded_tool(tool_name) {
            return json_rpc_err(
                id,
                ERR_PERMISSION_DENIED,
                "permission-denied: destructive or security-mutating tool is permanently excluded from MCP",
            );
        }

        let pol = &self.security.policy().mcp;
        match tool_name {
            "jisr_get_telemetry" => {
                if !pol.allow_telemetry {
                    return permission_denied(id, tool_name);
                }
                let lan_ip = self
                    .security
                    .active_lan_ip()
                    .map(|ip| ip.to_string())
                    .unwrap_or_else(|| "127.0.0.1".to_string());
                let snap = self.telemetry.snapshot(lan_ip);
                let pomo = self.telemetry.get_pomodoro();
                tool_ok_json(
                    id,
                    &json!({
                        "telemetry": &*snap,
                        "pomodoro": pomo
                    }),
                )
            }
            "jisr_set_volume" => {
                if !pol.allow_volume {
                    return permission_denied(id, tool_name);
                }
                let cmd = args
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !matches!(cmd, "volume_up" | "volume_down" | "volume_mute") {
                    return json_rpc_err(
                        id,
                        ERR_INVALID_PARAMS,
                        "command must be one of: volume_up, volume_down, volume_mute",
                    );
                }
                match self.input.trigger_remote_command(cmd) {
                    Ok(res) => tool_ok_json(id, &res),
                    Err(e) => json_rpc_err(id, ERR_INTERNAL, &e),
                }
            }
            "jisr_toggle_night_mode" => {
                if !pol.allow_night_mode {
                    return permission_denied(id, tool_name);
                }
                let Some(enabled) = args.get("enabled").and_then(|v| v.as_bool()) else {
                    return json_rpc_err(id, ERR_INVALID_PARAMS, "Missing boolean 'enabled'");
                };
                match self.ai_brain.apply_night_mode(enabled) {
                    Ok(state) => tool_ok_json(
                        id,
                        &json!({
                            "night_mode": state,
                            "screen_off": state
                        }),
                    ),
                    Err(e) => json_rpc_err(id, ERR_INTERNAL, &e),
                }
            }
            "jisr_start_pomodoro" => {
                if !pol.allow_pomodoro {
                    return permission_denied(id, tool_name);
                }
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("start");
                let focus_minutes = args
                    .get("focus_minutes")
                    .and_then(|v| v.as_u64())
                    .map(|v| v.clamp(5, 90) as u32);
                let break_minutes = args
                    .get("break_minutes")
                    .and_then(|v| v.as_u64())
                    .map(|v| v.clamp(1, 30) as u32);
                match self
                    .telemetry
                    .control_pomodoro(action, focus_minutes, break_minutes)
                {
                    Ok(pomo) => tool_ok_json(id, &pomo),
                    Err(e) => json_rpc_err(id, ERR_INVALID_PARAMS, &e),
                }
            }
            "jisr_generate_pdf_report" => {
                if !pol.allow_pdf_report {
                    return permission_denied(id, tool_name);
                }
                let include_ai = args
                    .get("include_ai_summary")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let status = self.continuity.get_status();
                let lan_ip = self
                    .security
                    .active_lan_ip()
                    .map(|ip| ip.to_string())
                    .unwrap_or_else(|| "127.0.0.1".to_string());
                let snap = self.telemetry.snapshot(lan_ip);
                let ai_summary = if include_ai {
                    self.ai_brain.summarize_for_pdf_report(&status, &snap).await
                } else {
                    None
                };

                let pdf_bytes = match render_report_pdf(
                    &status,
                    &snap,
                    self.security.is_lan_active(),
                    ai_summary.as_deref(),
                ) {
                    Ok(b) => b,
                    Err(e) => return json_rpc_err(id, ERR_INTERNAL, &e),
                };

                let stem = format!("jisr-report-{}", Local::now().format("%Y%m%d-%H%M%S"));
                match self.files.save_unique_send_file(&stem, "pdf", &pdf_bytes) {
                    Ok(entry) => tool_ok_json(
                        id,
                        &json!({
                            "filename": entry.name,
                            "bytes": entry.size_bytes,
                            "created_at": entry.modified_at
                        }),
                    ),
                    Err(e) => json_rpc_err(id, ERR_INTERNAL, &e),
                }
            }
            "jisr_list_shared_files" => {
                if !pol.allow_list_shared_files {
                    return permission_denied(id, tool_name);
                }
                let snap = self.files.snapshot();
                tool_ok_json(id, &snap)
            }
            "jisr_clipboard_read" => {
                if !pol.allow_clipboard_read {
                    return permission_denied(id, tool_name);
                }
                match self.continuity.get_clipboard_text() {
                    Ok(text) => tool_ok_json(id, &json!({ "text": text })),
                    Err(e) => json_rpc_err(id, ERR_INTERNAL, &e),
                }
            }
            "jisr_clipboard_write" => {
                if !pol.allow_clipboard_write {
                    return permission_denied(id, tool_name);
                }
                let Some(text) = args.get("text").and_then(|v| v.as_str()) else {
                    return json_rpc_err(id, ERR_INVALID_PARAMS, "Missing string 'text'");
                };
                match self.continuity.set_clipboard_text(text) {
                    Ok(()) => tool_ok_json(id, &json!({ "ok": true })),
                    Err(e) => json_rpc_err(id, ERR_INTERNAL, &e),
                }
            }
            "jisr_run_deck_macro" => {
                if !pol.allow_deck_macros {
                    return permission_denied(id, tool_name);
                }
                let Some(preset) = args.get("preset").and_then(|v| v.as_str()) else {
                    return json_rpc_err(id, ERR_INVALID_PARAMS, "Missing string 'preset'");
                };
                match self.deck.run_macro(preset, &self.continuity, &self.input) {
                    Ok(message) => tool_ok_json(id, &json!({ "ok": true, "message": message })),
                    Err(e) => json_rpc_err(id, ERR_INVALID_PARAMS, &e),
                }
            }
            _ => json_rpc_err(
                id,
                ERR_METHOD_NOT_FOUND,
                &format!("Unknown tool: {tool_name}"),
            ),
        }
    }

    fn handle_resources_read(
        &self,
        id: Value,
        params: &Value,
        peer_ip: Option<IpAddr>,
        actor: Option<&str>,
    ) -> Value {
        let Some(uri) = params.get("uri").and_then(|v| v.as_str()) else {
            return json_rpc_err(id, ERR_INVALID_PARAMS, "Missing resource 'uri'");
        };

        self.security.audit(
            "MCP_CALL",
            peer_ip,
            actor,
            &format!("resources/read uri={uri}"),
        );

        if self.security.is_panic_locked() {
            return json_rpc_err(
                id,
                ERR_PERMISSION_DENIED,
                "permission-denied: Panic Lock is active",
            );
        }

        match uri {
            "jisr://system/telemetry" => {
                if !self.security.policy().mcp.allow_telemetry {
                    return json_rpc_err(
                        id,
                        ERR_PERMISSION_DENIED,
                        "permission-denied: telemetry resource is disabled by [mcp] policy",
                    );
                }
                let lan_ip = self
                    .security
                    .active_lan_ip()
                    .map(|ip| ip.to_string())
                    .unwrap_or_else(|| "127.0.0.1".to_string());
                let snap = self.telemetry.snapshot(lan_ip);
                let text = serde_json::to_string_pretty(&*snap).unwrap_or_default();
                json_rpc_ok(
                    id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": text
                        }]
                    }),
                )
            }
            "jisr://workspace/scratchpad" => match self.continuity.get_scratchpad() {
                Ok(data) => json_rpc_ok(
                    id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "text/markdown",
                            "text": data.content
                        }]
                    }),
                ),
                Err(e) => json_rpc_err(id, ERR_INTERNAL, &e),
            },
            "jisr://deck/config" => {
                let cfg = self.deck.get_config();
                let text = serde_json::to_string_pretty(&cfg).unwrap_or_default();
                json_rpc_ok(
                    id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": text
                        }]
                    }),
                )
            }
            _ => json_rpc_err(id, ERR_INVALID_PARAMS, &format!("Unknown resource URI: {uri}")),
        }
    }
}

fn list_resources() -> Vec<Value> {
    vec![
        json!({
            "uri": "jisr://system/telemetry",
            "name": "Jisr System Telemetry",
            "description": "Live CPU, RAM, storage, network, and top process telemetry.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "jisr://workspace/scratchpad",
            "name": "Jisr Shared Scratchpad",
            "description": "Live Markdown scratchpad shared between host PC and paired devices.",
            "mimeType": "text/markdown"
        }),
        json!({
            "uri": "jisr://deck/config",
            "name": "Jisr Stream Deck Config",
            "description": "Configured Jisr Stream Deck pages and buttons.",
            "mimeType": "application/json"
        }),
    ]
}

fn is_permanently_excluded_tool(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "shutdown"
            | "jisr_shutdown"
            | "power_schedule"
            | "jisr_power_schedule"
            | "kill_process"
            | "jisr_kill_process"
            | "panic_lock"
            | "jisr_panic_lock"
            | "file_delete"
            | "jisr_file_delete"
            | "delete_file"
            | "file_overwrite"
            | "write_file"
            | "raw_shell"
            | "shell"
            | "exec"
            | "cmd"
            | "powershell"
            | "security_config"
            | "mutate_security_config"
            | "update_security_config"
    )
}

fn permission_denied(id: Value, tool_name: &str) -> Value {
    json_rpc_err(
        id,
        ERR_PERMISSION_DENIED,
        &format!("permission-denied: tool '{tool_name}' is disabled in config/security.toml [mcp]"),
    )
}

fn json_rpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn json_rpc_err(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

fn tool_ok_json(id: Value, payload: &impl serde::Serialize) -> Value {
    let text = serde_json::to_string_pretty(payload).unwrap_or_else(|_| "{}".to_string());
    json_rpc_ok(
        id,
        json!({
            "content": [{
                "type": "text",
                "text": text
            }],
            "isError": false
        }),
    )
}

/// Runs the local MCP JSON-RPC 2.0 server over `stdin`/`stdout`.
/// Zero non-JSON-RPC bytes are ever written to `stdout`.
pub fn run_stdio(mcp: Arc<McpRuntime>, security: Arc<SecurityManager>) {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("jisr-mcp: failed to start runtime: {e}");
            security.audit("MCP_STDIO_ERROR", None, Some("mcp_stdio"), &e.to_string());
            security.flush_audit_log();
            return;
        }
    };

    security.audit("MCP_STDIO_STARTED", None, Some("mcp_stdio"), "stdio session started");

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out_lock = stdout.lock();

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        match rt.block_on(mcp.handle_raw_request(trimmed, None, Some("mcp_stdio"))) {
            McpDispatchOutcome::Notification => {}
            McpDispatchOutcome::Response(resp) => {
                if let Ok(serialized) = serde_json::to_string(&resp) {
                    if writeln!(out_lock, "{serialized}").is_err() {
                        break;
                    }
                    let _ = out_lock.flush();
                }
            }
        }
    }

    security.audit("MCP_STDIO_EXITED", None, Some("mcp_stdio"), "stdio EOF");
    security.flush_audit_log();
}
