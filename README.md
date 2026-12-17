# Jisr (جِسر) — Zero-Trust Windows PC Command, AudioRelay & Continuity Hub

**جِسر (Jisr)** هو مركز تحكم محلي مكتوب بالكامل بلغة **Rust** لنظام **Windows**، يربط الحاسوب بالتابلت أو الهاتف عبر متصفح PWA بسرعة عالية ومن دون خدمات سحابية أو اعتماديات C/C++. يجمع جِسر بين بث صوت النظام لحظياً (`AudioRelay`)، وجسر الإنترنت العكسي (`Net-Bridge`)، ونقل الملفات المعزول (`File Cage`)، ولوحة اللمس والاختصارات (`Continuity & Deck`)، ومنسق الذكاء الاصطناعي (`AI Brain`)، وخادم بروتوكول السياق (`MCP`) وفق نموذج أمان صفري الثقة (**Zero-Trust**).

---

## Quick Start (USB `adb reverse`)

الوضع الافتراضي والأكثر أماناً يربط الخادم بالمنفذ المحلي `127.0.0.1` فقط، ويمرر الاتصال إلى التابلت (مثل أجهزة Infinix أو أي جهاز Android) عبر كابل USB من دون كشف الخدمة على شبكة Wi-Fi.

### 1. تشغيل الخادم على الحاسوب (Windows PC)

```powershell
# التشغيل التفاعلي مع فتح نافذة التطبيق المحلية وأيقونة شريط المهام
.\target\release\jisr.exe

# أو التشغيل كخدمة خلفية مع أيقونة شريط المهام (System Tray)
.\target\release\jisr.exe --daemon

# خيارات إضافية متاحة:
# --headless / --no-tray : تشغيل بدون واجهة أو بدون أيقونة شريط المهام
# --pair                 : فتح عرض الإقران مباشرة
# --enable-autostart     : تفعيل بدء التشغيل التلقائي مع Windows
# --port <PORT>          : تحديد منفذ HTTP/WS المحلي (الافتراضي: 8765)
# --lan-port <PORT>      : تجاوز المنفذ المستخدم عند التفعيل الشبكي
```

### 2. تفعيل نفق USB على التابلت (Infinix / Android Tablet)

تأكد من تفعيل **USB Debugging** على التابلت وتوفر أداة `adb` في مسار Windows `PATH`، ثم شغّل السكربت الجاهز:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\usb-zero-latency.ps1
```

أو نفّذ أوامر `adb` يدوياً:

```powershell
adb reverse tcp:8765 tcp:8765
adb reverse tcp:8766 tcp:8766
```

بعد ذلك افتح المتصفح على التابلت وانتقل إلى العنوان:

```text
http://127.0.0.1:8765
```

يمكنك تثبيت الواجهة كتطبيق عبر خيار **Add to Home Screen** في متصفح Chrome على التابلت. كما يعمل نفق `127.0.0.1:8766` كعنوان بروكسي في إعدادات Wi-Fi أو USB عند تفعيل `Net-Bridge`.

---

## Optional LAN & Pure-Rust TLS

عند الحاجة إلى الاتصال اللاسلكي بدلاً من USB، يمكن تفعيل وضع الشبكة المحلية من إعدادات الخادم أو عبر ملف `config/security.toml`:

```toml
[network]
bind_mode = "lan"
http_port = 8765
enforce_rfc1918_only = true
tls_enabled = true
```

- **حماية الشبكة الفرعية (`RFC1918`):** يرفض جِسر الربط على الواجهات العامة ويحصر الاستماع ضمن الشبكات الخاصة (`10.0.0.0/8`، `172.16.0.0/12`، `192.168.0.0/16`) عند تفعيل `enforce_rfc1918_only`.
- **تشفير Pure-Rust TLS:** عند تفعيل `tls_enabled = true`، يولّد جِسر شهادة TLS ذاتية التوقيع تلقائياً باستخدام `rcgen` ويخدم الاتصالات عبر `tokio-rustls` و`ring` مع بصمة SHA-256 للتحقق، من دون أي اعتماد على `openssl-sys` أو `native-tls` أو `aws-lc-rs`.

---

## Core Subsystems

### `AudioRelay` (WASAPI Loopback + `AudioWorklet` + `1% Auto-Dim`)
- يلتقط صوت نظام Windows مباشرة عبر WASAPI Loopback ضمن خيط مخصص مستقل (`jisr-audio-relay`) من دون إشغال خيوط Tokio، ويتوقف صفرياً (`Condvar`) عند غياب المستمعين.
- يبث الصوت بصيغة `pcm_s16le` بحزم تقارب `20 ms` عبر WebSocket (`/ws/audio`) إلى معالج المتصفح `web/audio-worklet.js` بزمن استجابة منخفض جداً عبر USB.
- يدعم ميزة **1% Auto-Dim** التي تخفض صوت سماعة الحاسوب إلى 1% أثناء البث عبر واجهة Win32 COM (`IAudioEndpointVolume`) وتعيد مستوى الصوت وحالة الكتم الأصلية تلقائياً عند التوقف أو فصل الاتصال أو تفعيل قفل الطوارئ.

### `Net-Bridge` (HTTP CONNECT / SOCKS5 + Anti-SSRF + LAN Auth)
- بروكسي عكسي مكتوب بالكامل بلغة Rust يعمل على المنفذ الافتراضي `127.0.0.1:8766` ويكون معطلاً عند الإقلاع افتراضياً (`enabled_on_startup = false`).
- يدعم بروتوكولات `HTTP CONNECT` و`HTTP Forward Proxy` و`SOCKS5` مع سقف أقصى يبلغ `64` نفقاً متزامناً ومهلة خمول `60s`.
- يطبق فلتر **Anti-SSRF** صارماً على كل العناوين المحلولة عبر DNS لمنع الوصول إلى `127.0.0.0/8`، و`::1`، ونطاقات Link-Local مثل `169.254.0.0/16` و`fe80::/10`، وعناوين الشبكة الداخلية (`10.x`، `172.16.x`، `192.168.x`) عند تفعيل `block_private_lan_targets = true`.
- يفرض مصادقة إلزامية (`HTTP 407` أو `SOCKS5 Username/Password`) عند الاتصال من خارج `loopback` باستخدام بيانات اعتماد مؤقتة تُدار في الذاكرة فقط وتُمحى فوراً عند الإيقاف أو قفل الطوارئ.

### `AI Brain (BYOK)`
- يدعم الربط الاختياري مع أي مزود متوافق مع OpenAI API (مثل OpenRouter أو Cerebras أو Mistral) عبر متغيرات البيئة في `.env`:
  - `JISR_AI_API_KEY`
  - `JISR_AI_ENDPOINT`
  - `JISR_AI_MODEL`
- **تنقية الخصوصية قبل الإرسال (`PII/Secret Redaction`):** يزيل منقي التعبيرات النمطية المجمع مسبقاً مسارات Windows/Unix/UNC، وعناوين البريد الإلكتروني، ورموز `JWT`، وترويسات `Bearer`، ومفاتيح API (`sk-`، `gsk_`، `or-`، `ghp_`، `AIza`، `xoxb-`) والأرقام الطويلة قبل خروج أي نص.
- **ترميز العمليات (`proc_N` Aliasing):** يستبدل معرفات PID وأسماء العمليات الحقيقية بأسماء مستعارة مؤقتة في الذاكرة (`proc_1`، `proc_2`، ...) مع نسب المعالج والذاكرة فقط.
- **تأكيد غير قابل لإعادة الاستخدام (`confirm_nonce`):** تنحصر الأوامر داخل قائمة `SafeCommand` مغلقة من دون أي تنفيذ Shell خام، وتتطلب الإجراءات الحساسة (مثل جدولة إطفاء الجهاز أو إنهاء عملية مستعارة أو تشغيل Macro) رمز تأكيد `confirm_nonce` صالحاً لمرة واحدة ولمدة `30s` فقط.
- **العمل دون إنترنت (`Arabic Offline Fallback`):** عند غياب `JISR_AI_API_KEY` أو تعذر الاتصال، يعمل جِسر محلياً بالكامل بردود عربية حتمية من دون إرسال أي طلبات خارجية.

### `MCP (--mcp-stdio` & `POST /mcp`)
- يوفر جِسر خادم **Model Context Protocol (MCP)** متوافقاً مع `JSON-RPC 2.0` (`protocolVersion: "2024-11-05"`) عبر وضعين:
  1. وضع الطرفية القياسي `--mcp-stdio` (مخرج `stdout` مخصص حصراً لرسائل JSON-RPC 2.0 النظيفة من دون أي سجلات مختلطة).
  2. نقطة الشبكة `POST /mcp` التي تفرض مصادقة `Authorization: Bearer <device_token>` وترفض مصادقة ملفات تعريف الارتباط (`Cookie`) لمنع هجمات المتصفح.
- قالب الإعداد الجاهز لعملاء MCP متوفر في `templates/mcp_config.example.json`:

```json
{
  "mcpServers": {
    "jisr": {
      "command": "C:\\path\\to\\jisr.exe",
      "args": ["--mcp-stdio"],
      "env": {
        "JISR_CONFIG_DIR": "C:\\path\\to\\config"
      }
    }
  }
}
```

- يلتزم الخادم بسياسة أقل الامتيازات في `config/security.toml`:
  - الأدوات الآمنة المفعلة افتراضياً: `jisr_get_telemetry`، `jisr_set_volume`، `jisr_toggle_night_mode`، `jisr_start_pomodoro`، `jisr_generate_pdf_report`، `jisr_list_shared_files`.
  - الأدوات عالية المخاطر المعطلة افتراضياً (`-32003 permission-denied`): `jisr_clipboard_read`، `jisr_clipboard_write`، `jisr_run_deck_macro`.
  - الأدوات التدميرية (مثل `shutdown`، `kill_process`، `panic_lock`، `file_delete`، وتنفيذ الأوامر النصية) مستبعدة نهائياً من MCP.

---

## Security Model

يعتمد جِسر على 10 ركائز دفاع متعمق موثقة في `docs/security-spec.md`:

1. **المصادقة والإقران:** رمز إقران أحادي الاستخدام بمهلة `60s`، وتخزين رموز الأجهزة كملخصات SHA-256 مملحة (`salt_hex` + `token_hash_hex`) في `devices.json`، وجلسات متصفح بخصائص `HttpOnly; SameSite=Strict; Path=/`، وفصل صلاحيات `local_console_token` عن الأجهزة المقترنة.
2. **تحديد المعدل والمقارنة الزمنية الثابتة:** حظر IP لمدة `15` دقيقة (`429 Too Many Requests`) بعد `5` محاولات فاشلة، واستخدام `subtle::ConstantTimeEq` لجميع مقارنات الرموز والملخصات.
3. **دروع المحيط (Perimeter Shields):** التحقق الصارم من ترويسة `Host` (منع DNS Rebinding)، والتحقق من `Origin`، وفرض ترويسة `X-Jisr-Client: 1` على الطلبات المغيرة للحالة، وتطبيق ترويسات `CSP` و`X-Frame-Options: DENY` و`X-Content-Type-Options: nosniff` و`Referrer-Policy: no-referrer`.
4. **تذاكر WebSocket:** تذاكر أحادية الاستخدام بمهلة `15s` مقيدة بعنوان IP ومعرف الجهاز عبر `POST /api/v1/auth/ws-ticket` مع رفض تسريب الرموز في URL (`?token=`).
5. **أمان العمليات (Process Safety):** حظر صارم لإنهاء عمليات Windows الحرجة (`system`، `smss.exe`، `csrss.exe`، `wininit.exe`، `services.exe`، `lsass.exe`، `svchost.exe`، `dwm.exe`، `explorer.exe`) والعملية الحالية.
6. **قفص الملفات (`File Cage`):** قصر القراءة والكتابة على `Jisr_Drops` و`Jisr_Send` مع رفض `..` والفواصل والمسارات البديلة `NTFS ADS (:)` والأحرف الصفرية والملفات المخفية والنظامية وروابط `symlinks`/`junctions` وأسماء أجهزة Windows المحجوزة (`CON`، `PRN`، `AUX`، `NUL`، `COM1`-`COM9`، `LPT1`-`LPT9`)، وحماية القرص بحد أدنى `5 GB` مساحة حرة وسقف رفع `2 GB`.
7. **حماية البروكسي ومكافحة SSRF:** حجب الأهداف الداخلية وعناوين Link-Local وتنظيف ترويسات HTTP من حقن `CR/LF/NUL` وفرض المصادقة خارج `loopback`.
8. **خصوصية AI Brain:** تنقية البيانات الحساسة، وترميز العمليات `proc_N`، وإلزام `confirm_nonce` بمهلة `30s`، وقائمة أوامر `SafeCommand` مغلقة.
9. **حصر صلاحيات MCP:** تعطيل أدوات الحافظة والماكرو افتراضياً واستبعاد الأوامر التدميرية مع تدقيق جميع الاستدعاءات في `security_audit.jsonl`.
10. **قفل الطوارئ الفوري (1-Click Tray Panic Lock):** زر فوري في أيقونة شريط المهام يقطع جميع جلسات WebSocket وأنفاق `Net-Bridge` وبث `AudioRelay` في الحال، ويمسح رموز الإقران وتذاكر WS ورموز `confirm_nonce` المعلقة، ويرد على المسارات المحمية برمز `503 PANIC_LOCKED`.

---

## Build, Test & Verification

```powershell
# 1. فحص اعتماديات Pure-Rust والتأكد من خلو Cargo.toml و Cargo.lock من الحزم المحظورة
Select-String -Path Cargo.toml,Cargo.lock -Pattern "aws-lc-rs|native-tls|openssl-sys|libopus"

# 2. التحقق النحوي لملفات الواجهة الأمامية JavaScript
node --check web/app.js web/audio-worklet.js

# 3. تشغيل حزمة الاختبارات الكاملة (بما فيها اختبارات Red-Team للركائز العشر)
cargo test --target x86_64-pc-windows-msvc

# 4. بناء النسخة الإنتاجية المستقلة
cargo build --release --target x86_64-pc-windows-msvc
```

---

## License

هذا المشروع مرخص بموجب رخصة [MIT](LICENSE).
