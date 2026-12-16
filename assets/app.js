(() => {
  const RING_CIRCUMFERENCE = 2 * Math.PI * 92; // 578.05
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  const state = {
    tab: "power",
    action: "shutdown",
    mode: "duration", // "duration" | "clock" | "idle" | "cpu_quiet"
    activeTimer: null,
    smartGuard: null,
    awakeMode: false,
    localRemaining: 0,
    totalDuration: 0,
    isLocal: true,
    lanEnabled: true,
    lastQrSignature: "",
    cpuSeries: [],
    ramSeries: [],
  };

  const $ = (id) => document.getElementById(id);

  const els = {
    eyeOverlay: $("eyeOverlay"),
    eyeActionLabel: $("eyeActionLabel"),
    eyeClock: $("eyeClock"),
    eyeTarget: $("eyeTarget"),
    eyeScreenOffBtn: $("eyeScreenOffBtn"),
    eyeAbortBtn: $("eyeAbortBtn"),
    eyeCloseBtn: $("eyeCloseBtn"),
    eyeModeBtn: $("eyeModeBtn"),
    cmdPaletteOverlay: $("cmdPaletteOverlay"),
    cmdSearchInput: $("cmdSearchInput"),
    cmdList: $("cmdList"),
    openCmdBtn: $("openCmdBtn"),
    pinOverlay: $("pinOverlay"),
    pinForm: $("pinForm"),
    pinInput: $("pinInput"),
    pinRemember: $("pinRemember"),
    pinError: $("pinError"),
    pinHost: $("pinHost"),
    tabletModeBadge: $("tabletModeBadge"),
    awakeQuickBtn: $("awakeQuickBtn"),
    awakeQuickText: $("awakeQuickText"),
    chipHost: $("chipHost"),
    chipCpu: $("chipCpu"),
    chipRam: $("chipRam"),
    chipBattery: $("chipBattery"),
    themeToggle: $("themeToggle"),
    themeLabel: $("themeLabel"),
    exportPdfBtn: $("exportPdfBtn"),
    navTabs: document.querySelectorAll(".nav-tab"),
    externalBanner: $("externalBanner"),
    externalDesc: $("externalDesc"),
    abortExternalBtn: $("abortExternalBtn"),
    smartGuardBanner: $("smartGuardBanner"),
    smartGuardHeading: $("smartGuardHeading"),
    smartGuardDesc: $("smartGuardDesc"),
    cancelGuardBtn: $("cancelGuardBtn"),
    actionTiles: document.querySelectorAll(".action-tile"),
    modeBtns: document.querySelectorAll(".mode-btn"),
    durationPane: $("durationPane"),
    clockPane: $("clockPane"),
    idlePane: $("idlePane"),
    cpuQuietPane: $("cpuQuietPane"),
    presetChips: document.querySelectorAll("#durationPane .preset-chip"),
    hoursInput: $("hoursInput"),
    minutesInput: $("minutesInput"),
    secondsInput: $("secondsInput"),
    clockInput: $("clockInput"),
    idleMinutesInput: $("idleMinutesInput"),
    cpuThresholdInput: $("cpuThresholdInput"),
    cpuHoldMinutesInput: $("cpuHoldMinutesInput"),
    forceWrap: $("forceWrap"),
    forceToggle: $("forceToggle"),
    commentInput: $("commentInput"),
    termPreviewBar: $("termPreviewBar"),
    cmdPreview: $("cmdPreview"),
    copyCmdBtn: $("copyCmdBtn"),
    scheduleBtn: $("scheduleBtn"),
    scheduleBtnText: $("scheduleBtnText"),
    abortBtn: $("abortBtn"),
    timerBadge: $("timerBadge"),
    timerHeading: $("timerHeading"),
    targetTimeText: $("targetTimeText"),
    ringProgress: $("ringProgress"),
    countdownDisplay: $("countdownDisplay"),
    countdownSub: $("countdownSub"),
    quickExtendBar: $("quickExtendBar"),
    idleReadout: $("idleReadout"),
    sparkCpuVal: $("sparkCpuVal"),
    sparkRamVal: $("sparkRamVal"),
    sparkUptimeVal: $("sparkUptimeVal"),
    cpuLinePath: $("cpuLinePath"),
    cpuAreaPath: $("cpuAreaPath"),
    ramLinePath: $("ramLinePath"),
    ramAreaPath: $("ramAreaPath"),
    trackpadArea: $("trackpadArea"),
    trackpadDot: $("trackpadDot"),
    trackpadSens: $("trackpadSens"),
    scrollStrip: $("scrollStrip"),
    remoteTypeForm: $("remoteTypeForm"),
    remoteTypeInput: $("remoteTypeInput"),
    openUrlForm: $("openUrlForm"),
    openUrlInput: $("openUrlInput"),
    clipboardText: $("clipboardText"),
    pullClipboardBtn: $("pullClipboardBtn"),
    pushClipboardBtn: $("pushClipboardBtn"),
    lanPanel: $("lanPanel"),
    tabletInfoCard: $("tabletInfoCard"),
    lanToggle: $("lanToggle"),
    lanStateText: $("lanStateText"),
    autostartToggle: $("autostartToggle"),
    lanDetails: $("lanDetails"),
    qrImage: $("qrImage"),
    lanUrl: $("lanUrl"),
    lanMdnsUrl: $("lanMdnsUrl"),
    lanPin: $("lanPin"),
    copyLanBtn: $("copyLanBtn"),
    rotatePinBtn: $("rotatePinBtn"),
    trustedCount: $("trustedCount"),
    revokeDevicesBtn: $("revokeDevicesBtn"),
    devicesListWrap: $("devicesListWrap"),
    historyBody: $("historyBody"),
    toast: $("toast"),
  };

  let toastTimer = null;
  function showToast(msg) {
    els.toast.textContent = msg;
    els.toast.classList.remove("hidden");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => els.toast.classList.add("hidden"), 3000);
  }

  function fmtHMS(totalSec) {
    const s = Math.max(0, Math.floor(totalSec));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const rem = s % 60;
    return [h, m, rem].map((n) => String(n).padStart(2, "0")).join(":");
  }

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  // Tactile Ripple Micro-Interaction
  if (!reducedMotion) {
    document.addEventListener("pointerdown", (e) => {
      const target = e.target.closest(".ripple-el");
      if (!target || target.disabled) return;
      const rect = target.getBoundingClientRect();
      const size = Math.max(rect.width, rect.height);
      const wave = document.createElement("span");
      wave.className = "ripple-wave";
      wave.style.width = wave.style.height = `${size}px`;
      wave.style.left = `${e.clientX - rect.left - size / 2}px`;
      wave.style.top = `${e.clientY - rect.top - size / 2}px`;
      target.appendChild(wave);
      setTimeout(() => wave.remove(), 540);
    });
  }

  // Liquid Glass specular cursor refraction
  document.querySelectorAll(".glass-card").forEach((card) => {
    card.addEventListener("pointermove", (e) => {
      const rect = card.getBoundingClientRect();
      card.style.setProperty("--mx", `${e.clientX - rect.left}px`);
      card.style.setProperty("--my", `${e.clientY - rect.top}px`);
    });
  });

  // Theme initialization
  function applyTheme(theme) {
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("miqat_theme", theme);
    els.themeLabel.textContent = theme === "obsidian" ? "الورق الدافئ" : "الزجاج الفحمي";
  }
  applyTheme(localStorage.getItem("miqat_theme") || "obsidian");
  els.themeToggle.addEventListener("click", () => {
    const curr = document.documentElement.getAttribute("data-theme");
    applyTheme(curr === "obsidian" ? "paper" : "obsidian");
  });

  // Tab Navigation
  function switchTab(tabId) {
    state.tab = tabId;
    els.navTabs.forEach((btn) => {
      const active = btn.dataset.tab === tabId;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", active ? "true" : "false");
    });
    ["power", "remote", "scenes", "system"].forEach((id) => {
      const pane = $(`tab-${id}`);
      if (!pane) return;
      if (id === tabId) {
        pane.classList.remove("hidden");
        pane.classList.remove("tab-enter");
        void pane.offsetWidth;
        pane.classList.add("tab-enter");
      } else {
        pane.classList.add("hidden");
      }
    });
  }

  els.navTabs.forEach((btn) => {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab));
  });

  // Hardened API helper (includes X-Miqat-Request CSRF header)
  async function api(path, options = {}) {
    const method = (options.method || "GET").toUpperCase();
    const headers = {
      "Content-Type": "application/json",
      ...(method === "POST" ? { "X-Miqat-Request": "1" } : {}),
      ...(options.headers || {}),
    };
    const res = await fetch(path, { ...options, headers });
    if (res.status === 401) {
      els.pinOverlay.classList.remove("hidden");
      throw new Error("AUTH_REQUIRED");
    }
    const data = await res.json().catch(() => ({}));
    if (!res.ok) {
      throw new Error(data.error || `HTTP ${res.status}`);
    }
    return data;
  }

  function getDurationSeconds() {
    const h = Math.max(0, parseInt(els.hoursInput.value || "0", 10));
    const m = Math.max(0, parseInt(els.minutesInput.value || "0", 10));
    const s = Math.max(0, parseInt(els.secondsInput.value || "0", 10));
    return h * 3600 + m * 60 + s;
  }

  function setDurationInputs(totalSeconds) {
    const h = Math.floor(totalSeconds / 3600);
    const m = Math.floor((totalSeconds % 3600) / 60);
    const s = totalSeconds % 60;
    els.hoursInput.value = h;
    els.minutesInput.value = m;
    els.secondsInput.value = s;
  }

  async function refreshPreview() {
    const isShutdownLike = state.action === "shutdown" || state.action === "restart";
    const isSmartGuard = state.mode === "idle" || state.mode === "cpu_quiet";
    els.forceWrap.classList.toggle("hidden", !isShutdownLike);
    els.commentInput.classList.toggle("hidden", !isShutdownLike || isSmartGuard);
    els.termPreviewBar.classList.toggle("hidden", isSmartGuard);
    els.scheduleBtnText.textContent = isSmartGuard ? "تفعيل الحارس الذكي المشروط" : "تفعيل المؤقت الآن";

    if (isSmartGuard) return;

    try {
      const payload = {
        action: state.action,
        mode: state.mode,
        seconds: getDurationSeconds(),
        target_time: els.clockInput.value || "06:00",
        force: els.forceToggle.checked,
        comment: els.commentInput.value,
      };
      const res = await api("/api/preview", {
        method: "POST",
        body: JSON.stringify(payload),
      });
      els.cmdPreview.textContent = res.command;
    } catch {
      // Ignore transient typing errors
    }
  }

  // Dual SVG Sparkline Renderer
  function buildSparkPaths(series, width = 360, height = 76) {
    if (!series || !series.length) return { line: "", area: "" };
    const pts = series.length === 1 ? [series[0], series[0]] : series;
    const step = width / (pts.length - 1);
    const coords = pts.map((val, idx) => {
      const clamped = Math.max(0, Math.min(100, Number(val) || 0));
      const x = (idx * step).toFixed(1);
      const y = (height - 4 - (clamped / 100) * (height - 10)).toFixed(1);
      return `${x},${y}`;
    });
    const line = `M ${coords.join(" L ")}`;
    const area = `${line} L ${width},${height} L 0,${height} Z`;
    return { line, area };
  }

  function renderSparklines(t) {
    if (Array.isArray(t.cpu_history) && t.cpu_history.length) {
      state.cpuSeries = t.cpu_history.slice(-30);
    } else {
      state.cpuSeries.push(t.cpu_percent || 0);
      if (state.cpuSeries.length > 30) state.cpuSeries.shift();
    }
    if (Array.isArray(t.ram_history) && t.ram_history.length) {
      state.ramSeries = t.ram_history.slice(-30);
    } else {
      state.ramSeries.push(t.ram_percent || 0);
      if (state.ramSeries.length > 30) state.ramSeries.shift();
    }

    const cpuPaths = buildSparkPaths(state.cpuSeries);
    const ramPaths = buildSparkPaths(state.ramSeries);
    els.cpuLinePath.setAttribute("d", cpuPaths.line);
    els.cpuAreaPath.setAttribute("d", cpuPaths.area);
    els.ramLinePath.setAttribute("d", ramPaths.line);
    els.ramAreaPath.setAttribute("d", ramPaths.area);
  }

  function renderCountdown() {
    const active = Boolean(state.activeTimer && state.activeTimer.active && state.localRemaining > 0);
    if (active) {
      const pct = state.totalDuration > 0 ? Math.min(1, state.localRemaining / state.totalDuration) : 0;
      const offset = RING_CIRCUMFERENCE * (1 - pct);
      els.ringProgress.style.strokeDashoffset = String(offset);
      const hms = fmtHMS(state.localRemaining);
      els.countdownDisplay.textContent = hms;
      els.eyeClock.textContent = hms;
      els.timerBadge.innerHTML = `<span class="mono">ACTIVE</span> // قيد العد`;
      const actLabel = `سيتم تنفيذ: ${state.activeTimer.action_ar}`;
      els.timerHeading.textContent = actLabel;
      els.eyeActionLabel.textContent = actLabel;
      const targetStr = (state.activeTimer.target_at || "").slice(11, 19) || "--:--:--";
      els.targetTimeText.textContent = targetStr;
      els.eyeTarget.innerHTML = `موعد التنفيذ: <span class="mono">${escapeHtml(targetStr)}</span>`;
      els.countdownSub.textContent = state.activeTimer.force ? "فرض إغلاق التطبيقات (/f)" : "تنفيذ قياسي آمن";
      els.abortBtn.classList.remove("hidden");
      els.eyeAbortBtn.classList.remove("hidden");
      els.quickExtendBar.classList.remove("hidden");
    } else {
      els.ringProgress.style.strokeDashoffset = String(RING_CIRCUMFERENCE);
      els.countdownDisplay.textContent = "00:00:00";
      els.eyeClock.textContent = new Date().toLocaleTimeString("en-GB", { hour12: false });
      els.timerBadge.innerHTML = `<span class="mono">STANDBY</span>`;
      els.timerHeading.textContent = "لا يوجد مؤقت نشط";
      els.eyeActionLabel.textContent = "الساعة الليلية — لا يوجد مؤقت نشط";
      els.targetTimeText.textContent = "--:--:--";
      els.eyeTarget.textContent = state.awakeMode ? "وضع اليقظة نشط (منع السكون)" : "وضع الاستعداد";
      els.countdownSub.textContent = state.awakeMode ? "وضع اليقظة نشط" : "جاهز للجدولة";
      els.abortBtn.classList.add("hidden");
      els.eyeAbortBtn.classList.add("hidden");
      els.quickExtendBar.classList.add("hidden");
    }
  }

  function applyLanBlock(lan, isLocal) {
    state.lanEnabled = Boolean(lan.enabled);
    els.lanToggle.checked = state.lanEnabled;
    els.lanToggle.disabled = !isLocal;
    els.lanStateText.textContent = state.lanEnabled ? "مُفعّل" : "مُغلق";
    els.autostartToggle.checked = Boolean(lan.autostart);
    els.trustedCount.textContent = String(lan.trusted_devices ?? 0);

    if (!isLocal) {
      els.lanPanel.classList.add("hidden");
      els.tabletInfoCard.classList.remove("hidden");
      els.tabletModeBadge.classList.remove("hidden");
      return;
    }

    els.lanPanel.classList.remove("hidden");
    els.tabletInfoCard.classList.add("hidden");
    els.tabletModeBadge.classList.add("hidden");

    if (state.lanEnabled) {
      els.lanDetails.classList.remove("hidden");
      els.lanUrl.textContent = lan.url || "--";
      els.lanMdnsUrl.textContent = lan.mdns_url || "--";
      els.lanPin.textContent = lan.pin || "------";
      const sig = `${lan.url}|${lan.pin}`;
      if (sig !== state.lastQrSignature && lan.url) {
        state.lastQrSignature = sig;
        els.qrImage.src = `/api/qr.svg?v=${encodeURIComponent(sig)}`;
      }
    } else {
      els.lanDetails.classList.add("hidden");
    }

    const devices = Array.isArray(lan.devices) ? lan.devices : [];
    if (!devices.length) {
      els.devicesListWrap.innerHTML = "";
    } else {
      els.devicesListWrap.innerHTML = devices
        .map(
          (d) => `<div class="device-row">
            <span><strong>${escapeHtml(d.device)}</strong> — <span class="mono">${escapeHtml((d.created_at || "").slice(0, 16).replace("T", " "))}</span></span>
            <button type="button" class="copy-mini revoke-one-btn" data-id="${escapeHtml(d.id)}">فصل</button>
          </div>`
        )
        .join("");
      els.devicesListWrap.querySelectorAll(".revoke-one-btn").forEach((btn) => {
        btn.addEventListener("click", async () => {
          try {
            const res = await api("/api/settings/revoke-device", {
              method: "POST",
              body: JSON.stringify({ id: btn.dataset.id }),
            });
            applyLanBlock(res.lan, true);
            showToast("تم فصل الجهاز المحدد");
          } catch (err) {
            showToast(`خطأ: ${err.message}`);
          }
        });
      });
    }
  }

  function applyStatusPayload(data) {
    if (typeof data.is_local === "boolean") {
      state.isLocal = data.is_local;
    }

    if (typeof data.awake_mode === "boolean") {
      state.awakeMode = data.awake_mode;
      els.awakeQuickBtn.classList.toggle("awake-on", state.awakeMode);
      els.awakeQuickBtn.setAttribute("aria-pressed", state.awakeMode ? "true" : "false");
      els.awakeQuickText.textContent = state.awakeMode ? "اليقظة: نشط" : "اليقظة: متوقف";
    }

    if (data.telemetry) {
      const t = data.telemetry;
      els.chipHost.textContent = t.hostname || "PC";
      els.pinHost.textContent = t.hostname || "PC";
      els.chipCpu.innerHTML = `المعالج: <strong class="mono">${t.cpu_percent ?? 0}%</strong>`;
      els.chipRam.innerHTML = `الذاكرة: <strong class="mono">${t.ram_percent}%</strong>`;
      els.sparkCpuVal.textContent = `${t.cpu_percent ?? 0}%`;
      els.sparkRamVal.textContent = `${t.ram_percent}%`;
      els.sparkUptimeVal.textContent = fmtHMS(t.uptime_seconds || 0);
      els.idleReadout.innerHTML = `خمول: <span class="mono">${t.idle_seconds ?? 0}</span>ث`;

      if (t.battery_percent !== null && t.battery_percent !== undefined) {
        els.chipBattery.classList.remove("hidden");
        els.chipBattery.innerHTML = `البطارية: <strong class="mono">${t.battery_percent}%</strong>`;
      } else {
        els.chipBattery.classList.add("hidden");
      }
      renderSparklines(t);
    }

    if (data.smart_guard) {
      state.smartGuard = data.smart_guard;
      if (state.smartGuard.active) {
        els.smartGuardBanner.classList.remove("hidden");
        const sg = state.smartGuard;
        if (sg.kind === "idle") {
          els.smartGuardHeading.textContent = `حارس الخمول نشط — سينفذ (${sg.action_ar})`;
          els.smartGuardDesc.textContent = `التقدم الحالي للخمول: ${sg.accumulated_seconds} / ${sg.target_seconds} ثانية`;
        } else {
          els.smartGuardHeading.textContent = `حارس هدوء المعالج نشط (<${sg.threshold_percent}%) — سينفذ (${sg.action_ar})`;
          els.smartGuardDesc.textContent = `ثبات الهدوء المتراكم: ${sg.accumulated_seconds} / ${sg.target_seconds} ثانية`;
        }
      } else {
        els.smartGuardBanner.classList.add("hidden");
      }
    }

    if (data.timer) {
      state.activeTimer = data.timer;
      state.localRemaining = Number(data.timer.remaining_seconds || 0);
      state.totalDuration = Number(data.timer.duration_seconds || state.localRemaining || 1);
      renderCountdown();
    }

    if (data.external_shutdown && data.external_shutdown.detected) {
      const ext = data.external_shutdown;
      const tStr = (ext.event_time || "").replace("T", " ");
      els.externalDesc.textContent = `نوع الأمر: ${ext.shutdown_type} — توقيت الإنشاء: ${tStr}`;
      els.externalBanner.classList.remove("hidden");
    } else if ("external_shutdown" in data) {
      els.externalBanner.classList.add("hidden");
    }

    if (data.lan) {
      applyLanBlock(data.lan, state.isLocal);
    }

    if (Array.isArray(data.history)) {
      const history = data.history;
      if (!history.length) {
        els.historyBody.innerHTML = `<tr><td colspan="4" class="empty-cell">لا توجد عمليات مسجلة بعد.</td></tr>`;
      } else {
        const evLabels = {
          scheduled: "مجدول",
          cancelled: "ملغى",
          executed: "منفذ",
          external_abort: "إلغاء خارجي",
          smart_guard: "حارس ذكي",
          awake: "يقظة",
        };
        els.historyBody.innerHTML = history
          .slice(0, 10)
          .map((row) => {
            const time = escapeHtml((row.timestamp || "").slice(11, 19));
            const act = escapeHtml(row.action_ar || row.action || "");
            const ev = escapeHtml(evLabels[row.event] || row.event || "");
            const note = escapeHtml(row.note || "");
            return `<tr>
              <td class="mono">${time}</td>
              <td><strong>${act}</strong></td>
              <td>${ev}</td>
              <td>${note}</td>
            </tr>`;
          })
          .join("");
      }
    }
  }

  async function fetchStatus() {
    try {
      const data = await api("/api/status");
      els.pinOverlay.classList.add("hidden");
      applyStatusPayload(data);
    } catch {
      // Handled by api()
    }
  }

  // PowerToys Awake Toggle
  els.awakeQuickBtn.addEventListener("click", async () => {
    try {
      const data = await api("/api/awake", {
        method: "POST",
        body: JSON.stringify({ enabled: !state.awakeMode }),
      });
      applyStatusPayload(data);
      showToast(data.awake_mode ? "تم تفعيل وضع اليقظة (منع السكون)" : "تم إيقاف وضع اليقظة");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  // Action tiles
  els.actionTiles.forEach((tile) => {
    tile.addEventListener("click", () => {
      els.actionTiles.forEach((t) => {
        t.classList.remove("active");
        t.setAttribute("aria-checked", "false");
      });
      tile.classList.add("active");
      tile.setAttribute("aria-checked", "true");
      state.action = tile.dataset.action;
      refreshPreview();
    });
  });

  // Trigger Mode toggle (4 modes)
  els.modeBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      els.modeBtns.forEach((b) => {
        b.classList.remove("active");
        b.setAttribute("aria-selected", "false");
      });
      btn.classList.add("active");
      btn.setAttribute("aria-selected", "true");
      state.mode = btn.dataset.mode;
      els.durationPane.classList.toggle("hidden", state.mode !== "duration");
      els.clockPane.classList.toggle("hidden", state.mode !== "clock");
      els.idlePane.classList.toggle("hidden", state.mode !== "idle");
      els.cpuQuietPane.classList.toggle("hidden", state.mode !== "cpu_quiet");
      refreshPreview();
    });
  });

  // Presets
  els.presetChips.forEach((chip) => {
    chip.addEventListener("click", () => {
      els.presetChips.forEach((c) => c.classList.remove("active"));
      chip.classList.add("active");
      setDurationInputs(parseInt(chip.dataset.seconds, 10));
      refreshPreview();
    });
  });

  [els.hoursInput, els.minutesInput, els.secondsInput].forEach((inp) => {
    inp.addEventListener("input", () => {
      els.presetChips.forEach((c) => c.classList.remove("active"));
      refreshPreview();
    });
  });

  [els.clockInput, els.forceToggle, els.commentInput].forEach((inp) => {
    inp.addEventListener("input", refreshPreview);
    inp.addEventListener("change", refreshPreview);
  });

  els.copyCmdBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.cmdPreview.textContent);
      showToast("تم نسخ الأمر التنفيذي");
    } catch {
      showToast("تعذر النسخ التلقائي");
    }
  });

  // Schedule or Smart Guard CTA
  els.scheduleBtn.addEventListener("click", async () => {
    els.scheduleBtn.disabled = true;
    try {
      if (state.mode === "idle" || state.mode === "cpu_quiet") {
        const mins =
          state.mode === "idle"
            ? Math.max(1, parseInt(els.idleMinutesInput.value || "20", 10))
            : Math.max(1, parseInt(els.cpuHoldMinutesInput.value || "3", 10));
        const threshold = Math.max(3, parseInt(els.cpuThresholdInput.value || "12", 10));
        const data = await api("/api/smart-guard", {
          method: "POST",
          body: JSON.stringify({
            kind: state.mode,
            action: state.action,
            threshold_percent: threshold,
            target_seconds: mins * 60,
            force: els.forceToggle.checked,
          }),
        });
        applyStatusPayload(data);
        showToast("تم تفعيل الحارس الذكي المشروط بنجاح");
      } else {
        const payload = {
          action: state.action,
          mode: state.mode,
          seconds: getDurationSeconds(),
          target_time: els.clockInput.value || "06:00",
          force: els.forceToggle.checked,
          comment: els.commentInput.value,
          replace_existing: true,
        };
        const data = await api("/api/schedule", {
          method: "POST",
          body: JSON.stringify(payload),
        });
        applyStatusPayload(data);
        showToast("تم تفعيل المؤقت بنجاح");
      }
    } catch (err) {
      if (err.message !== "AUTH_REQUIRED") {
        showToast(`خطأ: ${err.message}`);
      }
    } finally {
      els.scheduleBtn.disabled = false;
    }
  });

  // Dynamic Quick Extend / Shorten Pills (+5m, +15m, +30m, -5m)
  document.querySelectorAll("[data-adjust]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const delta = parseInt(btn.dataset.adjust, 10);
      try {
        const data = await api("/api/schedule/adjust", {
          method: "POST",
          body: JSON.stringify({ delta_seconds: delta }),
        });
        applyStatusPayload(data);
        showToast(delta > 0 ? "تم تمديد وقت المؤقت" : "تم تقليص وقت المؤقت");
      } catch (err) {
        showToast(`تعذر التعديل: ${err.message}`);
      }
    });
  });

  // Abort & Cancel Smart Guard
  async function triggerAbort() {
    try {
      const data = await api("/api/abort", { method: "POST", body: "{}" });
      applyStatusPayload(data);
      showToast("تم إلغاء المؤقت بنجاح (shutdown /a)");
    } catch (err) {
      showToast(`تعذر الإلغاء: ${err.message}`);
    }
  }
  els.abortBtn.addEventListener("click", triggerAbort);
  els.abortExternalBtn.addEventListener("click", triggerAbort);
  els.eyeAbortBtn.addEventListener("click", triggerAbort);

  els.cancelGuardBtn.addEventListener("click", async () => {
    try {
      const data = await api("/api/smart-guard/cancel", { method: "POST", body: "{}" });
      applyStatusPayload(data);
      showToast("تم إيقاف الحارس الذكي");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  // Media & Display Remote Deck
  document.querySelectorAll("[data-remote]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      try {
        const res = await api("/api/media", {
          method: "POST",
          body: JSON.stringify({ command: btn.dataset.remote }),
        });
        showToast(`تم التنفيذ: ${res.label_ar}`);
      } catch (err) {
        if (err.message !== "AUTH_REQUIRED") showToast(`خطأ: ${err.message}`);
      }
    });
  });

  // Virtual Liquid Glass Trackpad (Throttled high-speed relative cursor)
  (() => {
    let dragging = false;
    let movedTotal = 0;
    let lastX = 0;
    let lastY = 0;
    let accX = 0;
    let accY = 0;
    let flushPending = false;
    let downTime = 0;

    function flushMove() {
      flushPending = false;
      const dx = Math.round(accX);
      const dy = Math.round(accY);
      accX -= dx;
      accY -= dy;
      if (dx === 0 && dy === 0) return;
      api("/api/input", {
        method: "POST",
        body: JSON.stringify({ kind: "move", dx, dy }),
      }).catch(() => {});
    }

    els.trackpadArea.addEventListener("pointerdown", (e) => {
      dragging = true;
      movedTotal = 0;
      downTime = performance.now();
      lastX = e.clientX;
      lastY = e.clientY;
      els.trackpadArea.setPointerCapture(e.pointerId);
      const rect = els.trackpadArea.getBoundingClientRect();
      els.trackpadDot.style.left = `${e.clientX - rect.left}px`;
      els.trackpadDot.style.top = `${e.clientY - rect.top}px`;
      els.trackpadDot.classList.remove("hidden");
    });

    els.trackpadArea.addEventListener("pointermove", (e) => {
      if (!dragging) return;
      const sens = parseFloat(els.trackpadSens.value || "1.6");
      const rawDx = e.clientX - lastX;
      const rawDy = e.clientY - lastY;
      lastX = e.clientX;
      lastY = e.clientY;
      movedTotal += Math.abs(rawDx) + Math.abs(rawDy);
      accX += rawDx * sens;
      accY += rawDy * sens;

      const rect = els.trackpadArea.getBoundingClientRect();
      els.trackpadDot.style.left = `${Math.max(0, Math.min(rect.width, e.clientX - rect.left))}px`;
      els.trackpadDot.style.top = `${Math.max(0, Math.min(rect.height, e.clientY - rect.top))}px`;

      if (!flushPending) {
        flushPending = true;
        setTimeout(flushMove, 28);
      }
    });

    function endDrag() {
      if (!dragging) return;
      dragging = false;
      els.trackpadDot.classList.add("hidden");
      if (movedTotal < 7 && performance.now() - downTime < 260) {
        api("/api/input", {
          method: "POST",
          body: JSON.stringify({ kind: "click", button: "left" }),
        }).catch(() => {});
      }
    }

    els.trackpadArea.addEventListener("pointerup", endDrag);
    els.trackpadArea.addEventListener("pointercancel", endDrag);

    // Keyboard accessibility on Trackpad (Arrow keys move cursor, Enter/Space left-click)
    els.trackpadArea.addEventListener("keydown", (e) => {
      const step = e.shiftKey ? 45 : 18;
      const map = {
        ArrowUp: [0, -step],
        ArrowDown: [0, step],
        ArrowLeft: [-step, 0],
        ArrowRight: [step, 0],
      };
      if (map[e.key]) {
        e.preventDefault();
        const [dx, dy] = map[e.key];
        api("/api/input", { method: "POST", body: JSON.stringify({ kind: "move", dx, dy }) }).catch(() => {});
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        api("/api/input", { method: "POST", body: JSON.stringify({ kind: "click", button: "left" }) }).catch(() => {});
      }
    });

    // Vertical Scroll Strip
    let scrolling = false;
    let lastSY = 0;
    els.scrollStrip.addEventListener("pointerdown", (e) => {
      scrolling = true;
      lastSY = e.clientY;
      els.scrollStrip.setPointerCapture(e.pointerId);
    });
    els.scrollStrip.addEventListener("pointermove", (e) => {
      if (!scrolling) return;
      const dy = lastSY - e.clientY;
      if (Math.abs(dy) >= 10) {
        lastSY = e.clientY;
        api("/api/input", {
          method: "POST",
          body: JSON.stringify({ kind: "scroll", delta: Math.round(-dy * 4) }),
        }).catch(() => {});
      }
    });
    els.scrollStrip.addEventListener("pointerup", () => {
      scrolling = false;
    });
  })();

  // Mouse Click Buttons
  document.querySelectorAll("[data-mouse]").forEach((btn) => {
    btn.addEventListener("click", () => {
      api("/api/input", {
        method: "POST",
        body: JSON.stringify({ kind: "click", button: btn.dataset.mouse }),
      }).catch(() => {});
    });
  });

  // Remote Text Typing & Hotkeys
  els.remoteTypeForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const text = els.remoteTypeInput.value;
    if (!text) return;
    try {
      await api("/api/input", {
        method: "POST",
        body: JSON.stringify({ kind: "type", text }),
      });
      els.remoteTypeInput.value = "";
      showToast("تمت كتابة النص على الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  document.querySelectorAll("[data-hotkey]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      try {
        await api("/api/input", {
          method: "POST",
          body: JSON.stringify({ kind: "hotkey", key: btn.dataset.hotkey }),
        });
      } catch (err) {
        showToast(`خطأ: ${err.message}`);
      }
    });
  });

  // Clipboard & Open URL on PC
  els.openUrlForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const url = els.openUrlInput.value.trim();
    if (!url) return;
    try {
      await api("/api/open-url", {
        method: "POST",
        body: JSON.stringify({ url }),
      });
      els.openUrlInput.value = "";
      showToast("تم فتح الرابط على شاشة الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.pullClipboardBtn.addEventListener("click", async () => {
    try {
      const res = await api("/api/clipboard");
      els.clipboardText.value = res.text || "";
      showToast("تم سحب نص الحافظة من الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.pushClipboardBtn.addEventListener("click", async () => {
    try {
      await api("/api/clipboard", {
        method: "POST",
        body: JSON.stringify({ text: els.clipboardText.value }),
      });
      showToast("تم إرسال النص إلى حافظة الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  // Smart Scenes / Macros
  document.querySelectorAll("[data-macro]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      try {
        const data = await api("/api/macro", {
          method: "POST",
          body: JSON.stringify({ preset: btn.dataset.macro }),
        });
        applyStatusPayload(data);
        showToast(data.macro_message || "تم تنفيذ الروتين الذكي");
      } catch (err) {
        showToast(`خطأ: ${err.message}`);
      }
    });
  });

  // OLED Night Eye Mode
  els.eyeModeBtn.addEventListener("click", () => {
    renderCountdown();
    els.eyeOverlay.classList.remove("hidden");
  });
  els.eyeCloseBtn.addEventListener("click", () => els.eyeOverlay.classList.add("hidden"));
  els.eyeScreenOffBtn.addEventListener("click", async () => {
    try {
      await api("/api/media", {
        method: "POST",
        body: JSON.stringify({ command: "screen_off" }),
      });
      showToast("تم إطفاء شاشة الكمبيوتر");
    } catch {}
  });

  // Command Palette (Ctrl+K)
  const COMMANDS = [
    { label: "جدولة إيقاف تشغيل بعد 15 دقيقة", tag: "طاقة", run: () => quickSchedule("shutdown", 900) },
    { label: "جدولة إيقاف تشغيل بعد 30 دقيقة", tag: "طاقة", run: () => quickSchedule("shutdown", 1800) },
    { label: "جدولة إيقاف تشغيل بعد ساعة واحدة", tag: "طاقة", run: () => quickSchedule("shutdown", 3600) },
    { label: "إلغاء أي مؤقت نشط فورًا (shutdown /a)", tag: "طوارئ", run: triggerAbort },
    { label: "إطفاء شاشة الكمبيوتر فقط", tag: "شاشة", run: () => quickRemote("screen_off") },
    { label: "تبديل وضع اليقظة (منع السكون Awake)", tag: "يقظة", run: () => els.awakeQuickBtn.click() },
    { label: "تشغيل روتين النوم السينمائي (30د)", tag: "روتين", run: () => runMacro("cinema_sleep") },
    { label: "تفعيل حارس الرندر والتحميل الليلي (<12%)", tag: "روتين", run: () => runMacro("night_render") },
    { label: "قفل الخصوصية الفوري (كتم + قفل + شاشة)", tag: "أمان", run: () => runMacro("instant_privacy") },
    { label: "فتح لوحة اللمس الافتراضية للماوس", tag: "تبويب", run: () => switchTab("remote") },
    { label: "تشغيل وضع السرير الليلي الخافت (Eye Mode)", tag: "عرض", run: () => els.eyeModeBtn.click() },
    { label: "تبديل المظهر (الزجاج الفحمي / الورق الدافئ)", tag: "مظهر", run: () => els.themeToggle.click() },
    { label: "تصدير تقرير PDF بهوية الفحم والنحاس", tag: "تقرير", run: () => els.exportPdfBtn.click() },
  ];

  async function quickSchedule(action, seconds) {
    const data = await api("/api/schedule", {
      method: "POST",
      body: JSON.stringify({ action, mode: "duration", seconds, force: false, comment: "أمر سريع" }),
    });
    applyStatusPayload(data);
    showToast("تم تفعيل المؤقت السريع");
  }

  async function quickRemote(command) {
    const res = await api("/api/media", {
      method: "POST",
      body: JSON.stringify({ command }),
    });
    showToast(`تم التنفيذ: ${res.label_ar}`);
  }

  async function runMacro(preset) {
    const data = await api("/api/macro", {
      method: "POST",
      body: JSON.stringify({ preset }),
    });
    applyStatusPayload(data);
    showToast(data.macro_message || "تم تنفيذ الروتين");
  }

  function renderCmdList(filter = "") {
    const q = filter.trim().toLowerCase();
    const items = COMMANDS.filter((c) => !q || c.label.toLowerCase().includes(q) || c.tag.includes(q));
    els.cmdList.innerHTML = items
      .map(
        (c, idx) =>
          `<button type="button" role="option" class="cmd-item" data-idx="${COMMANDS.indexOf(c)}">
            <span>${escapeHtml(c.label)}</span>
            <span class="badge-dark mono">${escapeHtml(c.tag)}</span>
          </button>`
      )
      .join("");
    els.cmdList.querySelectorAll(".cmd-item").forEach((btn) => {
      btn.addEventListener("click", () => {
        const cmd = COMMANDS[parseInt(btn.dataset.idx, 10)];
        els.cmdPaletteOverlay.classList.add("hidden");
        if (cmd) cmd.run();
      });
    });
  }

  function openCmdPalette() {
    els.cmdSearchInput.value = "";
    renderCmdList("");
    els.cmdPaletteOverlay.classList.remove("hidden");
    setTimeout(() => els.cmdSearchInput.focus(), 30);
  }

  els.openCmdBtn.addEventListener("click", openCmdPalette);
  els.cmdSearchInput.addEventListener("input", () => renderCmdList(els.cmdSearchInput.value));
  els.cmdPaletteOverlay.addEventListener("click", (e) => {
    if (e.target === els.cmdPaletteOverlay) els.cmdPaletteOverlay.classList.add("hidden");
  });

  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      openCmdPalette();
    } else if (e.key === "Escape") {
      els.cmdPaletteOverlay.classList.add("hidden");
      els.eyeOverlay.classList.add("hidden");
    }
  });

  // LAN, Autostart, PIN & Revoke
  els.lanToggle.addEventListener("change", async () => {
    try {
      const res = await api("/api/lan", {
        method: "POST",
        body: JSON.stringify({ enabled: els.lanToggle.checked }),
      });
      applyLanBlock(res.lan, true);
      showToast(res.lan.enabled ? "تم تفعيل الربط التلقائي للتابلت" : "تم إغلاق الوصول الشبكي");
    } catch (err) {
      els.lanToggle.checked = !els.lanToggle.checked;
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.autostartToggle.addEventListener("change", async () => {
    try {
      const res = await api("/api/settings/autostart", {
        method: "POST",
        body: JSON.stringify({ enabled: els.autostartToggle.checked }),
      });
      applyLanBlock(res.lan, true);
      showToast(res.autostart ? "تم تفعيل التشغيل التلقائي مع Windows" : "تم إيقاف التشغيل التلقائي");
    } catch (err) {
      els.autostartToggle.checked = !els.autostartToggle.checked;
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.rotatePinBtn.addEventListener("click", async () => {
    try {
      const res = await api("/api/settings/pin", { method: "POST", body: "{}" });
      applyLanBlock(res.lan, true);
      showToast("تم توليد رمز PIN جديد وتحديث كود QR");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.revokeDevicesBtn.addEventListener("click", async () => {
    try {
      const res = await api("/api/settings/revoke-devices", { method: "POST", body: "{}" });
      applyLanBlock(res.lan, true);
      showToast("تم فصل جميع الأجهزة المرتبطة بنجاح");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.copyLanBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.lanUrl.textContent);
      showToast("تم نسخ رابط التابلت");
    } catch {
      showToast("تعذر نسخ الرابط");
    }
  });

  els.pinForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    els.pinError.classList.add("hidden");
    try {
      await api("/api/auth/verify", {
        method: "POST",
        body: JSON.stringify({
          pin: els.pinInput.value,
          remember: els.pinRemember.checked,
        }),
      });
      els.pinInput.value = "";
      els.pinOverlay.classList.add("hidden");
      await fetchStatus();
      showToast("تم ربط التابلت بنجاح");
    } catch (err) {
      els.pinError.textContent = err.message;
      els.pinError.classList.remove("hidden");
    }
  });

  // Export Obsidian & Copper PDF
  els.exportPdfBtn.addEventListener("click", async () => {
    els.exportPdfBtn.disabled = true;
    showToast("جاري توليد تقرير PDF بهوية الفحم والنحاس...");
    try {
      const res = await fetch("/api/report/pdf");
      if (!res.ok) {
        const errData = await res.json().catch(() => ({}));
        throw new Error(errData.error || "فشل تصدير PDF");
      }
      const blob = await res.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "miqat-power-report.pdf";
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      showToast("تم تنزيل تقرير PDF بنجاح");
    } catch (err) {
      showToast(`خطأ التصدير: ${err.message}`);
    } finally {
      els.exportPdfBtn.disabled = false;
    }
  });

  // 1-second local countdown tick & 3-second server telemetry sync
  setInterval(() => {
    if (state.activeTimer && state.activeTimer.active && state.localRemaining > 0) {
      state.localRemaining -= 1;
    }
    renderCountdown();
  }, 1000);

  setInterval(fetchStatus, 3000);

  // Secure Fragment QR Auto-Pairing (#pair=XXXXXX — never sent in GET query or stored in history)
  async function initBoot() {
    if (window.location.hash && window.location.hash.startsWith("#pair=")) {
      const pairPin = decodeURIComponent(window.location.hash.slice(6)).trim();
      history.replaceState(null, "", window.location.pathname);
      if (pairPin) {
        try {
          await api("/api/auth/verify", {
            method: "POST",
            body: JSON.stringify({ pin: pairPin, remember: true }),
          });
          showToast("تم ربط التابلت تلقائيًا عبر رمز QR");
        } catch (err) {
          showToast(`تعذر الربط التلقائي: ${err.message}`);
        }
      }
    }
    refreshPreview();
    fetchStatus();
  }

  initBoot();
})();
