//! Multi-page JSON Stream Deck (`config/deck_config.json`) & preset smart macros.

use crate::continuity::ContinuityManager;
use crate::input::InputController;
use crate::security::atomic_write_file;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckButton {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub tint: String,
    pub kind: String,
    pub action: String,
    #[serde(default)]
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckPage {
    pub id: String,
    pub title: String,
    pub buttons: Vec<DeckButton>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckConfig {
    pub pages: Vec<DeckPage>,
}

fn default_deck_config() -> DeckConfig {
    DeckConfig {
        pages: vec![
            DeckPage {
                id: "smart-routines".to_string(),
                title: "روتين ذكي".to_string(),
                buttons: vec![
                    DeckButton {
                        id: "btn_cinema_sleep".to_string(),
                        label: "نوم سينمائي".to_string(),
                        icon: "moon".to_string(),
                        tint: "yellow".to_string(),
                        kind: "macro".to_string(),
                        action: "cinema_sleep".to_string(),
                        payload: json!({ "subtitle": "خفض الصوت + إطفاء الشاشة + إغلاق 30د" }),
                    },
                    DeckButton {
                        id: "btn_night_render".to_string(),
                        label: "رندر ليلي".to_string(),
                        icon: "cpu".to_string(),
                        tint: "blue".to_string(),
                        kind: "macro".to_string(),
                        action: "night_render".to_string(),
                        payload: json!({ "subtitle": "يقظة ثم إغلاق عند هدوء المعالج <12%" }),
                    },
                    DeckButton {
                        id: "btn_instant_privacy".to_string(),
                        label: "خصوصية فورية".to_string(),
                        icon: "lock".to_string(),
                        tint: "teal".to_string(),
                        kind: "macro".to_string(),
                        action: "instant_privacy".to_string(),
                        payload: json!({ "subtitle": "كتم الصوت + قفل + إطفاء الشاشة" }),
                    },
                    DeckButton {
                        id: "btn_deep_focus".to_string(),
                        label: "تركيز عميق".to_string(),
                        icon: "zap".to_string(),
                        tint: "neutral".to_string(),
                        kind: "macro".to_string(),
                        action: "deep_focus".to_string(),
                        payload: json!({ "subtitle": "وضع اليقظة وإلغاء الحارس الذكي" }),
                    },
                ],
            },
            DeckPage {
                id: "media-control".to_string(),
                title: "وسائط وتحكم".to_string(),
                buttons: vec![
                    DeckButton {
                        id: "btn_media_play".to_string(),
                        label: "تشغيل / إيقاف".to_string(),
                        icon: "play".to_string(),
                        tint: "yellow".to_string(),
                        kind: "media".to_string(),
                        action: "media_play_pause".to_string(),
                        payload: json!({}),
                    },
                    DeckButton {
                        id: "btn_media_next".to_string(),
                        label: "التالي".to_string(),
                        icon: "skip-forward".to_string(),
                        tint: "blue".to_string(),
                        kind: "media".to_string(),
                        action: "media_next".to_string(),
                        payload: json!({}),
                    },
                    DeckButton {
                        id: "btn_media_prev".to_string(),
                        label: "السابق".to_string(),
                        icon: "skip-back".to_string(),
                        tint: "blue".to_string(),
                        kind: "media".to_string(),
                        action: "media_prev".to_string(),
                        payload: json!({}),
                    },
                    DeckButton {
                        id: "btn_volume_mute".to_string(),
                        label: "كتم الصوت".to_string(),
                        icon: "volume-x".to_string(),
                        tint: "neutral".to_string(),
                        kind: "media".to_string(),
                        action: "volume_mute".to_string(),
                        payload: json!({}),
                    },
                    DeckButton {
                        id: "btn_screen_off".to_string(),
                        label: "إطفاء الشاشة".to_string(),
                        icon: "monitor-off".to_string(),
                        tint: "teal".to_string(),
                        kind: "media".to_string(),
                        action: "screen_off".to_string(),
                        payload: json!({}),
                    },
                    DeckButton {
                        id: "btn_ping_sound".to_string(),
                        label: "رنين للجهاز".to_string(),
                        icon: "bell".to_string(),
                        tint: "yellow".to_string(),
                        kind: "media".to_string(),
                        action: "ping_sound".to_string(),
                        payload: json!({}),
                    },
                ],
            },
        ],
    }
}

pub struct DeckManager {
    config_path: PathBuf,
    inner: RwLock<DeckConfig>,
}

impl DeckManager {
    pub fn load(config_dir: &Path) -> Arc<Self> {
        let config_path = config_dir.join("deck_config.json");
        let cfg = match fs::read_to_string(&config_path)
            .ok()
            .and_then(|s| serde_json::from_str::<DeckConfig>(&s).ok())
        {
            Some(parsed) if Self::validate_config(&parsed).is_ok() => parsed,
            _ => {
                let seeded = default_deck_config();
                if let Ok(json_str) = serde_json::to_string_pretty(&seeded) {
                    let _ = atomic_write_file(&config_path, json_str.as_bytes());
                }
                seeded
            }
        };

        Arc::new(Self {
            config_path,
            inner: RwLock::new(cfg),
        })
    }

    fn validate_config(cfg: &DeckConfig) -> Result<(), String> {
        if cfg.pages.is_empty() || cfg.pages.len() > 8 {
            return Err("يجب أن يحتوي التكوين على 1 إلى 8 صفحات فقط.".to_string());
        }
        for page in &cfg.pages {
            if page.id.trim().is_empty() || page.title.trim().is_empty() {
                return Err("معرّف وعنوان الصفحة مطلوبان.".to_string());
            }
            if page.buttons.len() > 24 {
                return Err("الحد الأقصى 24 زرًا في كل صفحة.".to_string());
            }
            for btn in &page.buttons {
                if btn.id.trim().is_empty() || btn.label.trim().is_empty() {
                    return Err("كل زر يجب أن يحتوي على معرّف واسم.".to_string());
                }
                if !matches!(
                    btn.kind.as_str(),
                    "macro" | "media" | "hotkey" | "power" | "open_url"
                ) {
                    return Err(format!("نوع زر غير مدعوم: {}", btn.kind));
                }
                if btn.action.trim().is_empty() {
                    return Err("إجراء الزر لا يمكن أن يكون فارغًا.".to_string());
                }
            }
        }
        Ok(())
    }

    pub fn get_config(&self) -> DeckConfig {
        self.inner
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| default_deck_config())
    }

    pub fn save_config(&self, cfg: DeckConfig) -> Result<DeckConfig, String> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| "Deck lock poisoned".to_string())?;
        Self::validate_config(&cfg)?;
        let json_str = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
        atomic_write_file(&self.config_path, json_str.as_bytes())?;
        *guard = cfg.clone();
        Ok(cfg)
    }

    pub fn run_macro(
        &self,
        preset: &str,
        continuity: &ContinuityManager,
        input: &InputController,
    ) -> Result<String, String> {
        match preset {
            "cinema_sleep" => {
                let _ = input.trigger_remote_command("volume_down");
                let _ = input.trigger_remote_command("volume_down");
                let _ = input.trigger_remote_command("screen_off");
                continuity.record_screen_off_event();
                continuity.schedule("shutdown", 1800, false, "روتين النوم السينمائي (30د)", true)?;
                Ok("تم تفعيل وضع النوم السينمائي (إغلاق بعد 30د + إطفاء الشاشة)".to_string())
            }
            "night_render" => {
                continuity.set_awake_mode(true);
                continuity.schedule_smart_guard("cpu_quiet", "shutdown", 12, 180, false)?;
                Ok("تم تفعيل وضع التحميل والرندر الليلي (يقظة حتى هدوء المعالج <12% لـ 3 دقائق)".to_string())
            }
            "instant_privacy" => {
                let _ = input.trigger_remote_command("volume_mute");
                let _ = continuity.schedule("lock", 0, false, "قفل الخصوصية الفوري", true);
                let _ = input.trigger_remote_command("screen_off");
                continuity.record_screen_off_event();
                Ok("تم كتم الصوت وقفل الشاشة وإطفاؤها فورًا".to_string())
            }
            "deep_focus" => {
                continuity.set_awake_mode(true);
                continuity.cancel_smart_guard();
                Ok("تم تفعيل جلسة التركيز والعمل المستمر (منع السكون)".to_string())
            }
            _ => Err("روتين غير معروف.".to_string()),
        }
    }

    pub fn run_deck_button(
        &self,
        button_id: &str,
        continuity: &ContinuityManager,
        input: &InputController,
    ) -> Result<String, String> {
        let button = {
            let guard = self.inner.read().map_err(|_| "Deck lock poisoned".to_string())?;
            guard
                .pages
                .iter()
                .flat_map(|p| p.buttons.iter())
                .find(|b| b.id == button_id)
                .cloned()
        }
        .ok_or_else(|| format!("الزر غير موجود: {button_id}"))?;

        match button.kind.as_str() {
            "macro" => self.run_macro(&button.action, continuity, input),
            "media" => {
                let res = input.trigger_remote_command(&button.action)?;
                if button.action == "screen_off" {
                    continuity.record_screen_off_event();
                }
                let lbl = res
                    .get("label_ar")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&button.label);
                Ok(format!("تم تنفيذ: {lbl}"))
            }
            "hotkey" => {
                input.handle_input_control("hotkey", &json!({ "key": button.action }))?;
                Ok(format!("تم إرسال الاختصار: {}", button.label))
            }
            "power" => {
                if button.action == "abort" {
                    continuity.abort()?;
                    Ok("تم إلغاء المؤقت النشط".to_string())
                } else {
                    let secs = button
                        .payload
                        .get("seconds")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(900);
                    let force = button
                        .payload
                        .get("force")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let comment = button
                        .payload
                        .get("comment")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&button.label);
                    continuity.schedule(&button.action, secs, force, comment, true)?;
                    Ok(format!("تم تنفيذ أمر الطاقة: {}", button.label))
                }
            }
            "open_url" => {
                let url = button
                    .payload
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&button.action);
                continuity.open_url_on_pc(url)?;
                Ok(format!("تم فتح الرابط: {}", button.label))
            }
            other => Err(format!("نوع زر غير مدعوم: {other}")),
        }
    }
}
