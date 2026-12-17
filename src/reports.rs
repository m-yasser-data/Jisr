//! Pure-Rust A4 PDF health report (`printpdf = "0.7"`) & Jisr Arabic RTL HTML A4 preview.

use crate::continuity::PowerStatus;
use crate::telemetry::TelemetrySnapshot;
use chrono::Local;
use printpdf::{BuiltinFont, Mm, PdfDocument};
use std::io::BufWriter;

fn ascii_safe(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_control() {
                c
            } else {
                ' '
            }
        })
        .collect();
    let collapsed: Vec<&str> = out.split_whitespace().collect();
    let joined = collapsed.join(" ");
    if joined.is_empty() {
        "-".to_string()
    } else {
        joined
    }
}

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

pub fn render_report_pdf(
    status: &PowerStatus,
    telemetry: &TelemetrySnapshot,
    lan_enabled: bool,
    ai_summary: Option<&str>,
) -> Result<Vec<u8>, String> {
    let (doc, page1, layer1) = PdfDocument::new("Jisr PC Health Report", Mm(210.0), Mm(297.0), "Report");
    let layer = doc.get_page(page1).get_layer(layer1);

    let font_bold = doc
        .add_builtin_font(BuiltinFont::HelveticaBold)
        .map_err(|e| format!("PDF bold font error: {e}"))?;
    let font_reg = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(|e| format!("PDF regular font error: {e}"))?;
    let font_mono = doc
        .add_builtin_font(BuiltinFont::Courier)
        .map_err(|e| format!("PDF mono font error: {e}"))?;

    let mut y = 282.0_f32;
    let x_left = 15.0_f32;

    layer.use_text(
        "JISR // PC COMMAND & CONTINUITY HUB",
        15.0,
        Mm(x_left),
        Mm(y),
        &font_bold,
    );
    y -= 6.5;
    layer.use_text(
        "A4 System Health, Power Scheduling & Telemetry Report (Pure-Rust PDF)",
        9.5,
        Mm(x_left),
        Mm(y),
        &font_reg,
    );
    y -= 7.0;

    let now_str = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mode_label = if lan_enabled {
        "LAN Active (RFC1918 + Zero-Trust Auth)"
    } else {
        "Loopback Only (127.0.0.1)"
    };

    layer.use_text(
        format!(
            "Host: {}   |   LAN IP: {}   |   Mode: {}",
            ascii_safe(&telemetry.hostname),
            ascii_safe(&telemetry.lan_ip),
            mode_label
        ),
        9.0,
        Mm(x_left),
        Mm(y),
        &font_mono,
    );
    y -= 5.0;
    layer.use_text(
        format!("Generated: {now_str}   |   Snapshot: {}", ascii_safe(&telemetry.now_iso)),
        8.5,
        Mm(x_left),
        Mm(y),
        &font_mono,
    );
    y -= 8.0;

    layer.use_text("1. LIVE TELEMETRY & SESSION STATS", 11.0, Mm(x_left), Mm(y), &font_bold);
    y -= 5.5;
    layer.use_text(
        format!(
            "CPU: {}% (Min {}% / Avg {}% / Peak {}% over {} samples)",
            telemetry.cpu_percent,
            telemetry.stats.cpu_min,
            telemetry.stats.cpu_avg,
            telemetry.stats.cpu_peak,
            telemetry.stats.samples
        ),
        9.0,
        Mm(x_left),
        Mm(y),
        &font_mono,
    );
    y -= 5.0;
    layer.use_text(
        format!(
            "RAM: {}% ({:.1} / {:.1} GB) | Min {}% / Avg {}% / Peak {}%",
            telemetry.ram_percent,
            telemetry.ram_used_gb,
            telemetry.ram_total_gb,
            telemetry.stats.ram_min,
            telemetry.stats.ram_avg,
            telemetry.stats.ram_peak
        ),
        9.0,
        Mm(x_left),
        Mm(y),
        &font_mono,
    );
    y -= 5.0;
    let batt = match (telemetry.battery_percent, telemetry.on_ac) {
        (Some(p), Some(ac)) => format!("{p}% ({})", if ac { "AC" } else { "Battery" }),
        (None, Some(ac)) => if ac { "Desktop / AC".to_string() } else { "Battery".to_string() },
        _ => "N/A".to_string(),
    };
    layer.use_text(
        format!(
            "Uptime: {} | Idle: {}s | Net RX/TX: {:.1} / {:.1} kbps | Power: {}",
            fmt_hms(telemetry.uptime_seconds),
            telemetry.idle_seconds,
            telemetry.net_rx_kbps,
            telemetry.net_tx_kbps,
            batt
        ),
        8.8,
        Mm(x_left),
        Mm(y),
        &font_mono,
    );
    y -= 8.0;

    layer.use_text("2. STORAGE VOLUMES", 11.0, Mm(x_left), Mm(y), &font_bold);
    y -= 5.5;
    if telemetry.disks.is_empty() {
        layer.use_text("No mounted disks detected.", 9.0, Mm(x_left), Mm(y), &font_reg);
        y -= 5.0;
    } else {
        for disk in telemetry.disks.iter().take(6) {
            layer.use_text(
                format!(
                    "Mount {:<8} | Free: {:>6.1} GB / Total: {:>6.1} GB ({}% used)",
                    ascii_safe(&disk.mount),
                    disk.free_gb,
                    disk.total_gb,
                    disk.used_percent
                ),
                8.8,
                Mm(x_left),
                Mm(y),
                &font_mono,
            );
            y -= 4.8;
        }
    }
    y -= 3.5;

    layer.use_text("3. POWER SCHEDULER & SMART GUARD", 11.0, Mm(x_left), Mm(y), &font_bold);
    y -= 5.5;
    let timer_line = if status.timer.base.active {
        format!(
            "Active Timer: {} | Remaining: {} | Target: {} | Cmd: {}",
            ascii_safe(&status.timer.base.action),
            fmt_hms(status.timer.remaining_seconds),
            ascii_safe(&status.timer.base.target_at),
            ascii_safe(&status.timer.base.command_preview)
        )
    } else {
        "Active Timer: NONE (Idle)".to_string()
    };
    layer.use_text(timer_line, 8.8, Mm(x_left), Mm(y), &font_mono);
    y -= 4.8;

    let guard_line = if status.smart_guard.active {
        format!(
            "Smart Guard: {} -> {} ({}/{}s, threshold {}%)",
            ascii_safe(&status.smart_guard.kind),
            ascii_safe(&status.smart_guard.action),
            status.smart_guard.accumulated_seconds,
            status.smart_guard.target_seconds,
            status.smart_guard.threshold_percent
        )
    } else {
        format!(
            "Smart Guard: Inactive | Awake Mode: {}",
            if status.awake_mode { "ON" } else { "OFF" }
        )
    };
    layer.use_text(guard_line, 8.8, Mm(x_left), Mm(y), &font_mono);
    y -= 8.0;

    layer.use_text("4. TOP PROCESSES SNAPSHOT", 11.0, Mm(x_left), Mm(y), &font_bold);
    y -= 5.5;
    for proc_info in telemetry.top_processes.iter().take(6) {
        let tag = if proc_info.critical { "[CRIT]" } else { "      " };
        layer.use_text(
            format!(
                "{tag} PID {:<7} {:<24} CPU {:>5.1}%   RAM {:>7.1} MB",
                proc_info.pid,
                ascii_safe(&proc_info.name).chars().take(24).collect::<String>(),
                proc_info.cpu_percent,
                proc_info.memory_mb
            ),
            8.5,
            Mm(x_left),
            Mm(y),
            &font_mono,
        );
        y -= 4.6;
    }
    y -= 3.5;

    layer.use_text("5. RECENT POWER & CONTINUITY HISTORY", 11.0, Mm(x_left), Mm(y), &font_bold);
    y -= 5.5;
    if status.history.is_empty() {
        layer.use_text("No recorded power events yet.", 9.0, Mm(x_left), Mm(y), &font_reg);
        y -= 5.0;
    } else {
        for item in status.history.iter().take(8) {
            if y < 25.0 {
                break;
            }
            let safe_note = ascii_safe(&item.note);
            let short_note: String = safe_note.chars().take(34).collect();
            layer.use_text(
                format!(
                    "{} | {:<11} | {:<10} | {} | {}",
                    ascii_safe(&item.timestamp),
                    ascii_safe(&item.event),
                    ascii_safe(&item.action),
                    fmt_hms(item.duration_seconds),
                    short_note
                ),
                8.2,
                Mm(x_left),
                Mm(y),
                &font_mono,
            );
            y -= 4.5;
        }
    }

    if let Some(summary) = ai_summary {
        let clean = ascii_safe(summary);
        if !clean.is_empty() && clean != "-" && y > 28.0 {
            y -= 3.0;
            layer.use_text("6. ANONYMIZED AI HEALTH SUMMARY", 11.0, Mm(x_left), Mm(y), &font_bold);
            y -= 5.0;
            for chunk in clean.as_bytes().chunks(85) {
                if y < 18.0 {
                    break;
                }
                let line = String::from_utf8_lossy(chunk);
                layer.use_text(line.as_ref(), 8.8, Mm(x_left), Mm(y), &font_reg);
                y -= 4.5;
            }
        }
    }

    layer.use_text(
        "Jisr (jisr.exe) // Pure-Rust Local Diagnostic Report // MIT License",
        8.0,
        Mm(x_left),
        Mm(12.0),
        &font_reg,
    );

    let mut buf = Vec::new();
    {
        let mut writer = BufWriter::new(&mut buf);
        doc.save(&mut writer)
            .map_err(|e| format!("Failed to serialize PDF: {e}"))?;
    }
    Ok(buf)
}

const JISR_REPORT_CSS: &str = r#"
@page { size: A4 portrait; margin: 0; }
:root {
  --bg: #06090A; --surface: #0C191E; --surface-alt: #132D36; --border: #27404A;
  --accent: #FFDA44; --on-accent: #071216; --paper: #F4F8F9; --white: #FFFFFF;
  --ink: #071216; --ink-body: #233B42; --ink-muted: #4D6A73; --border-light: #C5DAE0;
  --tint-yellow: #FFF3C4; --tint-blue: #E1F2F7; --tint-teal: #E0F4F1;
}
*, *::before, *::after { box-sizing: border-box; }
html, body {
  margin: 0; padding: 0; width: 210mm; background: var(--paper); color: var(--ink);
  font-family: 'Noto Sans Arabic', 'Segoe UI', 'Tahoma', system-ui, sans-serif;
  font-size: 10pt; line-height: 1.7; direction: rtl;
  -webkit-print-color-adjust: exact; print-color-adjust: exact;
}
.mono { direction: ltr; unicode-bidi: embed; font-family: 'JetBrains Mono', 'Cascadia Mono', 'Consolas', monospace; font-variant-numeric: tabular-nums; }
.sheet {
  width: 210mm; min-height: 297mm; padding: 13mm 14mm;
  display: flex; flex-direction: column; justify-content: space-between; gap: 10px;
  page-break-after: always; break-after: page; background: var(--paper);
}
.sheet:last-child { page-break-after: auto; break-after: auto; }
.sheet.cover { background: var(--bg); color: #F7FAF9; }
.top-bar { display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid var(--border); padding-bottom: 10px; }
.brand-badge { background: var(--accent); color: var(--on-accent); padding: 4px 12px; border-radius: 10px; font-weight: 700; font-size: 9pt; }
.ver-badge { background: var(--surface); color: var(--accent); border: 1px solid var(--border); padding: 4px 10px; border-radius: 10px; font-size: 8.5pt; }
.hero { background: var(--surface); border: 1px solid var(--border); border-inline-start: 5px solid var(--accent); border-radius: 16px; padding: 20px; }
.hero h1 { margin: 6px 0 10px 0; font-size: 22pt; color: #F7FAF9; line-height: 1.35; }
.hero p { margin: 0 0 14px 0; color: #E0EBEE; font-size: 10pt; }
.chips { display: flex; flex-wrap: wrap; gap: 8px; }
.chip { background: var(--bg); border: 1px solid var(--border); border-radius: 10px; padding: 4px 10px; font-size: 8.5pt; color: #ADC4CB; }
.chip strong { color: var(--accent); }
.grid-3 { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }
.dark-card { background: var(--surface); border: 1px solid var(--border); border-radius: 14px; padding: 12px; }
.dark-card h3 { margin: 0 0 4px 0; color: var(--accent); font-size: 10pt; }
.dark-card p { margin: 0; color: #E0EBEE; font-size: 8.8pt; }
.light-card { background: var(--white); border: 1px solid var(--border-light); border-radius: 14px; padding: 12px; }
.light-card.accent { border-inline-start: 4px solid var(--accent); background: var(--tint-yellow); }
.light-card.info { border-inline-start: 4px solid #25869B; background: var(--tint-blue); }
.kpi-strip { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; }
.kpi { background: var(--surface); color: #F7FAF9; border: 1px solid var(--border); border-radius: 12px; padding: 9px 11px; }
.kpi .lbl { font-size: 8pt; color: #ADC4CB; }
.kpi .val { font-size: 13pt; font-weight: 700; color: var(--accent); }
.kpi .sub { font-size: 7.8pt; color: #E0EBEE; }
table.report-table { width: 100%; border-collapse: collapse; font-size: 8.6pt; background: var(--white); border: 1px solid var(--border-light); border-radius: 12px; overflow: hidden; }
table.report-table th { background: var(--surface); color: #F7FAF9; text-align: right; padding: 7px 9px; font-weight: 700; }
table.report-table td { padding: 6px 9px; border-bottom: 1px solid var(--border-light); color: var(--ink-body); }
table.report-table tr:last-child td { border-bottom: none; }
.footer { display: flex; justify-content: space-between; align-items: center; font-size: 8.2pt; color: #ADC4CB; border-top: 1px solid var(--border); padding-top: 8px; }
.sheet:not(.cover) .footer { color: var(--ink-muted); border-top-color: var(--border-light); }
"#;

pub fn build_report_html(
    status: &PowerStatus,
    telemetry: &TelemetrySnapshot,
    lan_enabled: bool,
) -> String {
    let hostname = escape_html(&telemetry.hostname);
    let lan_ip = escape_html(&telemetry.lan_ip);
    let uptime = fmt_hms(telemetry.uptime_seconds);
    let now_str = Local::now().format("%Y-%m-%d %H:%M").to_string();
    let lan_label = if lan_enabled {
        "شبكة محلية نشطة (Zero-Trust LAN)"
    } else {
        "محلي فقط (127.0.0.1)"
    };

    let status_banner = if status.timer.base.active {
        let rem = fmt_hms(status.timer.remaining_seconds);
        let act = escape_html(&status.timer.action_ar);
        let tgt = escape_html(&status.timer.base.target_at);
        let cmd = escape_html(&status.timer.base.command_preview);
        format!(
            r#"<div class="light-card accent">
              <strong>مؤقت نشط حاليًا // {act}</strong>
              <div>المتبقي: <span class="mono">{rem}</span> (الموعد: <span class="mono">{tgt}</span>) — الأمر: <span class="mono">{cmd}</span></div>
            </div>"#
        )
    } else if let Some(ext) = &status.external_shutdown {
        let et = escape_html(&ext.event_time);
        let st = escape_html(&ext.shutdown_type);
        format!(
            r#"<div class="light-card accent">
              <strong>رصد إيقاف تشغيل خارجي (Event 1074)</strong>
              <div>أمر <span class="mono">{st}</span> عند <span class="mono">{et}</span> — يمكنك الإلغاء فورًا بـ <span class="mono">shutdown /a</span>.</div>
            </div>"#
        )
    } else {
        r#"<div class="light-card info">
          <strong>الحالة التشغيلية للنظام: مستقر</strong>
          <div>لا يوجد مؤقت إيقاف نشط الآن. نواة جِسر جاهزة للتنفيذ الفوري عبر الاتصال المحلي أو الشبكي الموثوق.</div>
        </div>"#.to_string()
    };

    let mut disk_rows = String::new();
    for d in telemetry.disks.iter().take(5) {
        disk_rows.push_str(&format!(
            "<tr><td class='mono'>{}</td><td>{}</td><td class='mono'>{:.1} GB</td><td class='mono'>{:.1} GB</td><td class='mono'>{}%</td></tr>",
            escape_html(&d.mount),
            escape_html(&d.name),
            d.free_gb,
            d.total_gb,
            d.used_percent
        ));
    }
    if disk_rows.is_empty() {
        disk_rows.push_str("<tr><td colspan='5'>لا توجد وحدات تخزين متاحة.</td></tr>");
    }

    let mut history_rows = String::new();
    if status.history.is_empty() {
        history_rows.push_str("<tr><td colspan='5'>مفيش أحداث طاقة مسجلة لحد دلوقتي.</td></tr>");
    } else {
        for item in status.history.iter().take(8) {
            history_rows.push_str(&format!(
                "<tr><td class='mono'>{}</td><td><strong>{}</strong></td><td class='mono'>{}</td><td class='mono'>{}</td><td>{}</td></tr>",
                escape_html(&item.timestamp),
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
  <title>جِسر // Jisr — تقرير صحة الجهاز</title>
  <style>{JISR_REPORT_CSS}</style>
</head>
<body>
  <section class="sheet cover">
    <div class="top-bar">
      <span class="brand-badge">جِسر // JISR</span>
      <span class="ver-badge mono">v1.0.0 // ZERO-TRUST RUST</span>
    </div>

    <div class="hero">
      <div class="mono" style="color:var(--accent);font-size:8.5pt;font-weight:700;">PC COMMAND &amp; CONTINUITY REPORT</div>
      <h1>التقرير التشخيصي لحالة الجهاز والطاقة</h1>
      <p>توثيق محلي كامل لأداء المعالج والذاكرة والأقراص وسجل أوامر الطاقة الصادر عن نواة جِسر الأصلية بلغة Rust.</p>
      <div class="chips">
        <span class="chip">الجهاز: <strong class="mono">{hostname}</strong></span>
        <span class="chip">الشبكة: <strong class="mono">{lan_ip}</strong></span>
        <span class="chip">التاريخ: <strong class="mono">{now_str}</strong></span>
        <span class="chip">وضع الاتصال: <strong>{lan_label}</strong></span>
      </div>
    </div>

    <div class="grid-3">
      <div class="dark-card">
        <h3>مؤشرات الأداء الحية</h3>
        <p>المعالج <span class="mono">{}%</span> والذاكرة <span class="mono">{}%</span> مع تتبع مستمر لأدنى وأعلى قيمة خلال الجلسة.</p>
      </div>
      <div class="dark-card">
        <h3>حماية صفرية الثقة</h3>
        <p>اتصال محلي أولاً مع إقران لمرة واحدة بتشفير SHA-256 مملّح وتذاكر WebSocket أحادية الاستخدام.</p>
      </div>
      <div class="dark-card">
        <h3>استمرارية العمل</h3>
        <p>رصد أحداث النظام <span class="mono">1074 / 1075</span> مع الحارس الذكي ووضع اليقظة وتصدير PDF محلي.</p>
      </div>
    </div>

    <div class="footer">
      <span>جِسر (Jisr) // أداة مفتوحة المصدر بلغة Rust برخصة MIT</span>
      <span class="mono">01 / 02</span>
    </div>
  </section>

  <section class="sheet">
    <div class="top-bar" style="border-bottom-color:var(--border-light);">
      <span class="brand-badge">JISR TELEMETRY</span>
      <span class="mono" style="font-size:8.5pt;color:var(--ink-muted);">{hostname} // {now_str}</span>
    </div>

    {status_banner}

    <div class="kpi-strip">
      <div class="kpi">
        <div class="lbl">المعالج (CPU)</div>
        <div class="val mono">{}%</div>
        <div class="sub mono">Min {} / Avg {} / Peak {}</div>
      </div>
      <div class="kpi">
        <div class="lbl">الذاكرة (RAM)</div>
        <div class="val mono">{}%</div>
        <div class="sub mono">{:.1}/{:.1} GB (Peak {}%)</div>
      </div>
      <div class="kpi">
        <div class="lbl">زمن التشغيل</div>
        <div class="val mono">{uptime}</div>
        <div class="sub mono">Idle: {}s</div>
      </div>
      <div class="kpi">
        <div class="lbl">حركة الشبكة</div>
        <div class="val mono">{:.1}</div>
        <div class="sub mono">RX {:.1} / TX {:.1} kbps</div>
      </div>
    </div>

    <div>
      <strong style="display:block;margin-bottom:5px;">مساحات التخزين (Disks)</strong>
      <table class="report-table">
        <thead>
          <tr><th>المسار</th><th>الاسم</th><th>المتاح</th><th>الإجمالي</th><th>الاستخدام</th></tr>
        </thead>
        <tbody>{disk_rows}</tbody>
      </table>
    </div>

    <div>
      <strong style="display:block;margin-bottom:5px;">سجل عمليات الطاقة والاستمرارية</strong>
      <table class="report-table">
        <thead>
          <tr><th>الوقت</th><th>الإجراء</th><th>الحدث</th><th>المدة</th><th>الملاحظات</th></tr>
        </thead>
        <tbody>{history_rows}</tbody>
      </table>
    </div>

    <div class="footer">
      <span>جِسر (Jisr) // تقرير تشخيصي دون أي اتصالات خارجية</span>
      <span class="mono">02 / 02</span>
    </div>
  </section>
</body>
</html>"##,
        telemetry.cpu_percent,
        telemetry.ram_percent,
        telemetry.cpu_percent,
        telemetry.stats.cpu_min,
        telemetry.stats.cpu_avg,
        telemetry.stats.cpu_peak,
        telemetry.ram_percent,
        telemetry.ram_used_gb,
        telemetry.ram_total_gb,
        telemetry.stats.ram_peak,
        telemetry.idle_seconds,
        telemetry.net_rx_kbps,
        telemetry.net_rx_kbps,
        telemetry.net_tx_kbps,
    )
}
