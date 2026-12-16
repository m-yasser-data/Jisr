//! Obsidian & Copper Design System A4 RTL HTML & headless Chromium PDF exporter.

use crate::power::{PowerStatus, Telemetry};
use chrono::Local;
use rand::rngs::OsRng;
use rand::Rng;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
static PDF_RENDER_LOCK: Mutex<()> = Mutex::new(());

const OBSIDIAN_COPPER_CSS: &str = r#"
@page { size: A4 portrait; margin: 0; }
:root {
  --obsidian: #1C1917; --obsidian-elevated: #24201D; --obsidian-chip: #292524; --obsidian-border: #35302C;
  --ink-secondary: #57534E; --ink-muted: #78716C; --paper: #FAF8F5; --white: #FFFFFF; --stone: #F5F2EB;
  --border-hairline: #E7E5E4; --border-strong: #D6D3D1; --copper: #C2410C; --copper-dark: #9A3412;
  --copper-tint: #FFF7ED; --copper-border: #FED7AA; --pine: #1E3A2F; --pine-accent: #2D6A4F;
  --pine-tint: #F2F6F4; --pine-border: #C6D8D0; --amber: #F59E0B; --amber-deep: #D97706;
  --radius-sm: 4px; --radius-md: 6px;
}
*, *::before, *::after { box-sizing: border-box; }
html, body {
  margin: 0; padding: 0; width: 210mm; background: var(--paper); color: var(--obsidian);
  font-family: 'IBM Plex Sans Arabic', 'Cairo', 'Noto Sans Arabic', 'Segoe UI', sans-serif;
  font-size: 10.2pt; line-height: 1.62; direction: rtl;
  -webkit-print-color-adjust: exact; print-color-adjust: exact;
}
.ltr, .en-term { direction: ltr; unicode-bidi: embed; font-family: 'Inter', 'Segoe UI', sans-serif; }
.mono { direction: ltr; unicode-bidi: embed; font-family: 'JetBrains Mono', 'Consolas', monospace; font-variant-numeric: tabular-nums; }
.slide {
  width: 210mm; height: 297mm; padding: 12mm 14mm 11mm 14mm;
  display: flex; flex-direction: column; justify-content: space-between;
  page-break-after: always; break-after: page; position: relative; overflow: hidden; background: var(--paper);
}
.slide:last-child { page-break-after: auto; break-after: auto; }
.slide.cover-slide {
  background-color: var(--obsidian);
  background-image: radial-gradient(rgba(250, 248, 245, 0.055) 1px, transparent 1px);
  background-size: 16px 16px; color: var(--paper); padding: 16mm 16mm 14mm 16mm;
}
.cover-top { display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid var(--obsidian-border); padding-bottom: 10px; }
.cover-brand-group { display: flex; align-items: center; gap: 10px; }
.cover-brand-pill { background: var(--copper); color: var(--white); padding: 3px 10px; border-radius: var(--radius-sm); font-family: 'JetBrains Mono', 'Inter', monospace; font-weight: 700; font-size: 8.8pt; letter-spacing: 0.05em; }
.cover-series { color: #D6D3D1; font-size: 9pt; font-weight: 600; }
.cover-version-pill { background: var(--obsidian-chip); color: var(--amber); border: 1px solid var(--obsidian-border); padding: 3px 10px; border-radius: var(--radius-sm); font-family: 'JetBrains Mono', monospace; font-size: 8.4pt; font-weight: 700; }
.cover-hero { background: var(--obsidian-elevated); border: 1px solid var(--obsidian-border); border-right: 5px solid var(--amber); border-radius: var(--radius-md); padding: 20px 22px; margin-top: 14px; }
.cover-kicker { display: inline-block; color: var(--amber); font-family: 'JetBrains Mono', sans-serif; font-size: 8.5pt; font-weight: 700; letter-spacing: 0.04em; margin-bottom: 8px; }
.cover-title { font-size: 26pt; font-weight: 700; line-height: 1.28; color: var(--paper); margin: 0 0 10px 0; }
.cover-desc { font-size: 10.4pt; line-height: 1.65; color: #D6D3D1; margin: 0 0 14px 0; }
.cover-meta-row { display: flex; flex-wrap: wrap; gap: 8px; padding-top: 12px; border-top: 1px solid var(--obsidian-border); }
.cover-meta-chip { background: var(--obsidian); border: 1px solid var(--obsidian-border); color: #E7E5E4; padding: 3px 10px; border-radius: var(--radius-sm); font-size: 8.4pt; font-weight: 600; }
.cover-meta-chip strong { color: var(--amber); }
.cover-diagram { background: var(--paper); border: 1px solid var(--obsidian-border); border-radius: var(--radius-md); padding: 13px 15px; margin: 12px 0; color: var(--obsidian); }
.cover-pillars { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }
.cover-pillar { background: var(--obsidian-elevated); border: 1px solid var(--obsidian-border); border-top: 3px solid var(--copper); border-radius: var(--radius-md); padding: 11px 12px; }
.cover-pillar.amber { border-top-color: var(--amber); }
.cover-pillar.pine { border-top-color: var(--pine-accent); }
.cover-pillar-title { font-size: 9.6pt; font-weight: 700; color: var(--paper); margin: 0 0 4px 0; }
.cover-pillar-text { font-size: 8.6pt; line-height: 1.52; color: #D6D3D1; margin: 0; }
.cover-footer { display: flex; justify-content: space-between; align-items: center; border-top: 1px solid var(--obsidian-border); padding-top: 10px; margin-top: 10px; font-size: 8.4pt; color: #A8A29E; }
.cover-page-badge { background: var(--obsidian-chip); color: var(--amber); border: 1px solid var(--amber-deep); padding: 2px 9px; border-radius: var(--radius-sm); font-family: 'JetBrains Mono', monospace; font-weight: 700; font-size: 8.6pt; }
.page-header { display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid var(--border-strong); padding-bottom: 7px; margin-bottom: 10px; font-size: 8.4pt; font-weight: 600; }
.header-brand { display: flex; align-items: center; gap: 8px; color: var(--ink-secondary); }
.brand-pill { background: var(--obsidian); color: var(--amber); padding: 2px 8px; border-radius: var(--radius-sm); font-family: 'JetBrains Mono', monospace; font-weight: 700; font-size: 8pt; letter-spacing: 0.04em; }
.header-tags { display: flex; align-items: center; gap: 6px; }
.unit-pill { background: var(--pine-tint); color: var(--pine); border: 1px solid var(--pine-border); padding: 2px 8px; border-radius: var(--radius-sm); font-size: 8.2pt; font-weight: 700; }
.source-tag { background: var(--white); color: var(--obsidian); border: 1px solid var(--border-hairline); border-right: 3px solid var(--copper); padding: 2px 8px; border-radius: var(--radius-sm); font-size: 8.2pt; font-weight: 600; }
.page-body { flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 9px; }
.title-block { background: var(--white); border: 1px solid var(--border-hairline); border-right: 4px solid var(--copper); border-radius: var(--radius-md); padding: 10px 14px; }
.title-kicker { font-size: 8pt; font-weight: 700; color: var(--copper); letter-spacing: 0.03em; margin-bottom: 2px; }
.page-title { font-size: 15.5pt; font-weight: 700; color: var(--obsidian); margin: 0; line-height: 1.3; }
.page-subtitle { font-size: 9.5pt; color: var(--pine); font-weight: 600; margin: 3px 0 0 0; }
.def-box { background: var(--pine-tint); border: 1px solid var(--pine-border); border-right: 4px solid var(--pine); border-radius: var(--radius-md); padding: 10px 13px; }
.def-header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 4px; }
.def-title { color: var(--pine); font-weight: 700; font-size: 10pt; }
.def-badge { background: var(--pine); color: var(--white); font-size: 7.8pt; padding: 1px 7px; border-radius: var(--radius-sm); font-weight: 700; }
.term-bar { display: flex; flex-wrap: wrap; gap: 6px; background: var(--obsidian); color: var(--paper); padding: 7px 11px; border-radius: var(--radius-md); align-items: center; }
.term-bar-label { color: var(--amber); font-weight: 700; font-size: 8.6pt; margin-left: 4px; }
.term-item { display: inline-flex; align-items: center; gap: 6px; background: var(--obsidian-chip); border: 1px solid var(--obsidian-border); color: var(--paper); padding: 2px 8px; border-radius: var(--radius-sm); font-size: 8.5pt; font-weight: 600; }
.term-en { font-family: 'JetBrains Mono', monospace; color: var(--amber); font-weight: 700; font-size: 8pt; direction: ltr; unicode-bidi: embed; }
.explain-box { background: var(--white); border: 1px solid var(--border-hairline); border-right: 4px solid var(--obsidian); border-radius: var(--radius-md); padding: 10px 13px; }
.explain-header { display: flex; align-items: center; gap: 8px; margin-bottom: 5px; }
.explain-title { background: var(--obsidian); color: var(--amber); font-weight: 700; font-size: 9pt; padding: 2px 9px; border-radius: var(--radius-sm); }
.explain-sub { color: var(--copper); font-weight: 700; font-size: 9.5pt; }
.alert-box { background: var(--copper-tint); border: 1px solid var(--copper-border); border-right: 4px solid var(--copper); border-radius: var(--radius-md); padding: 9px 13px; }
.alert-title { color: var(--copper-dark); font-weight: 700; font-size: 9.5pt; margin-bottom: 3px; }
.quiz-box { background: var(--obsidian); color: var(--paper); padding: 10px 14px; border-right: 4px solid var(--amber); border-radius: var(--radius-md); font-size: 9.5pt; }
.quiz-title { color: var(--amber); font-weight: 700; font-size: 9.3pt; margin-bottom: 3px; }
.quiz-ans { margin-top: 5px; padding-top: 5px; border-top: 1px solid var(--obsidian-border); font-size: 9pt; color: #E7E5E4; }
.quiz-ans strong { color: var(--amber); }
.table-wrap { border: 1px solid var(--border-strong); border-radius: var(--radius-md); overflow: hidden; }
table.mono-table { width: 100%; border-collapse: collapse; font-size: 9pt; line-height: 1.45; }
table.mono-table th { background: var(--obsidian); color: var(--paper); font-weight: 700; padding: 6.5px 10px; text-align: right; border-bottom: 1px solid var(--obsidian-border); }
table.mono-table th.accent-th { background: var(--copper); color: var(--white); }
table.mono-table td { padding: 5px 10px; border-bottom: 1px solid var(--border-hairline); vertical-align: top; background: var(--white); }
table.mono-table tr:last-child td { border-bottom: none; }
table.mono-table tr:nth-child(even) td { background: var(--stone); }
.grid-3 { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 9px; }
.card-panel { background: var(--white); border: 1px solid var(--border-hairline); border-top: 3px solid var(--pine); border-radius: var(--radius-md); padding: 9px 11px; font-size: 9.2pt; }
.card-panel.copper-top { border-top-color: var(--copper); }
.card-panel.amber-top { border-top-color: var(--obsidian); }
.card-head { font-weight: 700; font-size: 9.4pt; color: var(--pine); margin-bottom: 4px; }
.card-panel.copper-top .card-head { color: var(--copper); }
.card-panel.amber-top .card-head { background: var(--obsidian); color: var(--amber); display: inline-block; padding: 1px 7px; border-radius: var(--radius-sm); font-size: 8.6pt; }
.page-footer { display: flex; justify-content: space-between; align-items: center; border-top: 1px solid var(--border-strong); padding-top: 6px; margin-top: 8px; font-size: 8.2pt; font-weight: 600; color: var(--ink-secondary); }
.page-num-badge { background: var(--obsidian); color: var(--amber); padding: 2px 9px; border-radius: var(--radius-sm); font-family: 'JetBrains Mono', monospace; font-weight: 700; font-size: 8.6pt; font-variant-numeric: tabular-nums; }
"#;

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn fmt_hms(seconds: u64) -> String {
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn build_report_html(status: &PowerStatus, telemetry: &Telemetry, lan_enabled: bool) -> String {
    let hostname = escape_html(&telemetry.hostname);
    let lan_ip = escape_html(&telemetry.lan_ip);
    let uptime = fmt_hms(telemetry.uptime_seconds);
    let now_str = Local::now().format("%Y-%m-%d %H:%M").to_string();
    let lan_label = if lan_enabled {
        "نشط (LAN PIN / QR)"
    } else {
        "محلي فقط (127.0.0.1)"
    };

    let status_box = if status.timer.base.active {
        let rem = fmt_hms(status.timer.remaining_seconds);
        let act = escape_html(&status.timer.action_ar);
        let tgt = escape_html(&status.timer.base.target_at);
        let cmd = escape_html(&status.timer.base.command_preview);
        format!(
            r#"<div class="alert-box">
              <div class="alert-title">حالة المؤقت النشط // {act}</div>
              <div>يوجد مؤقت نشط حاليًا ينفذ <strong>{act}</strong> بعد <span class="mono">{rem}</span> (موعد التنفيذ: <span class="mono">{tgt}</span>). الأمر المرجعي: <span class="mono">{cmd}</span></div>
            </div>"#
        )
    } else if let Some(ext) = &status.external_shutdown {
        let et = escape_html(&ext.event_time);
        let st = escape_html(&ext.shutdown_type);
        format!(
            r#"<div class="alert-box">
              <div class="alert-title">رصد إيقاف تشغيل خارجي (Windows Event 1074)</div>
              <div>رصد النظام أمر <span class="mono">{st}</span> مُجدولًا من خارج التطبيق عند <span class="mono">{et}</span>. يمكنك إلغاؤه فورًا باستخدام <span class="mono">shutdown /a</span>.</div>
            </div>"#
        )
    } else {
        r#"<div class="def-box">
          <div class="def-header">
            <span class="def-title">الحالة التشغيلية للنظام</span>
            <span class="def-badge">IDLE // مستقر</span>
          </div>
          <div>لا يوجد مؤقت إيقاف تشغيل نشط في اللحظة الحالية. نواة Rust جاهزة لتنفيذ أوامر الطاقة والوسائط من التابلت أو سطح المكتب فورًا.</div>
        </div>"#
            .to_string()
    };

    let mut rows_html = String::new();
    if status.history.is_empty() {
        rows_html.push_str(
            "<tr><td colspan='5' style='text-align:center;color:#57534E;'>لم تُسجّل عمليات جدولة في السجل المحلي بعد.</td></tr>",
        );
    } else {
        for item in status.history.iter().take(6) {
            let ts: String = item
                .timestamp
                .chars()
                .rev()
                .take(8)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            rows_html.push_str(&format!(
                "<tr><td class='mono'>{}</td><td><strong>{}</strong></td><td class='mono'>{}</td><td class='mono'>{}</td><td>{}</td></tr>",
                escape_html(&ts),
                escape_html(&item.action_ar),
                escape_html(&item.event),
                fmt_hms(item.duration_seconds),
                escape_html(&item.note)
            ));
        }
    }

    format!(
        r##"<!DOCTYPE html>
<html lang="ar" dir="rtl">
<head>
  <meta charset="UTF-8" />
  <title>MIQAT — Obsidian Power Glass Report</title>
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link href="https://fonts.googleapis.com/css2?family=IBM+Plex+Sans+Arabic:wght@400;500;600;700&family=Inter:wght@600;700&family=JetBrains+Mono:wght@500;700&display=swap" rel="stylesheet">
  <style>{OBSIDIAN_COPPER_CSS}</style>
</head>
<body>
  <section class="slide cover-slide">
    <div class="cover-top">
      <div class="cover-brand-group">
        <span class="cover-brand-pill">MIQAT // RUST NATIVE</span>
        <span class="cover-series">منظومة التحكم التلقائي في طاقة Windows</span>
      </div>
      <span class="cover-version-pill">v3.0.0 // MIT</span>
    </div>

    <div class="cover-hero">
      <div class="cover-kicker">POWER TELEMETRY &amp; TABLET REMOTE REPORT</div>
      <h1 class="cover-title">التقرير التنفيذي لحالة الطاقة والجدولة التلقائية</h1>
      <p class="cover-desc">توثيق تقني لحالة الجهاز وأوامر الطاقة المجدولة الصادرة عن نواة Rust الأصلية وفق معايير هوية الفحم والنحاس التحريرية (Obsidian &amp; Copper Design System).</p>
      <div class="cover-meta-row">
        <span class="cover-meta-chip">الجهاز: <strong class="mono">{hostname}</strong></span>
        <span class="cover-meta-chip">العنوان الشبكي: <strong class="mono">{lan_ip}</strong></span>
        <span class="cover-meta-chip">التاريخ: <strong class="mono">{now_str}</strong></span>
        <span class="cover-meta-chip">وضع الوصول: <strong>{lan_label}</strong></span>
      </div>
    </div>

    <div class="cover-diagram">
      <svg viewBox="0 0 760 150" width="100%" height="145" xmlns="http://www.w3.org/2000/svg">
        <rect x="18" y="34" width="160" height="82" rx="6" fill="#FAF8F5" stroke="#1C1917" stroke-width="1.5"/>
        <rect x="18" y="34" width="160" height="22" rx="4" fill="#1C1917"/>
        <text x="98" y="49" fill="#F59E0B" font-size="11" font-weight="700" text-anchor="middle" font-family="JetBrains Mono, monospace">01. TABLET PWA</text>
        <text x="98" y="78" fill="#1C1917" font-size="12" font-weight="700" text-anchor="middle">واجهة الزجاج السائل</text>
        <text x="98" y="98" fill="#57534E" font-size="10.5" text-anchor="middle">ربط QR تلقائي 30 يومًا</text>

        <line x1="178" y1="75" x2="228" y2="75" stroke="#C2410C" stroke-width="1.8"/>
        <polygon points="228,70 238,75 228,80" fill="#C2410C"/>

        <rect x="238" y="34" width="180" height="82" rx="6" fill="#F2F6F4" stroke="#1E3A2F" stroke-width="1.5"/>
        <rect x="238" y="34" width="180" height="22" rx="4" fill="#1E3A2F"/>
        <text x="328" y="49" fill="#FFFFFF" font-size="11" font-weight="700" text-anchor="middle" font-family="JetBrains Mono, monospace">02. RUST DAEMON</text>
        <text x="328" y="78" fill="#1C1917" font-size="12" font-weight="700" text-anchor="middle">نواة miqat.exe الأصلية</text>
        <text x="328" y="98" fill="#1E3A2F" font-size="10.5" text-anchor="middle">Event 1074 / 1075 Sync</text>

        <line x1="418" y1="75" x2="468" y2="75" stroke="#1E3A2F" stroke-width="1.8"/>
        <polygon points="468,70 478,75 468,80" fill="#1E3A2F"/>

        <rect x="478" y="34" width="264" height="82" rx="6" fill="#FFF7ED" stroke="#C2410C" stroke-width="1.5"/>
        <rect x="478" y="34" width="264" height="22" rx="4" fill="#C2410C"/>
        <text x="610" y="49" fill="#FFFFFF" font-size="11" font-weight="700" text-anchor="middle" font-family="JetBrains Mono, monospace">03. WIN32 KERNEL</text>
        <text x="610" y="78" fill="#1C1917" font-size="12" font-weight="700" text-anchor="middle">تنفيذ Windows المباشر</text>
        <text x="610" y="98" fill="#9A3412" font-size="10.5" text-anchor="middle">Power / Media / Volume / Screen Off</text>
      </svg>
    </div>

    <div class="cover-pillars">
      <div class="cover-pillar">
        <div class="cover-pillar-title">ملف تنفيذي أصلي بلغة Rust</div>
        <p class="cover-pillar-text">استهلاك ذاكرة ضئيل وإقلاع فوري مع Windows بدون نوافذ طرفية أو تبعيات خارجية.</p>
      </div>
      <div class="cover-pillar amber">
        <div class="cover-pillar-title">تحكم تلقائي من التابلت</div>
        <p class="cover-pillar-text">ربط لمرة واحدة عبر كود QR وتثبيت PWA للتحكم بالطاقة والصوت والشاشة عن بُعد.</p>
      </div>
      <div class="cover-pillar pine">
        <div class="cover-pillar-title">رصد التعارضات الفوري</div>
        <p class="cover-pillar-text">مزامنة مستمرة مع سجل أحداث النظام (1074 / 1075) لإدارة أي جدولة خارجية.</p>
      </div>
    </div>

    <div class="cover-footer">
      <span>ميقات // أداة مفتوحة المصدر بلغة Rust برخصة MIT</span>
      <span class="cover-page-badge">01 / 02</span>
    </div>
  </section>

  <section class="slide">
    <div class="page-header">
      <div class="header-brand">
        <span class="brand-pill">MIQAT</span>
        <span>تقرير التشخيص وسجل الطاقة</span>
      </div>
      <div class="header-tags">
        <span class="unit-pill">SYSTEM TELEMETRY</span>
        <span class="source-tag mono">{hostname}</span>
      </div>
    </div>

    <div class="page-body">
      <div class="title-block">
        <div class="title-kicker">OPERATIONAL SNAPSHOT // اللقطة التشغيلية</div>
        <h2 class="page-title">ملخص القياسات الحية وسجل أوامر الطاقة</h2>
        <p class="page-subtitle">قراءة مباشرة عبر Win32 API لحالة الذاكرة وزمن التشغيل والأوامر المسجلة</p>
      </div>

      {status_box}

      <div class="term-bar">
        <span class="term-bar-label">المؤشرات الحية:</span>
        <span class="term-item">المعالج <span class="term-en">{}%</span></span>
        <span class="term-item">الذاكرة <span class="term-en">{}% ({}/{} GB)</span></span>
        <span class="term-item">مدة التشغيل <span class="term-en">{uptime}</span></span>
        <span class="term-item">الخمول <span class="term-en">{}s</span></span>
        <span class="term-item">الشبكة <span class="term-en">{lan_ip}</span></span>
      </div>

      <div class="grid-3">
        <div class="card-panel">
          <div class="card-head">إيقاف وإعادة التشغيل</div>
          <div>تُنفّذ عبر <span class="mono">shutdown.exe</span> مع دعم فرض الإغلاق <span class="mono">/f</span> ومعالجة التعارض <span class="mono">1190</span>.</div>
        </div>
        <div class="card-panel copper-top">
          <div class="card-head">الوسائط وإطفاء الشاشة</div>
          <div>تحكم مباشر عبر <span class="mono">user32.dll</span> لرفع الصوت، كتمه، وإطفاء الشاشة عن بُعد.</div>
        </div>
        <div class="card-panel amber-top">
          <div class="card-head">التوثيق الشبكي الآمن</div>
          <div>جلسات <span class="mono">HttpOnly</span> ممتدة 30 يومًا ومحمية برمز PIN دائم وكود QR محلي.</div>
        </div>
      </div>

      <div class="explain-box">
        <div class="explain-header">
          <span class="explain-title">ACTIVITY LOG</span>
          <span class="explain-sub">آخر عمليات الجدولة والإلغاء المسجلة</span>
        </div>
        <div class="table-wrap" style="margin-top:6px;">
          <table class="mono-table">
            <thead>
              <tr>
                <th>الوقت</th>
                <th class="accent-th">الإجراء</th>
                <th>الحدث</th>
                <th>المدة</th>
                <th>الملاحظات</th>
              </tr>
            </thead>
            <tbody>{rows_html}</tbody>
          </table>
        </div>
      </div>

      <div class="quiz-box">
        <div class="quiz-title">التوصية التشغيلية // QUICK RECOVERY</div>
        <div>لإلغاء أي مؤقت إيقاف تشغيل نشط فورًا من التابلت أو الطرفية استخدم زر الإلغاء أو <span class="mono">shutdown /a</span>.</div>
        <div class="quiz-ans"><strong>النتيجة:</strong> يُطلق النظام الحدث <span class="mono">1075</span> ويتوقف العد التنازلي فورًا دون فقدان العمل المفتوح.</div>
      </div>
    </div>

    <div class="page-footer">
      <span>MIQAT // Obsidian &amp; Copper Editorial Report (Rust Native)</span>
      <span class="page-num-badge">02 / 02</span>
    </div>
  </section>
</body>
</html>"##,
        telemetry.cpu_percent,
        telemetry.ram_percent,
        telemetry.ram_used_gb,
        telemetry.ram_total_gb,
        telemetry.idle_seconds
    )
}

pub fn find_chromium_binary() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn render_report_pdf(
    status: &PowerStatus,
    telemetry: &Telemetry,
    lan_enabled: bool,
) -> Result<Vec<u8>, String> {
    let _single_flight = PDF_RENDER_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let browser = find_chromium_binary()
        .ok_or_else(|| "لم يتم العثور على Microsoft Edge أو Google Chrome لتصدير PDF.".to_string())?;
    let html_doc = build_report_html(status, telemetry, lan_enabled);

    let rand_id: u64 = OsRng.gen();
    let unique = format!("miqat_pdf_{}_{:016x}", std::process::id(), rand_id);
    let tmp_dir = std::env::temp_dir().join(unique);
    fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let html_file = tmp_dir.join("report.html");
    let pdf_file = tmp_dir.join("report.pdf");
    let profile_dir = tmp_dir.join("edge_profile");

    fs::write(&html_file, html_doc.as_bytes()).map_err(|e| e.to_string())?;

    let file_uri = format!(
        "file:///{}",
        html_file.to_string_lossy().replace('\\', "/")
    );
    let out = Command::new(browser)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            &format!("--user-data-dir={}", profile_dir.display()),
            "--virtual-time-budget=5000",
            "--print-to-pdf-no-header",
            &format!("--print-to-pdf={}", pdf_file.display()),
            &file_uri,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let result = match out {
        Ok(res) => {
            if pdf_file.is_file() {
                fs::read(&pdf_file).map_err(|e| e.to_string())
            } else {
                Err(String::from_utf8_lossy(&res.stderr).into_owned())
            }
        }
        Err(e) => Err(e.to_string()),
    };

    let _ = fs::remove_dir_all(&tmp_dir);
    result
}
