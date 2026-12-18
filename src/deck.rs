//! Multi-page JSON Stream Deck (`config/deck_config.json`) & preset smart macros.

use crate::continuity::ContinuityManager;
use crate::input::{InputController, RemoteCommand, SafeHotkey};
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
    pub category: String,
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

#[allow(clippy::too_many_arguments)]
fn deck_button(
    id: &str,
    label: &str,
    icon: &str,
    tint: &str,
    kind: &str,
    action: &str,
    category: &str,
    subtitle: &str,
) -> DeckButton {
    DeckButton {
        id: id.to_string(),
        label: label.to_string(),
        icon: icon.to_string(),
        tint: tint.to_string(),
        kind: kind.to_string(),
        action: action.to_string(),
        category: category.to_string(),
        payload: json!({ "subtitle": subtitle }),
    }
}

fn default_deck_config() -> DeckConfig {
    DeckConfig {
        pages: vec![
            DeckPage {
                id: "quick-shortcuts".to_string(),
                title: "اختصارات سريعة".to_string(),
                buttons: vec![
                    // النوافذ والنظام
                    deck_button(
                        "btn_win_d",
                        "إظهار سطح المكتب",
                        "monitor",
                        "blue",
                        "hotkey",
                        "win_d",
                        "system",
                        "Win+D — تصغير كل النوافذ فوراً",
                    ),
                    deck_button(
                        "btn_screenshot",
                        "لقطة شاشة",
                        "camera",
                        "teal",
                        "hotkey",
                        "win_shift_s",
                        "system",
                        "Win+Shift+S — قصاصة الشاشة",
                    ),
                    deck_button(
                        "btn_snap_right",
                        "تقسيم النافذة يمين",
                        "panel-right",
                        "blue",
                        "hotkey",
                        "win_right",
                        "system",
                        "Win+→ — تثبيت النافذة يمين",
                    ),
                    deck_button(
                        "btn_snap_left",
                        "تقسيم النافذة يسار",
                        "panel-left",
                        "blue",
                        "hotkey",
                        "win_left",
                        "system",
                        "Win+← — تثبيت النافذة يسار",
                    ),
                    deck_button(
                        "btn_alt_tab",
                        "تبديل النافذة",
                        "app-window",
                        "neutral",
                        "hotkey",
                        "alt_tab",
                        "system",
                        "Alt+Tab — تنقل سريع بين النوافذ",
                    ),
                    deck_button(
                        "btn_win_tab",
                        "عرض المهام",
                        "layers",
                        "neutral",
                        "hotkey",
                        "win_tab",
                        "system",
                        "Win+Tab — Task View",
                    ),
                    deck_button(
                        "btn_vdesk_next",
                        "سطح مكتب افتراضي تالي",
                        "chevron-right",
                        "teal",
                        "hotkey",
                        "ctrl_win_right",
                        "system",
                        "Ctrl+Win+→ — Desktop التالي",
                    ),
                    deck_button(
                        "btn_vdesk_prev",
                        "سطح مكتب افتراضي سابق",
                        "chevron-left",
                        "teal",
                        "hotkey",
                        "ctrl_win_left",
                        "system",
                        "Ctrl+Win+← — Desktop السابق",
                    ),
                    deck_button(
                        "btn_task_manager",
                        "مدير المهام",
                        "activity",
                        "yellow",
                        "hotkey",
                        "ctrl_shift_esc",
                        "system",
                        "Ctrl+Shift+Esc — Task Manager",
                    ),
                    // الدراسة والتصفح
                    deck_button(
                        "btn_new_tab",
                        "تبويب جديد",
                        "plus",
                        "blue",
                        "hotkey",
                        "ctrl_t",
                        "study",
                        "Ctrl+T — تبويب جديد",
                    ),
                    deck_button(
                        "btn_reopen_tab",
                        "استرجاع تبويب مقفول",
                        "rotate-ccw",
                        "blue",
                        "hotkey",
                        "ctrl_shift_t",
                        "study",
                        "Ctrl+Shift+T — إعادة فتح آخر تبويب",
                    ),
                    deck_button(
                        "btn_fullscreen",
                        "ملء الشاشة",
                        "maximize",
                        "teal",
                        "hotkey",
                        "f11",
                        "study",
                        "F11 — تشغيل/إيقاف ملء الشاشة",
                    ),
                    deck_button(
                        "btn_copy",
                        "نسخ",
                        "copy",
                        "neutral",
                        "hotkey",
                        "ctrl_c",
                        "study",
                        "Ctrl+C — نسخ التحديد",
                    ),
                    deck_button(
                        "btn_paste",
                        "لصق",
                        "clipboard",
                        "neutral",
                        "hotkey",
                        "ctrl_v",
                        "study",
                        "Ctrl+V — لصق",
                    ),
                    deck_button(
                        "btn_undo",
                        "تراجع",
                        "undo",
                        "neutral",
                        "hotkey",
                        "ctrl_z",
                        "study",
                        "Ctrl+Z — تراجع",
                    ),
                    deck_button(
                        "btn_find",
                        "بحث",
                        "search",
                        "yellow",
                        "hotkey",
                        "ctrl_f",
                        "study",
                        "Ctrl+F — بحث داخل الصفحة",
                    ),
                    deck_button(
                        "btn_zoom_in",
                        "تكبير",
                        "zoom-in",
                        "teal",
                        "hotkey",
                        "ctrl_zoom_in",
                        "study",
                        "Ctrl+= — تكبير العرض",
                    ),
                    deck_button(
                        "btn_zoom_out",
                        "تصغير",
                        "zoom-out",
                        "teal",
                        "hotkey",
                        "ctrl_zoom_out",
                        "study",
                        "Ctrl+- — تصغير العرض",
                    ),
                    // الميديا والشاشة
                    deck_button(
                        "btn_media_play",
                        "تشغيل / إيقاف الميديا",
                        "play",
                        "yellow",
                        "media",
                        "media_play_pause",
                        "media",
                        "Media Play/Pause",
                    ),
                    deck_button(
                        "btn_media_next",
                        "التالي",
                        "skip-forward",
                        "blue",
                        "media",
                        "media_next",
                        "media",
                        "المقطع التالي",
                    ),
                    deck_button(
                        "btn_media_prev",
                        "السابق",
                        "skip-back",
                        "blue",
                        "media",
                        "media_prev",
                        "media",
                        "المقطع السابق",
                    ),
                    deck_button(
                        "btn_volume_mute",
                        "كتم / تشغيل الصوت",
                        "volume-x",
                        "neutral",
                        "media",
                        "volume_mute",
                        "media",
                        "Mute / Unmute",
                    ),
                    deck_button(
                        "btn_screen_off",
                        "إطفاء الشاشة فقط",
                        "monitor-off",
                        "teal",
                        "media",
                        "screen_off",
                        "media",
                        "الجهاز يفضل شغّال",
                    ),
                    deck_button(
                        "btn_ping_sound",
                        "رنين للجهاز",
                        "bell",
                        "yellow",
                        "media",
                        "ping_sound",
                        "media",
                        "تنبيه صوتي سريع",
                    ),
                ],
            },
            DeckPage {
                id: "smart-routines".to_string(),
                title: "روتين ذكي".to_string(),
                buttons: vec![
                    deck_button(
                        "btn_cinema_sleep",
                        "نوم سينمائي",
                        "moon",
                        "yellow",
                        "macro",
                        "cinema_sleep",
                        "media",
                        "خفض الصوت + إطفاء الشاشة + إغلاق 30د",
                    ),
                    deck_button(
                        "btn_night_render",
                        "رندر ليلي",
                        "cpu",
                        "blue",
                        "macro",
                        "night_render",
                        "system",
                        "يقظة ثم إغلاق عند هدوء المعالج <12%",
                    ),
                    deck_button(
                        "btn_instant_privacy",
                        "خصوصية فورية",
                        "lock",
                        "teal",
                        "macro",
                        "instant_privacy",
                        "system",
                        "كتم الصوت + قفل + إطفاء الشاشة",
                    ),
                    deck_button(
                        "btn_deep_focus",
                        "تركيز عميق",
                        "zap",
                        "neutral",
                        "macro",
                        "deep_focus",
                        "study",
                        "وضع اليقظة وإلغاء الحارس الذكي",
                    ),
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
                match btn.kind.as_str() {
                    "hotkey" => {
                        if SafeHotkey::from_id(&btn.action).is_none() {
                            return Err(format!("اختصار كيبورد غير مسموح: {}", btn.action));
                        }
                    }
                    "media" => {
                        if RemoteCommand::from_id(&btn.action).is_none() {
                            return Err(format!("أمر وسائط غير مسموح: {}", btn.action));
                        }
                    }
                    "macro" => {
                        if !matches!(
                            btn.action.as_str(),
                            "cinema_sleep" | "night_render" | "instant_privacy" | "deep_focus"
                        ) {
                            return Err(format!("روتين غير معروف: {}", btn.action));
                        }
                    }
                    "power" => {
                        if !matches!(
                            btn.action.as_str(),
                            "shutdown" | "restart" | "sleep" | "hibernate" | "lock" | "abort"
                        ) {
                            return Err(format!("أمر طاقة غير مسموح: {}", btn.action));
                        }
                    }
                    _ => {}
                }
                if !btn.category.is_empty()
                    && !matches!(btn.category.as_str(), "system" | "study" | "media")
                {
                    return Err(format!("فئة زر غير معروفة: {}", btn.category));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_deck_config_is_valid_and_categorized() {
        let cfg = default_deck_config();
        assert!(DeckManager::validate_config(&cfg).is_ok());
        let buttons: Vec<&DeckButton> = cfg.pages.iter().flat_map(|p| p.buttons.iter()).collect();
        assert_eq!(buttons.len(), 28);
        for category in ["system", "study", "media"] {
            assert!(buttons.iter().any(|b| b.category == category));
        }
        for action in [
            "win_d",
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
            assert!(
                buttons.iter().any(|b| b.kind == "hotkey" && b.action == action),
                "missing deck hotkey {action}"
            );
        }
        for action in [
            "volume_mute",
            "media_play_pause",
            "media_next",
            "media_prev",
            "screen_off",
        ] {
            assert!(buttons
                .iter()
                .any(|b| b.kind == "media" && b.action == action));
        }
    }

    #[test]
    fn validate_rejects_unknown_hotkey_and_category() {
        let mut cfg = default_deck_config();
        cfg.pages[0].buttons[0].action = "win+r".to_string();
        assert!(DeckManager::validate_config(&cfg).is_err());

        let mut cfg = default_deck_config();
        cfg.pages[0].buttons[0].category = "unknown".to_string();
        assert!(DeckManager::validate_config(&cfg).is_err());
    }
}
