# دليل استخدام حزمة «جِسر» (Jisr) على Google Antigravity

الحزمة دي معمولة من الصفر وجاهزة للرفع أو فك الضغط مباشرة جوه مجلد مشروعك القديم قبل ما تشغل **Google Antigravity (Swarm Mode)**.

## محتويات ملف الـ ZIP
1. `START_HERE_PROMPT.md` — **البرومبت الرئيسي الشامل من الصفر** (يجمع معمارية Rust + توزيع Swarm والـ 8 مهارات + التحصين الأمني المتشدد + الهوية البصرية الكاملة + AudioRelay + سحب النت + نقل الملفات + AI Brain + MCP).
2. `docs/design-system.md` — مرجع الهوية البصرية الكامل (الدارك الافتراضي `#06090A` + الأصفر `#FFDA44` + Light Mode + Noto Sans Arabic + أيقونات Lucide بدون إيموجي).
3. `docs/security-spec.md` — المواصفة الأمنية الكاملة وقائمة اختبار الاختراق (Red-Team Checklist).
4. `docs/swarm-waves.md` — أوامر التشغيل مقسّمة لـ **Wave 0 / 1 / 2 / 3** عشان تنفذ بنظام وتحافظ على الكوتا بتاعتك.
5. `templates/security.toml.example` — ملف السياسات الأمنية الافتراضي (Least-Privilege).
6. `templates/env.example` — قالب متغيرات البيئة لـ Jisr ومفاتيح الـ AI (BYOK).
7. `templates/mcp_config.example.json` — قالب ربط «جِسر» بـ Antigravity أو Claude/Cursor كـ MCP Server.
8. `scripts/usb-zero-latency.ps1` — سكربت PowerShell جاهز لفتح نفق USB عبر `adb reverse` (صوت AudioRelay بتأخير 15-30ms وسحب نت بدون روت).

## خطوات التشغيل السريعة (في 3 دقايق)
1. **اعمل Git Commit** لشغلك الحالي الأول كنسخة احتياطية:
   ```powershell
   git add .
   git commit -m "backup before jisr"
   ```
2. **فك ملف الـ ZIP** ده جوه مجلد المشروع (أو ارفعه في Workspace بتاع Antigravity).
3. **فعّل الـ 8 مهارات بس** المذكورة في `docs/swarm-waves.md` وسيب باقي المهارات متأرشفة في `_skills_vault`.
4. **ابدأ بـ Wave 0:** انسخ محتوى `START_HERE_PROMPT.md` وحطه في Antigravity مع أمر **Wave 0** من ملف `docs/swarm-waves.md`، وبعد ما تراجع خطة الدمج وتوافق، شغّل Waves 1 و 2 و 3 بالترتيب.
