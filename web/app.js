(() => {
  "use strict";

  const RING_CIRCUMFERENCE = 2 * Math.PI * 92; // 578.05
  const VIEW_META = {
    overview: {
      title: "النظرة العامة والطاقة",
      subtitle: "تحكم سريع في طاقة الكمبيوتر، المؤقت، ووضع اليقظة",
    },
    remote: {
      title: "اللمس والوسائط",
      subtitle: "لوحة لمس مباشرة، كتابة عربي وإنجليزي، وتحكم في الصوت والشاشة",
    },
    deck: {
      title: "لوحة الاختصارات",
      subtitle: "أزرار سريعة مخصصة ومشاهد ذكية تشتغل بضغطة واحدة",
    },
    continuity: {
      title: "الاستمرارية والمفكرة",
      subtitle: "مزامنة الحافظة، فتح الروابط، ومفكرة Markdown مشتركة",
    },
    monitor: {
      title: "المراقبة والتركيز",
      subtitle: "أداء المعالج والذاكرة لحظة بلحظة، العمليات، ومؤقت البومودورو",
    },
    devices: {
      title: "التقارير والأجهزة",
      subtitle: "ربط التابلت بـ QR، إدارة الأجهزة الموثوقة، وسجل العمليات والتقارير",
    },
  };

  const LUCIDE_ICONS = {
    moon: '<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>',
    cpu: '<rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><line x1="9" y1="1" x2="9" y2="4"/><line x1="15" y1="1" x2="15" y2="4"/><line x1="9" y1="20" x2="9" y2="23"/><line x1="15" y1="20" x2="15" y2="23"/>',
    lock: '<rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
    zap: '<polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>',
    play: '<polygon points="5 3 19 12 5 21 5 3"/>',
    "skip-forward": '<polygon points="5 4 15 12 5 20 5 4"/><line x1="19" y1="5" x2="19" y2="19"/>',
    "skip-back": '<polygon points="19 20 9 12 19 4 19 20"/><line x1="5" y1="19" x2="5" y2="5"/>',
    "volume-x": '<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="23" y1="9" x2="17" y2="15"/><line x1="17" y1="9" x2="23" y2="15"/>',
    "monitor-off": '<rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/>',
    bell: '<path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.73 21a2 2 0 0 1-3.46 0"/>',
    power: '<path d="M12 2v10"/><path d="M18.4 6.6a9 9 0 1 1-12.77.04"/>',
    globe: '<circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>',
  };

  const state = {
    view: "overview",
    action: "shutdown",
    mode: "duration",
    authorized: false,
    isLocalConsole: false,
    panicLocked: false,
    lanEnabled: false,
    awakeMode: false,
    activeTimer: null,
    smartGuard: null,
    localRemaining: 0,
    totalDuration: 0,
    cpuSeries: [],
    ramSeries: [],
    lastServerCpuHist: "",
    lastServerRamHist: "",
    deckConfig: { pages: [] },
    deckPageIndex: 0,
    deckEditOpen: false,
    pomodoro: null,
    pairingExpiresIn: 0,
    lastQrSig: "",
    telemetryWs: null,
    telemetryWsConnected: false,
    telemetryReconnectMs: 1200,
    inputWs: null,
    filesWs: null,
    scratchpadContent: "",
    topProcesses: [],
    filesSnapshot: { drops: [], send: [], free_disk_gb: 0, min_free_disk_gb: 5, max_upload_mb: 2048 },
    localUploadActive: false,
    netBridgeStatus: null,
    audioRelayEnabled: false,
    nightMode: false,
    pendingAiNonce: null,
    pendingAiExpiresIn: 0,
  };

  const $ = (id) => document.getElementById(id);

  const els = {
    activeViewTitle: $("activeViewTitle"),
    activeViewSubtitle: $("activeViewSubtitle"),
    sidebarHost: $("sidebarHost"),
    wsStateBadge: $("wsStateBadge"),
    sidebarTimer: $("sidebarTimer"),
    clientRolePill: $("clientRolePill"),
    hdrCpu: $("hdrCpu"),
    hdrRam: $("hdrRam"),
    hdrBatteryPill: $("hdrBatteryPill"),
    hdrBattery: $("hdrBattery"),
    awakeQuickBtn: $("awakeQuickBtn"),
    awakeQuickText: $("awakeQuickText"),
    openCmdBtn: $("openCmdBtn"),
    eyeModeBtn: $("eyeModeBtn"),
    themeToggleBtn: $("themeToggleBtn"),

    externalBanner: $("externalBanner"),
    externalDesc: $("externalDesc"),
    abortExternalBtn: $("abortExternalBtn"),
    smartGuardBanner: $("smartGuardBanner"),
    smartGuardHeading: $("smartGuardHeading"),
    smartGuardDesc: $("smartGuardDesc"),
    cancelGuardBtn: $("cancelGuardBtn"),

    // Overview
    durationPane: $("durationPane"),
    clockPane: $("clockPane"),
    idlePane: $("idlePane"),
    cpuQuietPane: $("cpuQuietPane"),
    hoursInput: $("hoursInput"),
    minutesInput: $("minutesInput"),
    secondsInput: $("secondsInput"),
    clockInput: $("clockInput"),
    idleMinutesInput: $("idleMinutesInput"),
    cpuThresholdInput: $("cpuThresholdInput"),
    cpuHoldMinutesInput: $("cpuHoldMinutesInput"),
    forceWrap: $("forceWrap"),
    forceToggle: $("forceToggle"),
    commentWrap: $("commentWrap"),
    commentInput: $("commentInput"),
    termPreviewBar: $("termPreviewBar"),
    cmdPreview: $("cmdPreview"),
    copyCmdBtn: $("copyCmdBtn"),
    scheduleBtn: $("scheduleBtn"),
    scheduleBtnText: $("scheduleBtnText"),
    abortBtn: $("abortBtn"),
    timerStateBadge: $("timerStateBadge"),
    timerHeading: $("timerHeading"),
    targetTimeText: $("targetTimeText"),
    ringProgress: $("ringProgress"),
    countdownDisplay: $("countdownDisplay"),
    countdownSub: $("countdownSub"),
    quickExtendBar: $("quickExtendBar"),
    overviewIdleVal: $("overviewIdleVal"),
    overviewCpuVal: $("overviewCpuVal"),
    overviewRamVal: $("overviewRamVal"),
    overviewUptimeVal: $("overviewUptimeVal"),
    overviewCpuLine: $("overviewCpuLine"),
    overviewRamLine: $("overviewRamLine"),
    aiCommandForm: $("aiCommandForm"),
    aiPromptInput: $("aiPromptInput"),
    aiMicBtn: $("aiMicBtn"),
    aiSendBtn: $("aiSendBtn"),
    aiModeBadge: $("aiModeBadge"),
    aiReplyBox: $("aiReplyBox"),
    aiReplyBadge: $("aiReplyBadge"),
    aiReplyText: $("aiReplyText"),

    // Remote
    trackpadArea: $("trackpadArea"),
    trackpadDot: $("trackpadDot"),
    trackpadSens: $("trackpadSens"),
    scrollStrip: $("scrollStrip"),
    remoteTypeForm: $("remoteTypeForm"),
    remoteTypeInput: $("remoteTypeInput"),
    audioRelayCard: $("audioRelayCard"),
    audioEngineBadge: $("audioEngineBadge"),
    audioLatencyBadge: $("audioLatencyBadge"),
    audioInsecureNotice: $("audioInsecureNotice"),
    audioRelayToggleBtn: $("audioRelayToggleBtn"),
    audioRelayBtnText: $("audioRelayBtnText"),
    audioAutoDimToggle: $("audioAutoDimToggle"),
    audioGainRange: $("audioGainRange"),
    audioGainVal: $("audioGainVal"),

    // Deck
    deckPageTabs: $("deckPageTabs"),
    deckToggleEditBtn: $("deckToggleEditBtn"),
    deckGrid: $("deckGrid"),
    deckEditorPanel: $("deckEditorPanel"),
    deckEditorList: $("deckEditorList"),
    deckAddBtn: $("deckAddBtn"),
    deckSaveBtn: $("deckSaveBtn"),

    // Continuity
    clipboardText: $("clipboardText"),
    pullClipboardBtn: $("pullClipboardBtn"),
    pushClipboardBtn: $("pushClipboardBtn"),
    openUrlForm: $("openUrlForm"),
    openUrlInput: $("openUrlInput"),
    scratchpadMeta: $("scratchpadMeta"),
    scratchEditTab: $("scratchEditTab"),
    scratchPreviewTab: $("scratchPreviewTab"),
    scratchpadEmptyHint: $("scratchpadEmptyHint"),
    scratchpadInput: $("scratchpadInput"),
    scratchpadPreview: $("scratchpadPreview"),
    scratchpadSaveBtn: $("scratchpadSaveBtn"),
    scratchpadReloadBtn: $("scratchpadReloadBtn"),
    filesDiskMeta: $("filesDiskMeta"),
    filesRefreshBtn: $("filesRefreshBtn"),
    fileDropzone: $("fileDropzone"),
    filesMaxMb: $("filesMaxMb"),
    filePickerInput: $("filePickerInput"),
    filePickBtn: $("filePickBtn"),
    fileUploadProgressWrap: $("fileUploadProgressWrap"),
    fileUploadName: $("fileUploadName"),
    fileUploadStatus: $("fileUploadStatus"),
    fileUploadBarFill: $("fileUploadBarFill"),
    filesDropsCount: $("filesDropsCount"),
    filesSendCount: $("filesSendCount"),
    filesDropsList: $("filesDropsList"),
    filesSendList: $("filesSendList"),

    // Monitor & Pomodoro
    monCpuVal: $("monCpuVal"),
    monRamVal: $("monRamVal"),
    monRamGb: $("monRamGb"),
    monNetRx: $("monNetRx"),
    monNetTx: $("monNetTx"),
    monStatsSummary: $("monStatsSummary"),
    monCpuLine: $("monCpuLine"),
    monRamLine: $("monRamLine"),
    processesBody: $("processesBody"),
    disksList: $("disksList"),
    pomoPhaseBadge: $("pomoPhaseBadge"),
    pomoTodayCount: $("pomoTodayCount"),
    pomoRing: $("pomoRing"),
    pomoClock: $("pomoClock"),
    pomoPhaseSub: $("pomoPhaseSub"),
    pomoFocusInput: $("pomoFocusInput"),
    pomoBreakInput: $("pomoBreakInput"),
    pomoToggleBtn: $("pomoToggleBtn"),
    pomoSkipBtn: $("pomoSkipBtn"),
    pomoResetBtn: $("pomoResetBtn"),
    pomoHeatmap: $("pomoHeatmap"),

    // Devices & Reports
    localConsoleCard: $("localConsoleCard"),
    remoteDeviceCard: $("remoteDeviceCard"),
    panicLockBtn: $("panicLockBtn"),
    lanToggle: $("lanToggle"),
    lanToggleLabel: $("lanToggleLabel"),
    autostartToggle: $("autostartToggle"),
    qrImage: $("qrImage"),
    pairCountdown: $("pairCountdown"),
    rotatePairingBtn: $("rotatePairingBtn"),
    lanUrlText: $("lanUrlText"),
    copyLanUrlBtn: $("copyLanUrlBtn"),
    pairCodeText: $("pairCodeText"),
    copyPairCodeBtn: $("copyPairCodeBtn"),
    trustedCount: $("trustedCount"),
    revokeAllBtn: $("revokeAllBtn"),
    devicesList: $("devicesList"),
    netBridgeStatusBadge: $("netBridgeStatusBadge"),
    netBridgeToggle: $("netBridgeToggle"),
    netBridgeToggleLabel: $("netBridgeToggleLabel"),
    netBridgeBindLoopback: $("netBridgeBindLoopback"),
    netBridgeBindLan: $("netBridgeBindLan"),
    netBridgePort: $("netBridgePort"),
    netBridgeTunnels: $("netBridgeTunnels"),
    netBridgeRx: $("netBridgeRx"),
    netBridgeTx: $("netBridgeTx"),
    netBridgeCredsBox: $("netBridgeCredsBox"),
    netBridgeUser: $("netBridgeUser"),
    netBridgePass: $("netBridgePass"),
    copyNbUserBtn: $("copyNbUserBtn"),
    copyNbPassBtn: $("copyNbPassBtn"),
    adbReverseCmd: $("adbReverseCmd"),
    copyAdbCmdBtn: $("copyAdbCmdBtn"),
    downloadAiPdfBtn: $("downloadAiPdfBtn"),
    downloadPdfBtn: $("downloadPdfBtn"),
    historyContainer: $("historyContainer"),

    // Overlays & Toast
    eyeOverlay: $("eyeOverlay"),
    eyeActionLabel: $("eyeActionLabel"),
    eyeClock: $("eyeClock"),
    eyeTarget: $("eyeTarget"),
    eyeScreenOffBtn: $("eyeScreenOffBtn"),
    eyeAbortBtn: $("eyeAbortBtn"),
    eyeCloseBtn: $("eyeCloseBtn"),
    cmdOverlay: $("cmdOverlay"),
    cmdSearchInput: $("cmdSearchInput"),
    cmdList: $("cmdList"),
    pairOverlay: $("pairOverlay"),
    pairForm: $("pairForm"),
    pairCodeInput: $("pairCodeInput"),
    pairLabelInput: $("pairLabelInput"),
    pairRememberInput: $("pairRememberInput"),
    pairError: $("pairError"),
    panicOverlay: $("panicOverlay"),
    panicOverlayDesc: $("panicOverlayDesc"),
    panicUnlockBtn: $("panicUnlockBtn"),
    panicRetryBtn: $("panicRetryBtn"),
    aiConfirmOverlay: $("aiConfirmOverlay"),
    aiConfirmCountdown: $("aiConfirmCountdown"),
    aiConfirmSummary: $("aiConfirmSummary"),
    aiConfirmMeta: $("aiConfirmMeta"),
    aiConfirmScrubbed: $("aiConfirmScrubbed"),
    aiConfirmExecuteBtn: $("aiConfirmExecuteBtn"),
    aiConfirmCancelBtn: $("aiConfirmCancelBtn"),
    toast: $("toast"),
  };

  // =========================================================================
  // Utilities: Toast, Escaping, Formatting, Empty State 3-SVG Builder
  // =========================================================================

  let toastTimer = null;
  function showToast(msg) {
    els.toast.textContent = msg;
    els.toast.classList.remove("hidden");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => els.toast.classList.add("hidden"), 3200);
  }

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function fmtHMS(totalSec) {
    const s = Math.max(0, Math.floor(Number(totalSec) || 0));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const rem = s % 60;
    return [h, m, rem].map((n) => String(n).padStart(2, "0")).join(":");
  }

  function fmtMS(totalSec) {
    const s = Math.max(0, Math.floor(Number(totalSec) || 0));
    const m = Math.floor(s / 60);
    const rem = s % 60;
    return `${String(m).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  }

  function renderIconSvg(name) {
    const inner = LUCIDE_ICONS[name] || LUCIDE_ICONS.zap;
    return `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true">${inner}</svg>`;
  }

  function renderEmptyState(question, stepText, variant = "default") {
    const palettes = {
      default: { left: "#25869B", center: "#FFCB36", right: "#41C39F" },
      devices: { left: "#8960DC", center: "#FFAD2F", right: "#75E6B9" },
      notes: { left: "#FD8D83", center: "#FFCA57", right: "#D1C2E8" },
    }[variant] || { left: "#25869B", center: "#FFCB36", right: "#41C39F" };

    return `
      <div class="empty-state">
        <div class="empty-illustrations" aria-hidden="true">
          <svg class="ill-card ill-card-left" viewBox="0 0 96 108" fill="none">
            <ellipse cx="48" cy="100" rx="28" ry="5" fill="#05171D" opacity="0.45"/>
            <rect x="12" y="16" width="72" height="76" rx="16" fill="${palettes.left}" stroke="#05171D" stroke-width="4"/>
            <path d="M28 42H68M28 58H56" stroke="#05171D" stroke-width="4" stroke-linecap="round"/>
            <path d="M18 10L20 14L24 16L20 18L18 22L16 18L12 16L16 14Z" fill="#FFFBE9" stroke="#05171D" stroke-width="2"/>
          </svg>
          <svg class="ill-card ill-card-right" viewBox="0 0 96 108" fill="none">
            <ellipse cx="48" cy="100" rx="28" ry="5" fill="#05171D" opacity="0.45"/>
            <rect x="12" y="16" width="72" height="76" rx="16" fill="${palettes.right}" stroke="#05171D" stroke-width="4"/>
            <circle cx="48" cy="48" r="14" fill="#FFFBE9" stroke="#05171D" stroke-width="4"/>
            <path d="M43 48L47 52L55 44" stroke="#05171D" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>
            <path d="M74 8L79 13" stroke="#FFCB36" stroke-width="3.5" stroke-linecap="round"/>
          </svg>
          <svg class="ill-card ill-card-center" viewBox="0 0 112 124" fill="none">
            <ellipse cx="56" cy="114" rx="34" ry="6" fill="#05171D" opacity="0.6"/>
            <rect x="14" y="18" width="84" height="88" rx="20" fill="${palettes.center}" stroke="#05171D" stroke-width="4.5"/>
            <path d="M34 72C38 54 46 46 56 46C66 46 74 54 78 72" stroke="#05171D" stroke-width="5" stroke-linecap="round"/>
            <path d="M30 72H82" stroke="#05171D" stroke-width="5" stroke-linecap="round"/>
            <circle cx="42" cy="72" r="5" fill="#FFFBE9" stroke="#05171D" stroke-width="3.5"/>
            <circle cx="70" cy="72" r="5" fill="#FFFBE9" stroke="#05171D" stroke-width="3.5"/>
            <path d="M56 6L58.5 11.5L64 14L58.5 16.5L56 22L53.5 16.5L48 14L53.5 11.5Z" fill="#FFFBE9" stroke="#05171D" stroke-width="2.5"/>
            <path d="M10 34H20M92 34H102" stroke="#FFFBE9" stroke-width="3" stroke-linecap="round" stroke-dasharray="4 4"/>
          </svg>
        </div>
        <h3 class="empty-title">${escapeHtml(question)}</h3>
        <p class="empty-subtitle">${escapeHtml(stepText)}</p>
      </div>
    `;
  }

  // =========================================================================
  // Theme Persistence (`jisr_theme`)
  // =========================================================================

  function applyTheme(theme) {
    const normalized = theme === "light" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", normalized);
    localStorage.setItem("jisr_theme", normalized);
    const metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) {
      metaTheme.setAttribute("content", normalized === "light" ? "#F4F8F9" : "#06090A");
    }
  }

  applyTheme(localStorage.getItem("jisr_theme") || "dark");
  els.themeToggleBtn.addEventListener("click", () => {
    const curr = document.documentElement.getAttribute("data-theme");
    applyTheme(curr === "light" ? "dark" : "light");
    showToast(curr === "light" ? "اتفعّل الوضع الداكن" : "اتفعّل الوضع الفاتح");
  });

  // =========================================================================
  // Zero-Trust API Client (`{ ok, data, meta }`, X-Jisr-Client: 1)
  // =========================================================================

  async function api(path, options = {}) {
    const method = (options.method || "GET").toUpperCase();
    const isMutating = method === "POST" || method === "PUT" || method === "DELETE" || method === "PATCH";
    const headers = {
      ...(options.body !== undefined ? { "Content-Type": "application/json" } : {}),
      ...(isMutating ? { "X-Jisr-Client": "1" } : {}),
      ...(options.headers || {}),
    };

    const res = await fetch(path, {
      ...options,
      method,
      headers,
      credentials: "same-origin",
    });

    const json = await res.json().catch(() => null);
    const payload = json && typeof json === "object" && "data" in json ? json.data : json;

    if (res.status === 401) {
      state.authorized = false;
      if (!options.skipAuthModal) {
        els.pairOverlay.classList.remove("hidden");
      }
      throw new Error((payload && payload.message) || "مطلوب ربط الجهاز الأول");
    }

    if (res.status === 503 && payload && payload.code === "PANIC_LOCKED") {
      state.panicLocked = true;
      showPanicOverlay();
      throw new Error(payload.message || "تم تفعيل القفل الطارئ");
    }

    if (!res.ok || (json && json.ok === false)) {
      const err = new Error((payload && payload.message) || `HTTP ${res.status}`);
      err.status = res.status;
      err.code = payload && payload.code;
      throw err;
    }

    return payload;
  }

  let audioPlayer = null;

  function showPanicOverlay() {
    els.panicOverlay.classList.remove("hidden");
    els.panicUnlockBtn.classList.toggle("hidden", !state.isLocalConsole);
    els.panicOverlayDesc.textContent = state.isLocalConsole
      ? "القفل الطارئ مقفول على كل الأجهزة الخارجية. تقدر تفكه دلوقتي من هنا."
      : "كل الاتصالات الخارجية والـ WebSockets مقفولة دلوقتي. فك القفل متاح من شاشة الكمبيوتر الأساسية بس.";
    if (audioPlayer && audioPlayer.playing) {
      audioPlayer.stop(false);
    }
    if (state.filesWs) {
      try { state.filesWs.close(); } catch {}
      state.filesWs = null;
    }
    if (els.aiConfirmOverlay) {
      els.aiConfirmOverlay.classList.add("hidden");
    }
    state.pendingAiNonce = null;
    state.pendingAiExpiresIn = 0;
  }

  // =========================================================================
  // View Navigation (6 Base Views)
  // =========================================================================

  function switchView(viewId) {
    if (!VIEW_META[viewId]) viewId = "overview";
    state.view = viewId;

    document.querySelectorAll("[data-view]").forEach((btn) => {
      const active = btn.dataset.view === viewId;
      btn.classList.toggle("active", active);
      if (btn.hasAttribute("aria-selected")) {
        btn.setAttribute("aria-selected", active ? "true" : "false");
      }
    });

    Object.keys(VIEW_META).forEach((id) => {
      const sec = $(`view-${id}`);
      if (sec) sec.classList.toggle("hidden", id !== viewId);
    });

    els.activeViewTitle.textContent = VIEW_META[viewId].title;
    els.activeViewSubtitle.textContent = VIEW_META[viewId].subtitle;

    if (viewId === "remote") {
      ensureInputWs();
      refreshAudioStatus();
    } else if (viewId === "devices") {
      refreshNetBridgeStatus();
      if (state.isLocalConsole) {
        refreshPairingInfo();
        refreshDevicesList();
      }
    } else if (viewId === "continuity") {
      loadScratchpad();
      refreshFilesList();
      connectFilesWs();
    } else if (viewId === "deck") {
      loadDeck();
    }
  }

  document.querySelectorAll("[data-view]").forEach((btn) => {
    btn.addEventListener("click", () => switchView(btn.dataset.view));
  });

  // =========================================================================
  // View 1: Overview & Power Scheduler
  // =========================================================================

  function getDurationSeconds() {
    const h = Math.max(0, parseInt(els.hoursInput.value || "0", 10));
    const m = Math.max(0, parseInt(els.minutesInput.value || "0", 10));
    const s = Math.max(0, parseInt(els.secondsInput.value || "0", 10));
    return h * 3600 + m * 60 + s;
  }

  function setDurationInputs(totalSeconds) {
    els.hoursInput.value = Math.floor(totalSeconds / 3600);
    els.minutesInput.value = Math.floor((totalSeconds % 3600) / 60);
    els.secondsInput.value = totalSeconds % 60;
  }

  async function refreshPreview() {
    const isShutdownLike = state.action === "shutdown" || state.action === "restart";
    const isSmartGuard = state.mode === "idle" || state.mode === "cpu_quiet";
    els.forceWrap.classList.toggle("hidden", !isShutdownLike);
    els.commentWrap.classList.toggle("hidden", !isShutdownLike || isSmartGuard);
    els.termPreviewBar.classList.toggle("hidden", isSmartGuard);
    els.scheduleBtnText.textContent = isSmartGuard ? "فعّل الحارس الذكي" : "تفعيل المؤقت الآن";

    if (isSmartGuard || !state.authorized) return;

    try {
      const data = await api("/api/v1/power/preview", {
        method: "POST",
        body: JSON.stringify({
          action: state.action,
          mode: state.mode,
          seconds: getDurationSeconds(),
          target_time: els.clockInput.value || "06:00",
          force: els.forceToggle.checked,
          comment: els.commentInput.value,
        }),
      });
      els.cmdPreview.textContent = data.command;
    } catch {
      // Ignore transient preview errors while typing
    }
  }

  document.querySelectorAll(".action-tile").forEach((tile) => {
    tile.addEventListener("click", () => {
      document.querySelectorAll(".action-tile").forEach((t) => {
        t.classList.remove("active");
        t.setAttribute("aria-checked", "false");
      });
      tile.classList.add("active");
      tile.setAttribute("aria-checked", "true");
      state.action = tile.dataset.action;
      refreshPreview();
    });
  });

  document.querySelectorAll("[data-mode]").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("[data-mode]").forEach((b) => {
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

  document.querySelectorAll("#durationPane .chip-btn[data-seconds]").forEach((chip) => {
    chip.addEventListener("click", () => {
      document.querySelectorAll("#durationPane .chip-btn[data-seconds]").forEach((c) => c.classList.remove("active"));
      chip.classList.add("active");
      setDurationInputs(parseInt(chip.dataset.seconds, 10));
      refreshPreview();
    });
  });

  [els.hoursInput, els.minutesInput, els.secondsInput].forEach((inp) => {
    inp.addEventListener("input", () => {
      document.querySelectorAll("#durationPane .chip-btn[data-seconds]").forEach((c) => c.classList.remove("active"));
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
      showToast("اتنسخ الأمر");
    } catch {
      showToast("مقدرناش ننسخ تلقائي");
    }
  });

  els.scheduleBtn.addEventListener("click", async () => {
    els.scheduleBtn.disabled = true;
    try {
      if (state.mode === "idle" || state.mode === "cpu_quiet") {
        const mins =
          state.mode === "idle"
            ? Math.max(1, parseInt(els.idleMinutesInput.value || "20", 10))
            : Math.max(1, parseInt(els.cpuHoldMinutesInput.value || "3", 10));
        const threshold = Math.max(3, parseInt(els.cpuThresholdInput.value || "12", 10));
        const status = await api("/api/v1/power/smart-guard", {
          method: "POST",
          body: JSON.stringify({
            kind: state.mode,
            action: state.action,
            threshold_percent: threshold,
            target_seconds: mins * 60,
            force: els.forceToggle.checked,
          }),
        });
        applyStatusPayload(status);
        showToast("الحارس الذكي اشتغل وبدأ يراقب");
      } else {
        const status = await api("/api/v1/power/schedule", {
          method: "POST",
          body: JSON.stringify({
            action: state.action,
            mode: state.mode,
            seconds: getDurationSeconds(),
            target_time: els.clockInput.value || "06:00",
            force: els.forceToggle.checked,
            comment: els.commentInput.value,
            replace_existing: true,
          }),
        });
        applyStatusPayload(status);
        showToast("تمام، المؤقت اتفعل");
      }
    } catch (err) {
      showToast(`حصلت مشكلة: ${err.message}`);
    } finally {
      els.scheduleBtn.disabled = false;
    }
  });

  document.querySelectorAll("[data-adjust]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const delta = parseInt(btn.dataset.adjust, 10);
      try {
        const status = await api("/api/v1/power/adjust", {
          method: "POST",
          body: JSON.stringify({ delta_seconds: delta }),
        });
        applyStatusPayload(status);
        showToast(delta > 0 ? "زودنا وقت المؤقت" : "قللنا وقت المؤقت");
      } catch (err) {
        showToast(`مقدرناش نعدّل: ${err.message}`);
      }
    });
  });

  async function triggerAbort() {
    try {
      const status = await api("/api/v1/power/abort", { method: "POST", body: "{}" });
      applyStatusPayload(status);
      showToast("اتلغى المؤقت بنجاح");
    } catch (err) {
      showToast(`مقدرناش نلغي: ${err.message}`);
    }
  }

  els.abortBtn.addEventListener("click", triggerAbort);
  els.abortExternalBtn.addEventListener("click", triggerAbort);
  els.eyeAbortBtn.addEventListener("click", triggerAbort);

  els.cancelGuardBtn.addEventListener("click", async () => {
    try {
      const status = await api("/api/v1/power/smart-guard/cancel", { method: "POST", body: "{}" });
      applyStatusPayload(status);
      showToast("وقفنا الحارس الذكي");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.awakeQuickBtn.addEventListener("click", async () => {
    try {
      const status = await api("/api/v1/power/awake", {
        method: "POST",
        body: JSON.stringify({ enabled: !state.awakeMode }),
      });
      applyStatusPayload(status);
      showToast(status.awake_mode ? "وضع اليقظة شغّال — الجهاز مش هينام" : "وضع اليقظة اتقفل");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  function renderCountdown() {
    const active = Boolean(state.activeTimer && state.activeTimer.active && state.localRemaining > 0);
    if (active) {
      const pct = state.totalDuration > 0 ? Math.min(1, state.localRemaining / state.totalDuration) : 0;
      els.ringProgress.style.strokeDashoffset = String(RING_CIRCUMFERENCE * (1 - pct));
      const hms = fmtHMS(state.localRemaining);
      els.countdownDisplay.textContent = hms;
      els.sidebarTimer.textContent = hms;
      els.eyeClock.textContent = hms;
      els.timerStateBadge.textContent = "ACTIVE";
      els.timerStateBadge.classList.add("badge-accent");
      const label = `هيتنفذ: ${state.activeTimer.action_ar}`;
      els.timerHeading.textContent = label;
      els.eyeActionLabel.textContent = label;
      const targetStr = (state.activeTimer.target_at || "").slice(11, 19) || "--:--:--";
      els.targetTimeText.textContent = targetStr;
      els.eyeTarget.textContent = `موعد التنفيذ: ${targetStr}`;
      els.countdownSub.textContent = state.activeTimer.force ? "إغلاق إجباري (/f)" : "تنفيذ آمن";
      els.abortBtn.classList.remove("hidden");
      els.eyeAbortBtn.classList.remove("hidden");
      els.quickExtendBar.classList.remove("hidden");
    } else {
      els.ringProgress.style.strokeDashoffset = String(RING_CIRCUMFERENCE);
      els.countdownDisplay.textContent = "00:00:00";
      els.sidebarTimer.textContent = "00:00:00";
      els.eyeClock.textContent = new Date().toLocaleTimeString("en-GB", { hour12: false });
      els.timerStateBadge.textContent = "STANDBY";
      els.timerStateBadge.classList.remove("badge-accent");
      els.timerHeading.textContent = "مفيش مؤقت شغّال دلوقتي";
      els.eyeActionLabel.textContent = "الوضع الليلي — مفيش مؤقت شغّال";
      els.targetTimeText.textContent = "--:--:--";
      els.eyeTarget.textContent = state.awakeMode ? "وضع اليقظة شغّال" : "في وضع الاستعداد";
      els.countdownSub.textContent = state.awakeMode ? "وضع اليقظة شغّال" : "اختار خطوة واحدة عشان نبدأ";
      els.abortBtn.classList.add("hidden");
      els.eyeAbortBtn.classList.add("hidden");
      els.quickExtendBar.classList.add("hidden");
    }
  }

  // =========================================================================
  // Sparklines & Telemetry Rendering (Overview + Monitor)
  // =========================================================================

  function buildSparkPath(series, width = 360, height = 84) {
    if (!series || !series.length) return "";
    const pts = series.length === 1 ? [series[0], series[0]] : series;
    const step = width / (pts.length - 1);
    const coords = pts.map((val, idx) => {
      const clamped = Math.max(0, Math.min(100, Number(val) || 0));
      const x = (idx * step).toFixed(1);
      const y = (height - 5 - (clamped / 100) * (height - 10)).toFixed(1);
      return `${x},${y}`;
    });
    return `M ${coords.join(" L ")}`;
  }

  function applyTelemetry(t) {
    if (!t) return;
    els.sidebarHost.textContent = t.hostname || "PC";
    els.hdrCpu.textContent = `${t.cpu_percent ?? 0}%`;
    els.hdrRam.textContent = `${t.ram_percent ?? 0}%`;
    if (t.battery_percent !== null && t.battery_percent !== undefined) {
      els.hdrBatteryPill.classList.remove("hidden");
      els.hdrBattery.textContent = `${t.battery_percent}%`;
    } else {
      els.hdrBatteryPill.classList.add("hidden");
    }

    els.overviewCpuVal.textContent = `${t.cpu_percent ?? 0}%`;
    els.overviewRamVal.textContent = `${t.ram_percent ?? 0}%`;
    els.overviewUptimeVal.textContent = fmtHMS(t.uptime_seconds || 0);
    els.overviewIdleVal.textContent = String(t.idle_seconds ?? 0);

    const serverCpuHist = Array.isArray(t.cpu_history) ? t.cpu_history.slice(-40) : [];
    const serverCpuKey = serverCpuHist.join(",");
    if (state.telemetryWsConnected && serverCpuHist.length > 0) {
      state.cpuSeries = serverCpuHist;
      state.lastServerCpuHist = serverCpuKey;
    } else if (!state.telemetryWsConnected) {
      if (serverCpuHist.length > 0 && serverCpuKey !== state.lastServerCpuHist) {
        state.cpuSeries = serverCpuHist;
        state.lastServerCpuHist = serverCpuKey;
      } else if (typeof t.cpu_percent === "number") {
        state.cpuSeries.push(t.cpu_percent);
        if (state.cpuSeries.length > 40) state.cpuSeries.shift();
      }
    }

    const serverRamHist = Array.isArray(t.ram_history) ? t.ram_history.slice(-40) : [];
    const serverRamKey = serverRamHist.join(",");
    if (state.telemetryWsConnected && serverRamHist.length > 0) {
      state.ramSeries = serverRamHist;
      state.lastServerRamHist = serverRamKey;
    } else if (!state.telemetryWsConnected) {
      if (serverRamHist.length > 0 && serverRamKey !== state.lastServerRamHist) {
        state.ramSeries = serverRamHist;
        state.lastServerRamHist = serverRamKey;
      } else if (typeof t.ram_percent === "number") {
        state.ramSeries.push(t.ram_percent);
        if (state.ramSeries.length > 40) state.ramSeries.shift();
      }
    }

    const cpuPath84 = buildSparkPath(state.cpuSeries, 360, 84);
    const ramPath84 = buildSparkPath(state.ramSeries, 360, 84);
    els.overviewCpuLine.setAttribute("d", cpuPath84);
    els.overviewRamLine.setAttribute("d", ramPath84);

    const cpuPath92 = buildSparkPath(state.cpuSeries, 360, 92);
    const ramPath92 = buildSparkPath(state.ramSeries, 360, 92);
    els.monCpuLine.setAttribute("d", cpuPath92);
    els.monRamLine.setAttribute("d", ramPath92);

    els.monCpuVal.textContent = `${t.cpu_percent ?? 0}%`;
    els.monRamVal.textContent = `${t.ram_percent ?? 0}%`;
    els.monRamGb.textContent = `${t.ram_used_gb ?? 0} / ${t.ram_total_gb ?? 0} GB`;
    els.monNetRx.textContent = `${t.net_rx_kbps ?? 0} Kbps`;
    els.monNetTx.textContent = `${t.net_tx_kbps ?? 0} Kbps`;

    if (t.stats) {
      els.monStatsSummary.textContent = `CPU ${t.stats.cpu_min}-${t.stats.cpu_peak}% (avg ${t.stats.cpu_avg}%) | RAM ${t.stats.ram_avg}%`;
    }

    if (Array.isArray(t.disks)) {
      if (!t.disks.length) {
        els.disksList.innerHTML = `<p class="card-sub">مفيش أقراص متاحة للعرض.</p>`;
      } else {
        els.disksList.innerHTML = t.disks
          .map(
            (d) => `
            <div class="disk-row">
              <div class="sidebar-status-row">
                <strong class="mono">${escapeHtml(d.mount || d.name)}</strong>
                <span class="mono">${d.free_gb} GB فاضي من ${d.total_gb} GB (${d.used_percent}%)</span>
              </div>
              <div class="disk-bar-track"><div class="disk-bar-fill" style="width:${Math.min(100, d.used_percent)}%"></div></div>
            </div>`
          )
          .join("");
      }
    }

    if (Array.isArray(t.top_processes)) {
      state.topProcesses = t.top_processes;
      if (!t.top_processes.length) {
        els.processesBody.innerHTML = `<tr><td colspan="5" class="card-sub">مفيش عمليات متاحة دلوقتي.</td></tr>`;
      } else {
        els.processesBody.innerHTML = t.top_processes
          .map(
            (p) => `
            <tr>
              <td class="mono">${escapeHtml(p.name)}</td>
              <td class="mono">${p.pid}</td>
              <td class="mono">${Number(p.cpu_percent).toFixed(1)}%</td>
              <td class="mono">${Number(p.memory_mb).toFixed(0)} MB</td>
              <td>
                ${
                  p.critical
                    ? `<span class="badge">محمي (نظام)</span>`
                    : `<button type="button" class="btn btn-danger-outline btn-compact kill-proc-btn" data-pid="${p.pid}" data-name="${escapeHtml(p.name)}">إنهاء</button>`
                }
              </td>
            </tr>`
          )
          .join("");

        els.processesBody.querySelectorAll(".kill-proc-btn").forEach((btn) => {
          btn.addEventListener("click", async () => {
            const pid = btn.dataset.pid;
            try {
              const res = await api(`/api/v1/processes/${encodeURIComponent(pid)}/kill`, {
                method: "POST",
                body: "{}",
              });
              showToast(`قفلنا العملية ${res.killed_name} (PID ${res.pid})`);
              const fresh = await api("/api/v1/telemetry");
              applyTelemetry(fresh);
            } catch (err) {
              showToast(err.message);
            }
          });
        });
      }
    }
  }

  // =========================================================================
  // View 2: Remote Binary Trackpad, Keyboard & Media
  // =========================================================================

  async function openAuthenticatedWs(wsPath) {
    const ticketData = await api("/api/v1/auth/ws-ticket", { method: "POST", body: "{}" });
    const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
    const url = `${proto}//${window.location.host}${wsPath}?ticket=${encodeURIComponent(ticketData.ticket)}`;
    return new WebSocket(url);
  }

  let inputWsConnecting = false;
  async function ensureInputWs() {
    if (!state.authorized || state.panicLocked) return;
    if (state.inputWs && (state.inputWs.readyState === WebSocket.OPEN || state.inputWs.readyState === WebSocket.CONNECTING)) {
      return;
    }
    if (inputWsConnecting) return;
    inputWsConnecting = true;
    try {
      const ws = await openAuthenticatedWs("/ws/input");
      ws.binaryType = "arraybuffer";
      ws.onclose = () => {
        if (state.inputWs === ws) state.inputWs = null;
      };
      ws.onerror = () => {
        if (state.inputWs === ws) state.inputWs = null;
      };
      state.inputWs = ws;
    } catch {
      // HTTP fallback remains active
    } finally {
      inputWsConnecting = false;
    }
  }

  function sendBinaryOrHttpInput(binaryFrame, fallbackJson) {
    if (state.inputWs && state.inputWs.readyState === WebSocket.OPEN) {
      state.inputWs.send(binaryFrame);
      return;
    }
    ensureInputWs();
    api("/api/v1/input", {
      method: "POST",
      body: JSON.stringify(fallbackJson),
    }).catch(() => {});
  }

  function encodeMoveFrame(dx, dy) {
    const buf = new ArrayBuffer(5);
    const view = new DataView(buf);
    view.setUint8(0, 0x01);
    view.setInt16(1, Math.max(-1200, Math.min(1200, dx)), true);
    view.setInt16(3, Math.max(-1200, Math.min(1200, dy)), true);
    return buf;
  }

  function encodeClickFrame(btnName) {
    const code = btnName === "right" ? 1 : btnName === "double" ? 2 : 0;
    return new Uint8Array([0x02, code]).buffer;
  }

  function encodeScrollFrame(delta) {
    const buf = new ArrayBuffer(3);
    const view = new DataView(buf);
    view.setUint8(0, 0x03);
    view.setInt16(1, Math.max(-1200, Math.min(1200, delta)), true);
    return buf;
  }

  function encodeUtf8Frame(opcode, str) {
    const bytes = new TextEncoder().encode(str);
    const out = new Uint8Array(1 + bytes.length);
    out[0] = opcode;
    out.set(bytes, 1);
    return out.buffer;
  }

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
      sendBinaryOrHttpInput(encodeMoveFrame(dx, dy), { kind: "move", dx, dy });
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
        setTimeout(flushMove, 20);
      }
    });

    function endDrag() {
      if (!dragging) return;
      dragging = false;
      els.trackpadDot.classList.add("hidden");
      if (movedTotal < 7 && performance.now() - downTime < 260) {
        sendBinaryOrHttpInput(encodeClickFrame("left"), { kind: "click", button: "left" });
      }
    }

    els.trackpadArea.addEventListener("pointerup", endDrag);
    els.trackpadArea.addEventListener("pointercancel", endDrag);

    els.trackpadArea.addEventListener("keydown", (e) => {
      const step = e.shiftKey ? 45 : 18;
      const map = { ArrowUp: [0, -step], ArrowDown: [0, step], ArrowLeft: [-step, 0], ArrowRight: [step, 0] };
      if (map[e.key]) {
        e.preventDefault();
        const [dx, dy] = map[e.key];
        sendBinaryOrHttpInput(encodeMoveFrame(dx, dy), { kind: "move", dx, dy });
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        sendBinaryOrHttpInput(encodeClickFrame("left"), { kind: "click", button: "left" });
      }
    });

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
      if (Math.abs(dy) >= 8) {
        lastSY = e.clientY;
        const delta = Math.round(-dy * 4);
        sendBinaryOrHttpInput(encodeScrollFrame(delta), { kind: "scroll", delta });
      }
    });
    els.scrollStrip.addEventListener("pointerup", () => {
      scrolling = false;
    });
  })();

  document.querySelectorAll("[data-mouse]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const button = btn.dataset.mouse;
      sendBinaryOrHttpInput(encodeClickFrame(button), { kind: "click", button });
    });
  });

  els.remoteTypeForm.addEventListener("submit", (e) => {
    e.preventDefault();
    const text = els.remoteTypeInput.value;
    if (!text) return;
    sendBinaryOrHttpInput(encodeUtf8Frame(0x05, text), { kind: "type", text });
    els.remoteTypeInput.value = "";
    showToast("اتكتب النص على الكمبيوتر");
  });

  document.querySelectorAll("[data-hotkey]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const key = btn.dataset.hotkey;
      sendBinaryOrHttpInput(encodeUtf8Frame(0x04, key), { kind: "hotkey", key });
    });
  });

  document.querySelectorAll("[data-remote]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      try {
        const res = await api("/api/v1/media", {
          method: "POST",
          body: JSON.stringify({ command: btn.dataset.remote }),
        });
        showToast(`اتنفّذ: ${res.label_ar}`);
      } catch (err) {
        showToast(`خطأ: ${err.message}`);
      }
    });
  });

  // =========================================================================
  // View 3: Stream Deck & Inline Visual Editor
  // =========================================================================

  async function runMacro(preset) {
    try {
      const res = await api("/api/v1/deck/run", {
        method: "POST",
        body: JSON.stringify({ preset }),
      });
      if (res.status) applyStatusPayload(res.status);
      showToast(res.message || "اتنفّذ الروتين");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  }

  document.querySelectorAll(".shortcut-card[data-macro]").forEach((card) => {
    card.addEventListener("click", () => runMacro(card.dataset.macro));
  });

  async function loadDeck() {
    if (!state.authorized) return;
    try {
      const cfg = await api("/api/v1/deck");
      state.deckConfig = cfg && Array.isArray(cfg.pages) ? cfg : { pages: [] };
      if (state.deckPageIndex >= state.deckConfig.pages.length) {
        state.deckPageIndex = 0;
      }
      renderDeck();
    } catch {
      // Handled by api()
    }
  }

  function renderDeck() {
    const pages = state.deckConfig.pages || [];
    els.deckPageTabs.innerHTML = pages
      .map(
        (p, idx) =>
          `<button type="button" class="seg-btn ${idx === state.deckPageIndex ? "active" : ""}" role="tab" aria-selected="${idx === state.deckPageIndex ? "true" : "false"}" data-deck-page="${idx}">${escapeHtml(p.title)}</button>`
      )
      .join("");

    els.deckPageTabs.querySelectorAll("[data-deck-page]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.deckPageIndex = parseInt(btn.dataset.deckPage, 10);
        renderDeck();
      });
    });

    const page = pages[state.deckPageIndex];
    if (!page || !page.buttons || !page.buttons.length) {
      els.deckGrid.innerHTML = `<div class="card" style="grid-column: 1 / -1;">${renderEmptyState(
        "لسه مفيش أزرار في الصفحة دي؟",
        "افتح «تعديل الأزرار» وضيف أول اختصار تحبه.",
        "default"
      )}</div>`;
    } else {
      els.deckGrid.innerHTML = page.buttons
        .map((btn) => {
          const tint = ["yellow", "blue", "teal", "neutral"].includes(btn.tint) ? btn.tint : "neutral";
          const subtitle = (btn.payload && btn.payload.subtitle) || `${btn.kind} // ${btn.action}`;
          return `
            <button type="button" class="deck-tile" data-run-button="${escapeHtml(btn.id)}">
              <div class="deck-tile-top">
                <span class="icon-box-40 tint-${tint}">${renderIconSvg(btn.icon)}</span>
                <span class="deck-tile-title">${escapeHtml(btn.label)}</span>
              </div>
              <span class="deck-tile-sub">${escapeHtml(subtitle)}</span>
            </button>
          `;
        })
        .join("");

      els.deckGrid.querySelectorAll("[data-run-button]").forEach((tile) => {
        tile.addEventListener("click", async () => {
          try {
            const res = await api("/api/v1/deck/run", {
              method: "POST",
              body: JSON.stringify({ button_id: tile.dataset.runButton }),
            });
            if (res.status) applyStatusPayload(res.status);
            showToast(res.message || "اتنفّذ الاختصار");
          } catch (err) {
            showToast(`خطأ: ${err.message}`);
          }
        });
      });
    }

    if (state.deckEditOpen) {
      renderDeckEditor();
    }
  }

  function renderDeckEditor() {
    const page = (state.deckConfig.pages || [])[state.deckPageIndex];
    if (!page) {
      els.deckEditorList.innerHTML = "";
      return;
    }

    const kindOptions = ["macro", "media", "hotkey", "power", "open_url"];
    const tintOptions = [
      { v: "yellow", l: "أصفر" },
      { v: "blue", l: "أزرق" },
      { v: "teal", l: "تركواز" },
      { v: "neutral", l: "محايد" },
    ];
    const iconOptions = Object.keys(LUCIDE_ICONS);

    els.deckEditorList.innerHTML = page.buttons
      .map(
        (b, idx) => `
        <div class="deck-editor-item" data-edit-idx="${idx}">
          <label class="field-label">
            <span>الاسم</span>
            <input type="text" class="text-input deck-f-label" value="${escapeHtml(b.label)}" />
          </label>
          <label class="field-label">
            <span>النوع</span>
            <select class="select-input deck-f-kind">
              ${kindOptions.map((k) => `<option value="${k}" ${b.kind === k ? "selected" : ""}>${k}</option>`).join("")}
            </select>
          </label>
          <label class="field-label">
            <span>الأمر / الرابط</span>
            <input type="text" class="text-input mono ltr deck-f-action" value="${escapeHtml(b.action)}" />
          </label>
          <label class="field-label">
            <span>اللون</span>
            <select class="select-input deck-f-tint">
              ${tintOptions.map((t) => `<option value="${t.v}" ${b.tint === t.v ? "selected" : ""}>${t.l}</option>`).join("")}
            </select>
          </label>
          <label class="field-label">
            <span>الأيقونة</span>
            <select class="select-input deck-f-icon">
              ${iconOptions.map((ic) => `<option value="${ic}" ${b.icon === ic ? "selected" : ""}>${ic}</option>`).join("")}
            </select>
          </label>
          <button type="button" class="btn btn-danger-outline deck-del-btn" data-del-idx="${idx}">حذف</button>
        </div>`
      )
      .join("");

    els.deckEditorList.querySelectorAll(".deck-del-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const idx = parseInt(btn.dataset.delIdx, 10);
        page.buttons.splice(idx, 1);
        renderDeck();
      });
    });
  }

  els.deckToggleEditBtn.addEventListener("click", () => {
    state.deckEditOpen = !state.deckEditOpen;
    els.deckEditorPanel.classList.toggle("hidden", !state.deckEditOpen);
    els.deckToggleEditBtn.textContent = state.deckEditOpen ? "إغلاق المحرر" : "تعديل الأزرار";
    if (state.deckEditOpen) renderDeckEditor();
  });

  els.deckAddBtn.addEventListener("click", () => {
    const page = (state.deckConfig.pages || [])[state.deckPageIndex];
    if (!page) return;
    page.buttons.push({
      id: `btn_${Date.now()}`,
      label: "زر جديد",
      icon: "zap",
      tint: "yellow",
      kind: "media",
      action: "ping_sound",
      payload: {},
    });
    renderDeck();
  });

  els.deckSaveBtn.addEventListener("click", async () => {
    const page = (state.deckConfig.pages || [])[state.deckPageIndex];
    if (page) {
      els.deckEditorList.querySelectorAll(".deck-editor-item").forEach((row, idx) => {
        if (!page.buttons[idx]) return;
        page.buttons[idx].label = row.querySelector(".deck-f-label").value.trim() || "زر";
        page.buttons[idx].kind = row.querySelector(".deck-f-kind").value;
        page.buttons[idx].action = row.querySelector(".deck-f-action").value.trim() || "ping_sound";
        page.buttons[idx].tint = row.querySelector(".deck-f-tint").value;
        page.buttons[idx].icon = row.querySelector(".deck-f-icon").value;
      });
    }
    try {
      const saved = await api("/api/v1/deck", {
        method: "PUT",
        body: JSON.stringify(state.deckConfig),
      });
      state.deckConfig = saved;
      renderDeck();
      showToast("اتحفظت لوحة الاختصارات بنجاح");
    } catch (err) {
      showToast(`خطأ في الحفظ: ${err.message}`);
    }
  });

  // =========================================================================
  // View 4: Continuity (Clipboard, URL Launcher, Markdown Scratchpad)
  // =========================================================================

  els.pullClipboardBtn.addEventListener("click", async () => {
    try {
      const res = await api("/api/v1/clipboard");
      els.clipboardText.value = res.text || "";
      showToast("سحبنا نص الحافظة من الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.pushClipboardBtn.addEventListener("click", async () => {
    try {
      await api("/api/v1/clipboard", {
        method: "POST",
        body: JSON.stringify({ text: els.clipboardText.value }),
      });
      showToast("اتنسخ النص لحافظة الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.openUrlForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const url = els.openUrlInput.value.trim();
    if (!url) return;
    try {
      await api("/api/v1/open-url", {
        method: "POST",
        body: JSON.stringify({ url }),
      });
      els.openUrlInput.value = "";
      showToast("فتحنا الرابط على شاشة الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  function renderSafeMarkdown(mdText) {
    const lines = escapeHtml(mdText).split(/\r?\n/);
    return lines
      .map((line) => {
        if (line.startsWith("### ")) return `<h3>${line.slice(4)}</h3>`;
        if (line.startsWith("## ")) return `<h2>${line.slice(3)}</h2>`;
        if (line.startsWith("# ")) return `<h1>${line.slice(2)}</h1>`;
        let formatted = line
          .replace(/`([^`]+)`/g, "<code>$1</code>")
          .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
          .replace(/(https?:\/\/[^\s<]+)/g, '<a href="$1" target="_blank" rel="noopener" class="ltr">$1</a>');
        if (formatted.startsWith("- ")) {
          formatted = `• ${formatted.slice(2)}`;
        }
        return `<div>${formatted || "<br/>"}</div>`;
      })
      .join("");
  }

  async function loadScratchpad() {
    if (!state.authorized) return;
    try {
      const data = await api("/api/v1/scratchpad");
      state.scratchpadContent = data.content || "";
      els.scratchpadInput.value = state.scratchpadContent;
      els.scratchpadMeta.textContent = data.updated_at
        ? `آخر حفظ: ${data.updated_at.slice(0, 19).replace("T", " ")} (${data.bytes} بايت)`
        : "مفيش ملاحظات محفوظة لسه";
      if (!els.scratchpadPreview.classList.contains("hidden")) {
        updateScratchpadPreview();
      }
    } catch {
      // Handled by api()
    }
  }

  function updateScratchpadPreview() {
    const text = els.scratchpadInput.value.trim();
    if (!text) {
      els.scratchpadEmptyHint.innerHTML = renderEmptyState(
        "المفكرة فاضية لسه؟",
        "اكتب أول ملاحظة أو لينك مهم ودوس «احفظ المفكرة».",
        "notes"
      );
      els.scratchpadEmptyHint.classList.remove("hidden");
      els.scratchpadPreview.classList.add("hidden");
    } else {
      els.scratchpadEmptyHint.classList.add("hidden");
      els.scratchpadPreview.innerHTML = renderSafeMarkdown(els.scratchpadInput.value);
      els.scratchpadPreview.classList.remove("hidden");
    }
  }

  els.scratchEditTab.addEventListener("click", () => {
    els.scratchEditTab.classList.add("active");
    els.scratchPreviewTab.classList.remove("active");
    els.scratchpadEmptyHint.classList.add("hidden");
    els.scratchpadPreview.classList.add("hidden");
    els.scratchpadInput.classList.remove("hidden");
  });

  els.scratchPreviewTab.addEventListener("click", () => {
    els.scratchPreviewTab.classList.add("active");
    els.scratchEditTab.classList.remove("active");
    els.scratchpadInput.classList.add("hidden");
    updateScratchpadPreview();
  });

  els.scratchpadSaveBtn.addEventListener("click", async () => {
    try {
      const saved = await api("/api/v1/scratchpad", {
        method: "PUT",
        body: JSON.stringify({ content: els.scratchpadInput.value }),
      });
      state.scratchpadContent = saved.content;
      els.scratchpadMeta.textContent = `اتحفظت (${saved.bytes} بايت)`;
      showToast("اتحفظت المفكرة على الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.scratchpadReloadBtn.addEventListener("click", loadScratchpad);

  // =========================================================================
  // View 5: Pomodoro & Heatmap
  // =========================================================================

  function renderPomodoro(pomo) {
    if (!pomo) return;
    state.pomodoro = pomo;
    const isBreak = pomo.phase === "break";
    els.pomoPhaseBadge.textContent = isBreak ? "وقت راحة" : "جلسة تركيز";
    els.pomoTodayCount.textContent = String(pomo.completed_sessions_today || 0);
    els.pomoClock.textContent = fmtMS(pomo.remaining_seconds);
    els.pomoPhaseSub.textContent = pomo.active
      ? isBreak
        ? "استريح شوية"
        : "ركز في شغلك"
      : "واقف مؤقتاً";
    els.pomoToggleBtn.textContent = pomo.active ? "وقّف مؤقتاً" : "ابدأ التركيز";

    const totalSecs = (isBreak ? pomo.break_minutes : pomo.focus_minutes) * 60 || 1;
    const pct = Math.min(1, Math.max(0, pomo.remaining_seconds / totalSecs));
    els.pomoRing.style.strokeDashoffset = String(RING_CIRCUMFERENCE * (1 - pct));

    if (document.activeElement !== els.pomoFocusInput) {
      els.pomoFocusInput.value = pomo.focus_minutes;
    }
    if (document.activeElement !== els.pomoBreakInput) {
      els.pomoBreakInput.value = pomo.break_minutes;
    }

    if (Array.isArray(pomo.heatmap)) {
      els.pomoHeatmap.innerHTML = pomo.heatmap
        .map((d) => {
          const lvl = d.sessions >= 4 ? "lvl-3" : d.sessions >= 2 ? "lvl-2" : d.sessions >= 1 ? "lvl-1" : "";
          return `<div class="heatmap-cell ${lvl}" title="${escapeHtml(d.date)}">
            <div class="mono">${escapeHtml(d.date.slice(5))}</div>
            <strong class="mono">${d.sessions}</strong>
          </div>`;
        })
        .join("");
    }
  }

  async function controlPomodoro(action) {
    try {
      const pomo = await api("/api/v1/pomodoro", {
        method: "POST",
        body: JSON.stringify({
          action,
          focus_minutes: parseInt(els.pomoFocusInput.value || "25", 10),
          break_minutes: parseInt(els.pomoBreakInput.value || "5", 10),
        }),
      });
      renderPomodoro(pomo);
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  }

  els.pomoToggleBtn.addEventListener("click", () => {
    const active = state.pomodoro && state.pomodoro.active;
    controlPomodoro(active ? "pause" : "start");
  });
  els.pomoSkipBtn.addEventListener("click", () => controlPomodoro("skip"));
  els.pomoResetBtn.addEventListener("click", () => controlPomodoro("reset"));

  // =========================================================================
  // View 6: Reports, QR Pairing, Devices & History
  // =========================================================================

  async function refreshPairingInfo(rotate = false) {
    if (!state.isLocalConsole || !state.authorized || state.panicLocked) return;
    try {
      const data = await api("/api/v1/auth/pairing-code", {
        method: rotate ? "POST" : "GET",
        ...(rotate ? { body: "{}" } : {}),
      });
      els.pairCodeText.textContent = data.code || "------";
      els.pairCountdown.textContent = `${data.expires_in_secs ?? 60}s`;
      state.pairingExpiresIn = Number(data.expires_in_secs ?? 60);
      const sig = `${data.code}|${state.lanEnabled}`;
      if (sig !== state.lastQrSig) {
        state.lastQrSig = sig;
        els.qrImage.src = `/api/v1/auth/qr.svg?t=${Date.now()}`;
      }
    } catch {
      // Handled gracefully
    }
  }

  async function refreshDevicesList() {
    if (!state.isLocalConsole || !state.authorized || state.panicLocked) return;
    try {
      const data = await api("/api/v1/auth/devices");
      renderDevicesList(data.devices || []);
    } catch {
      // Ignore
    }
  }

  function renderDevicesList(devices) {
    els.trustedCount.textContent = String(devices.length);
    if (!devices.length) {
      els.devicesList.innerHTML = renderEmptyState(
        "لسه مفيش أجهزة مربوطة؟",
        "امسح كود الـ QR بكاميرا التابلت أو الموبايل عشان تربط أول جهاز.",
        "devices"
      );
      return;
    }

    els.devicesList.innerHTML = devices
      .map(
        (d) => `
        <div class="device-row">
          <div>
            <strong>${escapeHtml(d.label)}</strong>
            <div class="card-sub mono">آخر ظهور: ${escapeHtml((d.last_seen_at || d.created_at || "").slice(0, 16).replace("T", " "))}</div>
          </div>
          <button type="button" class="btn btn-danger-outline btn-compact revoke-one-btn" data-dev-id="${escapeHtml(d.id)}">فصل</button>
        </div>`
      )
      .join("");

    els.devicesList.querySelectorAll(".revoke-one-btn").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          const res = await api(`/api/v1/auth/devices/${encodeURIComponent(btn.dataset.devId)}/revoke`, {
            method: "POST",
            body: "{}",
          });
          renderDevicesList(res.devices || []);
          showToast("فصلنا الجهاز بنجاح");
        } catch (err) {
          showToast(`خطأ: ${err.message}`);
        }
      });
    });
  }

  function renderHistory(history) {
    if (!Array.isArray(history) || !history.length) {
      els.historyContainer.innerHTML = renderEmptyState(
        "السجل فاضي دلوقتي؟",
        "أول ما تشغّل مؤقت أو روتين، كل العمليات هتتسجل هنا تلقائي.",
        "default"
      );
      return;
    }

    const evLabels = {
      scheduled: "مجدول",
      cancelled: "ملغي",
      executed: "اتنفذ",
      external_abort: "إلغاء خارجي",
      smart_guard: "حارس ذكي",
      awake: "يقظة",
    };

    els.historyContainer.innerHTML = `
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>الوقت</th>
              <th>الإجراء</th>
              <th>الحالة</th>
              <th>الملاحظة</th>
            </tr>
          </thead>
          <tbody>
            ${history
              .slice(0, 12)
              .map(
                (row) => `
              <tr>
                <td class="mono">${escapeHtml((row.timestamp || "").slice(11, 19))}</td>
                <td><strong>${escapeHtml(row.action_ar || row.action || "")}</strong></td>
                <td><span class="badge">${escapeHtml(evLabels[row.event] || row.event || "")}</span></td>
                <td>${escapeHtml(row.note || "")}</td>
              </tr>`
              )
              .join("")}
          </tbody>
        </table>
      </div>
    `;
  }

  els.rotatePairingBtn.addEventListener("click", async () => {
    await refreshPairingInfo(true);
    showToast("اتجدد رمز الإقران والـ QR لمدة 60 ثانية");
  });

  els.copyLanUrlBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.lanUrlText.textContent);
      showToast("اتنسخ رابط الشبكة");
    } catch {
      showToast("مقدرناش ننسخ تلقائي");
    }
  });

  els.copyPairCodeBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.pairCodeText.textContent);
      showToast("اتنسخ رمز الإقران");
    } catch {
      showToast("مقدرناش ننسخ تلقائي");
    }
  });

  els.lanToggle.addEventListener("change", async () => {
    try {
      const res = await api("/api/v1/settings/lan", {
        method: "POST",
        body: JSON.stringify({ enabled: els.lanToggle.checked }),
      });
      if (res.lan) applyLanSummary(res.lan);
      state.lastQrSig = "";
      refreshPairingInfo(false);
      showToast(els.lanToggle.checked ? "الشبكة المحلية (LAN) اتفعلت" : "قفلنا الشبكة المحلية — وضع USB بس");
    } catch (err) {
      els.lanToggle.checked = !els.lanToggle.checked;
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.autostartToggle.addEventListener("change", async () => {
    try {
      const res = await api("/api/v1/settings/autostart", {
        method: "POST",
        body: JSON.stringify({ enabled: els.autostartToggle.checked }),
      });
      if (res.lan) applyLanSummary(res.lan);
      showToast(res.autostart ? "جِسر هيشتغل تلقائي مع Windows" : "وقفنا التشغيل التلقائي");
    } catch (err) {
      els.autostartToggle.checked = !els.autostartToggle.checked;
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.revokeAllBtn.addEventListener("click", async () => {
    try {
      const res = await api("/api/v1/auth/devices/revoke-all", { method: "POST", body: "{}" });
      renderDevicesList(res.devices || []);
      showToast("فصلنا كل الأجهزة الموثوقة");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.panicLockBtn.addEventListener("click", async () => {
    try {
      await api("/api/v1/auth/panic-lock", { method: "POST", body: "{}" });
      state.panicLocked = true;
      showPanicOverlay();
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.panicUnlockBtn.addEventListener("click", async () => {
    try {
      await api("/api/v1/auth/panic-unlock", { method: "POST", body: "{}" });
      state.panicLocked = false;
      els.panicOverlay.classList.add("hidden");
      showToast("اتفتح القفل الطارئ بنجاح");
      await fetchStatus();
      connectTelemetryWs();
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.panicRetryBtn.addEventListener("click", async () => {
    await bootstrapStatus();
  });

  els.downloadPdfBtn.addEventListener("click", () => downloadPdfReport(false));
  els.downloadAiPdfBtn.addEventListener("click", () => downloadPdfReport(true));

  async function downloadPdfReport(withAi) {
    const btn = withAi ? els.downloadAiPdfBtn : els.downloadPdfBtn;
    btn.disabled = true;
    showToast(withAi ? "بنجهزلك تقرير PDF بتحليل ذكي..." : "بنجهزلك تقرير PDF...");
    try {
      const endpoint = withAi ? "/api/v1/reports/pdf?ai=1" : "/api/v1/reports/pdf";
      const res = await fetch(endpoint, { credentials: "same-origin" });
      if (!res.ok) throw new Error("فشل تحميل التقرير");
      const blob = await res.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = withAi ? "jisr-health-report-ai.pdf" : "jisr-health-report.pdf";
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      showToast("التقرير نزل بنجاح");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    } finally {
      btn.disabled = false;
    }
  }

  // =========================================================================
  // Wave 2: Dual-Engine JisrAudioPlayer (AudioWorklet + Adaptive Fallback)
  // =========================================================================

  class JisrAudioPlayer {
    constructor() {
      this.ctx = null;
      this.gainNode = null;
      this.workletNode = null;
      this.workletLoaded = false;
      this.ws = null;
      this.playing = false;
      this.engine = "idle";
      this.sampleRate = 48000;
      this.channels = 2;
      this.gain = 1.0;
      this.nextPlayTime = 0;
      this.targetLeadSec = 0.035;
      this.maxDriftSec = 0.12;
      this.updateSecureNotice();
    }

    updateSecureNotice() {
      const insecure = !window.isSecureContext;
      if (els.audioInsecureNotice) {
        els.audioInsecureNotice.classList.toggle("hidden", !insecure);
      }
    }

    // MUST be called synchronously inside user click handler BEFORE any await!
    ensureAudioContextSync() {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtx) {
        throw new Error("المتصفح مش بيدعم تشغيل الصوت Web Audio");
      }
      if (!this.ctx || this.ctx.state === "closed") {
        this.ctx = new AudioCtx({ latencyHint: "interactive" });
        this.gainNode = this.ctx.createGain();
        this.gainNode.gain.value = this.gain;
        this.gainNode.connect(this.ctx.destination);
        this.workletLoaded = false;
      }
      if (this.ctx.state === "suspended") {
        this.ctx.resume().catch(() => {});
      }
      return this.ctx;
    }

    setGainPercent(pct) {
      const clamped = Math.max(100, Math.min(150, Number(pct) || 100));
      this.gain = clamped / 100;
      if (this.gainNode && this.ctx) {
        this.gainNode.gain.setTargetAtTime(this.gain, this.ctx.currentTime, 0.015);
      }
      if (els.audioGainVal) {
        els.audioGainVal.textContent = `${clamped}%`;
      }
    }

    async startFromClick() {
      this.updateSecureNotice();
      const ctx = this.ensureAudioContextSync();
      const canWorklet = Boolean(
        window.isSecureContext && typeof AudioWorkletNode !== "undefined" && ctx.audioWorklet
      );

      this.playing = true;
      this.engine = canWorklet ? "worklet" : "fallback";
      this.nextPlayTime = 0;
      this.renderUi();

      try {
        if (canWorklet) {
          if (!this.workletLoaded) {
            await ctx.audioWorklet.addModule("/audio-worklet.js");
            this.workletLoaded = true;
          }
          if (!this.playing) return;
          if (this.workletNode) {
            this.workletNode.disconnect();
            this.workletNode = null;
          }
          this.workletNode = new AudioWorkletNode(ctx, "jisr-pcm-worklet", {
            numberOfInputs: 0,
            numberOfOutputs: 1,
            outputChannelCount: [2],
          });
          this.workletNode.port.onmessage = (ev) => {
            const msg = ev.data;
            if (msg && msg.type === "telemetry" && els.audioLatencyBadge) {
              els.audioLatencyBadge.textContent = `${msg.bufferedMs} ms`;
            }
          };
          this.workletNode.connect(this.gainNode);
        }

        await api("/api/v1/audio/status", {
          method: "POST",
          body: JSON.stringify({ enabled: true }),
        });

        if (!this.playing) return;
        const ws = await openAuthenticatedWs("/ws/audio");
        ws.binaryType = "arraybuffer";
        this.ws = ws;

        ws.onmessage = (ev) => {
          if (!this.playing) return;
          if (typeof ev.data === "string") {
            try {
              const msg = JSON.parse(ev.data);
              if (msg.type === "meta") {
                this.sampleRate = Number(msg.sample_rate) || 48000;
                this.channels = msg.channels === 1 ? 1 : 2;
                if (els.audioAutoDimToggle && typeof msg.auto_dim === "boolean") {
                  els.audioAutoDimToggle.checked = msg.auto_dim;
                }
                if (this.workletNode) {
                  this.workletNode.port.postMessage({
                    type: "meta",
                    sampleRate: this.sampleRate,
                    channels: this.channels,
                  });
                }
              } else if (msg.type === "error") {
                showToast(msg.message || "تعذر تشغيل بث الصوت");
                this.stop(false);
              }
            } catch {
              // Ignore malformed control frame
            }
            return;
          }

          if (ev.data instanceof ArrayBuffer) {
            if (this.engine === "worklet" && this.workletNode) {
              const buf = ev.data;
              this.workletNode.port.postMessage(
                {
                  type: "pcm",
                  buffer: buf,
                  channels: this.channels,
                  sampleRate: this.sampleRate,
                },
                [buf]
              );
            } else {
              this.scheduleFallbackPcm(ev.data);
            }
          }
        };

        ws.onclose = () => {
          if (this.ws === ws) {
            this.ws = null;
            if (this.playing) {
              this.stop(false);
            }
          }
        };

        ws.onerror = () => {
          if (this.playing) {
            showToast("انقطع بث الصوت المباشر");
            this.stop(false);
          }
        };
      } catch (err) {
        showToast(`تعذر تشغيل AudioRelay: ${err.message}`);
        this.stop(false);
      }
    }

    scheduleFallbackPcm(arrayBuffer) {
      if (!this.ctx || !this.gainNode) return;
      const int16 = new Int16Array(arrayBuffer);
      const channels = this.channels === 1 ? 1 : 2;
      const frames = Math.floor(int16.length / channels);
      if (frames <= 0) return;

      const audioBuf = this.ctx.createBuffer(channels, frames, this.sampleRate);
      const invScale = 1.0 / 32768.0;

      if (channels === 1) {
        const ch0 = audioBuf.getChannelData(0);
        for (let i = 0; i < frames; i++) {
          ch0[i] = int16[i] * invScale;
        }
      } else {
        const ch0 = audioBuf.getChannelData(0);
        const ch1 = audioBuf.getChannelData(1);
        for (let i = 0; i < frames; i++) {
          const base = i * 2;
          ch0[i] = int16[base] * invScale;
          ch1[i] = int16[base + 1] * invScale;
        }
      }

      const now = this.ctx.currentTime;
      if (this.nextPlayTime < now || this.nextPlayTime - now > this.maxDriftSec) {
        this.nextPlayTime = now + this.targetLeadSec;
      }

      const src = this.ctx.createBufferSource();
      src.buffer = audioBuf;
      src.connect(this.gainNode);
      src.start(this.nextPlayTime);
      this.nextPlayTime += audioBuf.duration;

      if (els.audioLatencyBadge) {
        const ms = Math.max(0, Math.round((this.nextPlayTime - now) * 1000));
        els.audioLatencyBadge.textContent = `${ms} ms`;
      }
    }

    async stop(notifyServer = true) {
      this.playing = false;
      this.nextPlayTime = 0;

      if (this.ws) {
        const ws = this.ws;
        this.ws = null;
        try {
          ws.close();
        } catch {
          // Ignore
        }
      }

      if (this.workletNode) {
        try {
          this.workletNode.port.postMessage({ type: "reset" });
          this.workletNode.disconnect();
        } catch {
          // Ignore
        }
        this.workletNode = null;
      }

      this.engine = "idle";
      this.renderUi();

      if (notifyServer && state.authorized && !state.panicLocked) {
        try {
          await api("/api/v1/audio/status", {
            method: "POST",
            body: JSON.stringify({ enabled: false }),
          });
        } catch {
          // Ignore transient close errors
        }
      }
    }

    renderUi() {
      if (els.audioRelayBtnText) {
        els.audioRelayBtnText.textContent = this.playing ? "إيقاف بث الصوت" : "تشغيل بث الصوت";
      }
      if (els.audioRelayToggleBtn) {
        els.audioRelayToggleBtn.classList.toggle("btn-danger-outline", this.playing);
        els.audioRelayToggleBtn.classList.toggle("btn-selected", !this.playing);
      }
      if (els.audioEngineBadge) {
        if (!this.playing) {
          els.audioEngineBadge.textContent = window.isSecureContext ? "WORKLET READY" : "COMPAT READY";
        } else {
          els.audioEngineBadge.textContent = this.engine === "worklet" ? "WORKLET" : "SCHEDULER";
        }
      }
      if (!this.playing && els.audioLatencyBadge) {
        els.audioLatencyBadge.textContent = "-- ms";
      }
    }
  }

  audioPlayer = new JisrAudioPlayer();

  async function refreshAudioStatus() {
    if (!state.authorized || state.panicLocked) return;
    try {
      const st = await api("/api/v1/audio/status");
      state.audioRelayEnabled = Boolean(st.enabled);
      if (els.audioAutoDimToggle) {
        els.audioAutoDimToggle.checked = Boolean(st.auto_dim);
      }
      audioPlayer.updateSecureNotice();
      audioPlayer.renderUi();
    } catch {
      // Ignore
    }
  }

  if (els.audioRelayToggleBtn) {
    els.audioRelayToggleBtn.addEventListener("click", () => {
      if (audioPlayer.playing) {
        audioPlayer.stop(true);
      } else {
        audioPlayer.startFromClick();
      }
    });
  }

  if (els.audioAutoDimToggle) {
    els.audioAutoDimToggle.addEventListener("change", async () => {
      try {
        const res = await api("/api/v1/audio/status", {
          method: "POST",
          body: JSON.stringify({ auto_dim: els.audioAutoDimToggle.checked }),
        });
        showToast(res.auto_dim ? "اتفعّل تخفيض سماعة الكمبيوتر لـ 1%" : "رجعنا صوت سماعة الكمبيوتر");
      } catch (err) {
        els.audioAutoDimToggle.checked = !els.audioAutoDimToggle.checked;
        showToast(`خطأ: ${err.message}`);
      }
    });
  }

  if (els.audioGainRange) {
    els.audioGainRange.addEventListener("input", () => {
      audioPlayer.setGainPercent(els.audioGainRange.value);
    });
  }

  // =========================================================================
  // Wave 2: Streaming File Cage (`Jisr_Drops` + `Jisr_Send` + `/ws/files`)
  // =========================================================================

  function formatBytes(bytes) {
    const b = Number(bytes) || 0;
    if (b < 1024) return `${b} B`;
    if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB`;
    if (b < 1024 * 1024 * 1024) return `${(b / (1024 * 1024)).toFixed(1)} MB`;
    return `${(b / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }

  function renderFilesSnapshot(snap) {
    if (!snap) return;
    const prev = state.filesSnapshot || {};
    state.filesSnapshot = {
      drops: Array.isArray(snap.drops) ? snap.drops : prev.drops || [],
      send: Array.isArray(snap.send) ? snap.send : prev.send || [],
      free_disk_gb: typeof snap.free_disk_gb === "number" ? snap.free_disk_gb : prev.free_disk_gb || 0,
      min_free_disk_gb: typeof snap.min_free_disk_gb === "number" ? snap.min_free_disk_gb : prev.min_free_disk_gb || 5,
      max_upload_mb: typeof snap.max_upload_mb === "number" ? snap.max_upload_mb : prev.max_upload_mb || 2048,
    };

    const cur = state.filesSnapshot;
    if (els.filesDiskMeta) {
      els.filesDiskMeta.textContent = `متاح: ${Number(cur.free_disk_gb).toFixed(1)} GB (حد ${cur.min_free_disk_gb} GB)`;
    }
    if (els.filesMaxMb) {
      els.filesMaxMb.textContent = String(cur.max_upload_mb);
    }
    if (els.filesDropsCount) {
      els.filesDropsCount.textContent = String(cur.drops.length);
    }
    if (els.filesSendCount) {
      els.filesSendCount.textContent = String(cur.send.length);
    }

    if (els.filesDropsList) {
      if (!cur.drops.length) {
        els.filesDropsList.innerHTML = renderEmptyState(
          "مفيش ملفات مرفوعة لسه؟",
          "اسحب أي ملف هنا أو اختاره من جهازك وهيوصل فوراً لمجلد Jisr_Drops.",
          "default"
        );
      } else {
        els.filesDropsList.innerHTML = cur.drops
          .map(
            (f) => `
            <div class="device-row">
              <div style="min-width: 0;">
                <strong class="mono">${escapeHtml(f.name)}</strong>
                <div class="card-sub mono">${escapeHtml(formatBytes(f.size_bytes))} • ${escapeHtml((f.modified_at || "").slice(0, 16).replace("T", " "))}</div>
              </div>
              <span class="badge">في Jisr_Drops</span>
            </div>`
          )
          .join("");
      }
    }

    if (els.filesSendList) {
      if (!cur.send.length) {
        els.filesSendList.innerHTML = renderEmptyState(
          "مفيش ملفات للتحميل دلوقتي؟",
          "حط أي ملف جوه مجلد Jisr_Send على سطح المكتب وهيظهر هنا بضغطة واحدة.",
          "devices"
        );
      } else {
        els.filesSendList.innerHTML = cur.send
          .map(
            (f) => `
            <div class="device-row">
              <div style="min-width: 0;">
                <strong class="mono">${escapeHtml(f.name)}</strong>
                <div class="card-sub mono">${escapeHtml(formatBytes(f.size_bytes))} • ${escapeHtml((f.modified_at || "").slice(0, 16).replace("T", " "))}</div>
              </div>
              <a href="/api/v1/files/download/${encodeURIComponent(f.name)}" download="${escapeHtml(f.name)}" class="btn btn-selected btn-compact">تحميل</a>
            </div>`
          )
          .join("");
      }
    }
  }

  async function refreshFilesList() {
    if (!state.authorized || state.panicLocked) return;
    try {
      const snap = await api("/api/v1/files");
      renderFilesSnapshot(snap);
    } catch {
      // Handled gracefully
    }
  }

  function uploadFileStream(file) {
    if (!file) return;
    if (!state.authorized || state.panicLocked) {
      showToast("سجّل دخول أو افتح القفل الأول قبل الرفع");
      return;
    }

    state.localUploadActive = true;
    els.fileUploadProgressWrap.classList.remove("hidden");
    els.fileUploadName.textContent = file.name;
    els.fileUploadStatus.textContent = "0%";
    els.fileUploadBarFill.style.width = "0%";

    const xhr = new XMLHttpRequest();
    xhr.open("POST", "/api/v1/files/upload");
    xhr.withCredentials = true;
    xhr.setRequestHeader("X-Jisr-Client", "1");
    xhr.setRequestHeader("X-File-Name", encodeURIComponent(file.name));

    xhr.upload.onprogress = (ev) => {
      if (ev.lengthComputable && ev.total > 0) {
        const pct = Math.min(100, Math.round((ev.loaded / ev.total) * 100));
        els.fileUploadStatus.textContent = `${pct}% (${formatBytes(ev.loaded)})`;
        els.fileUploadBarFill.style.width = `${pct}%`;
      } else {
        els.fileUploadStatus.textContent = formatBytes(ev.loaded);
      }
    };

    xhr.onload = () => {
      state.localUploadActive = false;
      let parsed = null;
      try {
        parsed = JSON.parse(xhr.responseText || "{}");
      } catch {
        parsed = null;
      }
      const payload = parsed && typeof parsed === "object" && "data" in parsed ? parsed.data : parsed;

      if (xhr.status === 401) {
        state.authorized = false;
        els.pairOverlay.classList.remove("hidden");
      } else if (xhr.status === 503 && payload && payload.code === "PANIC_LOCKED") {
        state.panicLocked = true;
        showPanicOverlay();
      }

      if (xhr.status >= 200 && xhr.status < 300 && (!parsed || parsed.ok !== false)) {
        els.fileUploadBarFill.style.width = "100%";
        els.fileUploadStatus.textContent = "100%";
        if (payload && payload.snapshot) {
          renderFilesSnapshot(payload.snapshot);
        } else {
          refreshFilesList();
        }
        showToast(`اترفع الملف (${file.name}) بنجاح`);
        setTimeout(() => {
          if (!state.localUploadActive) {
            els.fileUploadProgressWrap.classList.add("hidden");
          }
        }, 1600);
      } else {
        els.fileUploadProgressWrap.classList.add("hidden");
        showToast((payload && payload.message) || `فشل رفع الملف (HTTP ${xhr.status})`);
      }
    };

    xhr.onerror = () => {
      state.localUploadActive = false;
      els.fileUploadProgressWrap.classList.add("hidden");
      showToast("حصل خطأ في الشبكة أثناء رفع الملف");
    };

    xhr.send(file);
  }

  let filesWsReconnectTimer = null;
  async function connectFilesWs() {
    if (!state.authorized || state.panicLocked) return;
    if (state.filesWs && (state.filesWs.readyState === WebSocket.OPEN || state.filesWs.readyState === WebSocket.CONNECTING)) {
      return;
    }
    try {
      const ws = await openAuthenticatedWs("/ws/files");
      state.filesWs = ws;
      ws.onmessage = (ev) => {
        try {
          const msg = JSON.parse(ev.data);
          if (!msg || typeof msg !== "object") return;
          if (msg.type === "snapshot") {
            renderFilesSnapshot({ drops: msg.drops, send: msg.send });
          } else if (msg.type === "upload_progress" && !state.localUploadActive) {
            els.fileUploadProgressWrap.classList.remove("hidden");
            els.fileUploadName.textContent = msg.filename || "--";
            const pct = msg.total_bytes
              ? Math.min(100, Math.round((msg.bytes_written / msg.total_bytes) * 100))
              : 0;
            els.fileUploadStatus.textContent = msg.total_bytes ? `${pct}%` : formatBytes(msg.bytes_written);
            els.fileUploadBarFill.style.width = `${pct}%`;
          } else if (msg.type === "upload_complete") {
            if (!state.localUploadActive) {
              els.fileUploadProgressWrap.classList.add("hidden");
            }
            refreshFilesList();
          } else if (msg.type === "upload_aborted") {
            els.fileUploadProgressWrap.classList.add("hidden");
            if (msg.reason) showToast(msg.reason);
          } else if (msg.type === "refresh") {
            refreshFilesList();
          }
        } catch {
          // Ignore malformed event
        }
      };
      ws.onclose = () => {
        if (state.filesWs === ws) state.filesWs = null;
        clearTimeout(filesWsReconnectTimer);
        if (state.authorized && !state.panicLocked && state.view === "continuity") {
          filesWsReconnectTimer = setTimeout(connectFilesWs, 3000);
        }
      };
      ws.onerror = () => ws.close();
    } catch {
      // Ignore transient WS errors
    }
  }

  if (els.filesRefreshBtn) {
    els.filesRefreshBtn.addEventListener("click", refreshFilesList);
  }
  if (els.filePickBtn && els.filePickerInput) {
    els.filePickBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      els.filePickerInput.click();
    });
  }
  if (els.filePickerInput) {
    els.filePickerInput.addEventListener("change", () => {
      const file = els.filePickerInput.files && els.filePickerInput.files[0];
      if (file) uploadFileStream(file);
      els.filePickerInput.value = "";
    });
  }
  if (els.fileDropzone) {
    els.fileDropzone.addEventListener("click", () => {
      if (els.filePickerInput) els.filePickerInput.click();
    });
    els.fileDropzone.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        if (els.filePickerInput) els.filePickerInput.click();
      }
    });
    els.fileDropzone.addEventListener("dragover", (e) => {
      e.preventDefault();
      els.fileDropzone.classList.add("is-dragover");
    });
    els.fileDropzone.addEventListener("dragleave", () => {
      els.fileDropzone.classList.remove("is-dragover");
    });
    els.fileDropzone.addEventListener("drop", (e) => {
      e.preventDefault();
      els.fileDropzone.classList.remove("is-dragover");
      const file = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
      if (file) uploadFileStream(file);
    });
  }

  // =========================================================================
  // Wave 2: Net-Bridge Zero-Trust Proxy UI
  // =========================================================================

  function renderNetBridgeStatus(nb) {
    if (!nb) return;
    state.netBridgeStatus = nb;
    const enabled = Boolean(nb.enabled);
    if (els.netBridgeToggle) {
      els.netBridgeToggle.checked = enabled;
    }
    if (els.netBridgeToggleLabel) {
      els.netBridgeToggleLabel.textContent = enabled ? "Net-Bridge شغّال" : "Net-Bridge مقفول";
    }
    if (els.netBridgeStatusBadge) {
      els.netBridgeStatusBadge.textContent = enabled ? "ACTIVE" : "STOPPED";
      els.netBridgeStatusBadge.classList.toggle("badge-accent", enabled);
    }
    const bindMode = nb.bind_mode === "lan" ? "lan" : "loopback";
    if (els.netBridgeBindLoopback && els.netBridgeBindLan) {
      els.netBridgeBindLoopback.classList.toggle("active", bindMode === "loopback");
      els.netBridgeBindLan.classList.toggle("active", bindMode === "lan");
      els.netBridgeBindLan.disabled = !state.isLocalConsole;
    }
    if (els.netBridgePort) {
      els.netBridgePort.textContent = String(nb.proxy_port || 8766);
    }
    if (els.adbReverseCmd) {
      const p = nb.proxy_port || 8766;
      els.adbReverseCmd.textContent = `adb reverse tcp:${p} tcp:${p}`;
    }
    if (els.netBridgeTunnels) {
      els.netBridgeTunnels.textContent = `${nb.active_tunnels || 0} / ${nb.max_concurrent_tunnels || 64}`;
    }
    if (els.netBridgeRx) {
      els.netBridgeRx.textContent = `${Number(nb.rx_kbps || 0).toFixed(1)} Kbps`;
    }
    if (els.netBridgeTx) {
      els.netBridgeTx.textContent = `${Number(nb.tx_kbps || 0).toFixed(1)} Kbps`;
    }
    if (els.netBridgeCredsBox) {
      const showCreds = Boolean(enabled && nb.auth_required && nb.proxy_user && nb.proxy_pass);
      els.netBridgeCredsBox.classList.toggle("hidden", !showCreds);
      if (showCreds) {
        els.netBridgeUser.textContent = nb.proxy_user;
        els.netBridgePass.textContent = nb.proxy_pass;
      }
    }
  }

  async function refreshNetBridgeStatus() {
    if (!state.authorized || state.panicLocked) return;
    try {
      const nb = await api("/api/v1/net-bridge");
      renderNetBridgeStatus(nb);
    } catch {
      // Ignore
    }
  }

  async function updateNetBridgeConfig(body) {
    try {
      const nb = await api("/api/v1/net-bridge", {
        method: "POST",
        body: JSON.stringify(body),
      });
      renderNetBridgeStatus(nb);
      showToast(nb.enabled ? "تم تشغيل Net-Bridge بنجاح" : "تم إيقاف Net-Bridge");
    } catch (err) {
      refreshNetBridgeStatus();
      showToast(`خطأ: ${err.message}`);
    }
  }

  if (els.netBridgeToggle) {
    els.netBridgeToggle.addEventListener("change", () => {
      updateNetBridgeConfig({ enabled: els.netBridgeToggle.checked });
    });
  }
  if (els.netBridgeBindLoopback) {
    els.netBridgeBindLoopback.addEventListener("click", () => updateNetBridgeConfig({ bind_mode: "loopback" }));
  }
  if (els.netBridgeBindLan) {
    els.netBridgeBindLan.addEventListener("click", () => updateNetBridgeConfig({ bind_mode: "lan" }));
  }
  if (els.copyNbUserBtn) {
    els.copyNbUserBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(els.netBridgeUser.textContent);
        showToast("اتنسخ اسم المستخدم");
      } catch {
        showToast("مقدرناش ننسخ تلقائي");
      }
    });
  }
  if (els.copyNbPassBtn) {
    els.copyNbPassBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(els.netBridgePass.textContent);
        showToast("اتنسخت كلمة المرور المؤقتة");
      } catch {
        showToast("مقدرناش ننسخ تلقائي");
      }
    });
  }
  if (els.copyAdbCmdBtn) {
    els.copyAdbCmdBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(els.adbReverseCmd.textContent);
        showToast("اتنسخ أمر ADB");
      } catch {
        showToast("مقدرناش ننسخ تلقائي");
      }
    });
  }

  // =========================================================================
  // Wave 2: Zero-Knowledge AI Orchestrator + ar-EG Voice + confirm_nonce
  // =========================================================================

  function openAiConfirmModal(res) {
    state.pendingAiNonce = res.confirm_nonce;
    state.pendingAiExpiresIn = Math.max(1, Number(res.expires_in_secs || 30));
    els.aiConfirmSummary.textContent = res.action_summary_ar || "تأكيد تنفيذ الأمر";
    els.aiConfirmCountdown.textContent = `${state.pendingAiExpiresIn}s`;
    if (res.scrubbed_prompt) {
      els.aiConfirmScrubbed.textContent = res.scrubbed_prompt;
      els.aiConfirmMeta.classList.remove("hidden");
    } else {
      els.aiConfirmMeta.classList.add("hidden");
    }
    els.aiConfirmExecuteBtn.disabled = false;
    els.aiConfirmOverlay.classList.remove("hidden");
  }

  function closeAiConfirmModal() {
    state.pendingAiNonce = null;
    state.pendingAiExpiresIn = 0;
    els.aiConfirmOverlay.classList.add("hidden");
  }

  async function submitAiPrompt(rawPrompt) {
    const prompt = (rawPrompt || "").trim();
    if (!prompt) return;

    // 0ms offline slash commands work right here too if user types /...
    if (prompt.startsWith("/") && (await executeSlashCommand(prompt))) {
      els.aiPromptInput.value = "";
      return;
    }

    els.aiSendBtn.disabled = true;
    els.aiModeBadge.textContent = "جاري التحليل...";
    try {
      const res = await api("/api/v1/ai/command", {
        method: "POST",
        body: JSON.stringify({ prompt }),
      });

      els.aiReplyBox.classList.remove("hidden");
      els.aiReplyBadge.textContent = res.used_fallback ? "وضع أوفلاين آمن" : "BYOK AI";
      els.aiReplyText.textContent = res.reply_ar || res.action_summary_ar || "تمت معالجة الطلب";
      els.aiModeBadge.textContent = res.used_fallback ? "أوفلاين" : "BYOK AI";

      if (res.requires_confirmation && res.confirm_nonce) {
        openAiConfirmModal(res);
      } else {
        showToast(res.reply_ar || "اتنفّذ الأمر بنجاح");
        fetchStatus();
      }
    } catch (err) {
      els.aiModeBadge.textContent = "خطأ";
      showToast(`خطأ المساعد: ${err.message}`);
    } finally {
      els.aiSendBtn.disabled = false;
    }
  }

  if (els.aiCommandForm) {
    els.aiCommandForm.addEventListener("submit", (e) => {
      e.preventDefault();
      submitAiPrompt(els.aiPromptInput.value);
    });
  }

  if (els.aiConfirmCancelBtn) {
    els.aiConfirmCancelBtn.addEventListener("click", closeAiConfirmModal);
  }
  if (els.aiConfirmOverlay) {
    els.aiConfirmOverlay.addEventListener("click", (e) => {
      if (e.target === els.aiConfirmOverlay) closeAiConfirmModal();
    });
  }

  if (els.aiConfirmExecuteBtn) {
    els.aiConfirmExecuteBtn.addEventListener("click", async () => {
      const nonce = state.pendingAiNonce;
      if (!nonce) {
        closeAiConfirmModal();
        return;
      }
      els.aiConfirmExecuteBtn.disabled = true;
      try {
        const res = await api("/api/v1/ai/confirm", {
          method: "POST",
          body: JSON.stringify({ confirm_nonce: nonce }),
        });
        closeAiConfirmModal();
        els.aiReplyBox.classList.remove("hidden");
        els.aiReplyText.textContent = res.reply_ar || res.action_summary_ar || "تم التنفيذ";
        showToast(res.reply_ar || "تم تنفيذ الأمر بنجاح");
        fetchStatus();
      } catch (err) {
        closeAiConfirmModal();
        showToast(`تعذر التأكيد: ${err.message}`);
      } finally {
        els.aiConfirmExecuteBtn.disabled = false;
      }
    });
  }

  // Free Web Speech API (ar-EG)
  (() => {
    if (!els.aiMicBtn) return;
    const SpeechRec = window.SpeechRecognition || window.webkitSpeechRecognition;
    let recognition = null;
    let listening = false;

    els.aiMicBtn.addEventListener("click", () => {
      if (!SpeechRec) {
        showToast("المتصفح مش بيدعم الإملاء الصوتي — اكتب أمرك مباشرة");
        return;
      }
      if (listening && recognition) {
        recognition.stop();
        return;
      }
      recognition = new SpeechRec();
      recognition.lang = "ar-EG";
      recognition.interimResults = false;
      recognition.maxAlternatives = 1;

      recognition.onstart = () => {
        listening = true;
        els.aiMicBtn.classList.add("is-active");
        els.aiModeBadge.textContent = "بسمعك (ar-EG)...";
      };
      recognition.onresult = (ev) => {
        const transcript = ev.results && ev.results[0] && ev.results[0][0]
          ? ev.results[0][0].transcript
          : "";
        if (transcript) {
          els.aiPromptInput.value = transcript;
          submitAiPrompt(transcript);
        }
      };
      recognition.onerror = () => {
        showToast("مقدرتش ألقط الصوت، جرّب تاني أو اكتب الأمر");
      };
      recognition.onend = () => {
        listening = false;
        els.aiMicBtn.classList.remove("is-active");
        if (els.aiModeBadge.textContent === "بسمعك (ar-EG)...") {
          els.aiModeBadge.textContent = "جاهز";
        }
      };
      try {
        recognition.start();
      } catch {
        listening = false;
        els.aiMicBtn.classList.remove("is-active");
      }
    });
  })();

  // =========================================================================
  // Full Status Sync
  // =========================================================================

  function applyLanSummary(lan) {
    if (!lan) return;
    state.lanEnabled = Boolean(lan.enabled);
    els.lanToggle.checked = state.lanEnabled;
    els.lanToggle.disabled = !state.isLocalConsole;
    els.lanToggleLabel.textContent = state.lanEnabled
      ? "الشبكة المحلية شغّالة (LAN)"
      : "الشبكة المحلية مقفولة (وضع USB)";
    els.autostartToggle.checked = Boolean(lan.autostart);
    els.lanUrlText.textContent = lan.url || "http://127.0.0.1:8765";
    if (Array.isArray(lan.devices) && state.isLocalConsole) {
      renderDevicesList(lan.devices);
    } else if (typeof lan.trusted_devices === "number") {
      els.trustedCount.textContent = String(lan.trusted_devices);
    }
  }

  function applyStatusPayload(data) {
    if (!data) return;
    if (typeof data.is_local_console === "boolean") {
      state.isLocalConsole = data.is_local_console;
      els.localConsoleCard.classList.toggle("hidden", !state.isLocalConsole);
      els.remoteDeviceCard.classList.toggle("hidden", state.isLocalConsole);
      els.clientRolePill.classList.toggle("hidden", state.isLocalConsole);
    }

    if (typeof data.awake_mode === "boolean") {
      state.awakeMode = data.awake_mode;
      els.awakeQuickBtn.classList.toggle("btn-selected", state.awakeMode);
      els.awakeQuickBtn.setAttribute("aria-pressed", state.awakeMode ? "true" : "false");
      els.awakeQuickText.textContent = state.awakeMode ? "اليقظة: شغّالة" : "اليقظة: مقفولة";
    }

    if (data.telemetry) applyTelemetry(data.telemetry);
    if (data.pomodoro) renderPomodoro(data.pomodoro);
    if (data.lan) applyLanSummary(data.lan);
    if (data.history) {
      if (Array.isArray(data.history)) renderHistory(data.history);
    }
    if (data.runtime_flags) {
      state.audioRelayEnabled = Boolean(data.runtime_flags.audio_relay_enabled);
      state.nightMode = Boolean(data.runtime_flags.night_mode);
      if (els.netBridgeToggle && typeof data.runtime_flags.net_bridge_enabled === "boolean") {
        els.netBridgeToggle.checked = data.runtime_flags.net_bridge_enabled;
      }
    }

    if (data.smart_guard) {
      state.smartGuard = data.smart_guard;
      if (data.smart_guard.active) {
        els.smartGuardBanner.classList.remove("hidden");
        const sg = data.smart_guard;
        els.smartGuardHeading.textContent =
          sg.kind === "idle"
            ? `حارس الخمول شغّال — هينفذ (${sg.action_ar})`
            : `حارس هدوء المعالج (<${sg.threshold_percent}%) — هينفذ (${sg.action_ar})`;
        els.smartGuardDesc.textContent = `التقدم: ${sg.accumulated_seconds} / ${sg.target_seconds} ثانية`;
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
      els.externalDesc.textContent = `النوع: ${data.external_shutdown.shutdown_type} — الوقت: ${(data.external_shutdown.event_time || "").replace("T", " ")}`;
      els.externalBanner.classList.remove("hidden");
    } else {
      els.externalBanner.classList.add("hidden");
    }
  }

  async function fetchStatus() {
    if (!state.authorized || state.panicLocked) return;
    try {
      const data = await api("/api/v1/status");
      els.pairOverlay.classList.add("hidden");
      applyStatusPayload(data);
    } catch {
      // Handled by api()
    }
  }

  // =========================================================================
  // Live Telemetry WebSocket (`/ws/telemetry?ticket=...`)
  // =========================================================================

  let telemetryReconnectTimer = null;
  async function connectTelemetryWs() {
    if (!state.authorized || state.panicLocked) return;
    if (state.telemetryWs && (state.telemetryWs.readyState === WebSocket.OPEN || state.telemetryWs.readyState === WebSocket.CONNECTING)) {
      return;
    }
    try {
      const ws = await openAuthenticatedWs("/ws/telemetry");
      state.telemetryWs = ws;
      ws.onopen = () => {
        state.telemetryWsConnected = true;
        state.telemetryReconnectMs = 1200;
        els.wsStateBadge.textContent = "مباشر";
      };
      ws.onmessage = (ev) => {
        try {
          const snap = JSON.parse(ev.data);
          applyTelemetry(snap);
        } catch {
          // Ignore malformed frame
        }
      };
      ws.onclose = () => {
        state.telemetryWsConnected = false;
        if (state.telemetryWs === ws) state.telemetryWs = null;
        els.wsStateBadge.textContent = "احتياطي";
        clearTimeout(telemetryReconnectTimer);
        if (state.authorized && !state.panicLocked) {
          telemetryReconnectTimer = setTimeout(connectTelemetryWs, state.telemetryReconnectMs);
          state.telemetryReconnectMs = Math.min(10000, state.telemetryReconnectMs * 1.5);
        }
      };
      ws.onerror = () => {
        ws.close();
      };
    } catch {
      els.wsStateBadge.textContent = "احتياطي";
      clearTimeout(telemetryReconnectTimer);
      telemetryReconnectTimer = setTimeout(connectTelemetryWs, 4000);
    }
  }

  // =========================================================================
  // OLED Night Eye Mode & Ctrl+K Command Palette (with Slash Commands)
  // =========================================================================

  els.eyeModeBtn.addEventListener("click", () => {
    renderCountdown();
    els.eyeOverlay.classList.remove("hidden");
  });
  els.eyeCloseBtn.addEventListener("click", () => els.eyeOverlay.classList.add("hidden"));
  els.eyeScreenOffBtn.addEventListener("click", async () => {
    try {
      await api("/api/v1/media", { method: "POST", body: JSON.stringify({ command: "screen_off" }) });
      showToast("طفينا شاشة الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  const COMMANDS = [
    { label: "تركيز ويقظة (/focus [min])", tag: "/focus", run: () => runMacro("deep_focus") },
    { label: "الوضع الليلي الخافت (/night [on|off])", tag: "/night", run: () => els.eyeModeBtn.click() },
    { label: "كتم أو تعديل الصوت (/vol [up|down|mute])", tag: "/vol", run: () => api("/api/v1/media", { method: "POST", body: JSON.stringify({ command: "volume_mute" }) }).then((r) => showToast(r.label_ar)) },
    { label: "إيقاف التشغيل (/shutdown [secs|mins])", tag: "/shutdown", run: () => quickSchedule("shutdown", 900) },
    { label: "إلغاء أي مؤقت نشط (/cancel)", tag: "/cancel", run: triggerAbort },
    { label: "تنزيل تقرير PDF (/report)", tag: "/report", run: () => els.downloadPdfBtn.click() },
    { label: "فتح المفكرة السريعة (/note <text>)", tag: "/note", run: () => switchView("continuity") },
    { label: "نوم سينمائي (30د + شاشة)", tag: "روتين", run: () => runMacro("cinema_sleep") },
    { label: "حارس الرندر الليلي (<12%)", tag: "روتين", run: () => runMacro("night_render") },
    { label: "قفل الخصوصية الفوري", tag: "أمان", run: () => runMacro("instant_privacy") },
    { label: "تشغيل / إيقاف بث الصوت AudioRelay", tag: "صوت", run: () => { switchView("remote"); if (els.audioRelayToggleBtn) els.audioRelayToggleBtn.click(); } },
    { label: "تشغيل / إيقاف Net-Bridge Proxy", tag: "شبكة", run: () => { switchView("devices"); refreshNetBridgeStatus(); } },
    { label: "إدارة الملفات المشتركة", tag: "ملفات", run: () => switchView("continuity") },
    { label: "المساعد الذكي (AI Command)", tag: "AI", run: () => { switchView("overview"); if (els.aiPromptInput) els.aiPromptInput.focus(); } },
    { label: "فتح لوحة اللمس والوسائط", tag: "عرض", run: () => switchView("remote") },
    { label: "تبديل الوضع الداكن / الفاتح", tag: "مظهر", run: () => els.themeToggleBtn.click() },
  ];

  async function quickSchedule(action, seconds) {
    try {
      const status = await api("/api/v1/power/schedule", {
        method: "POST",
        body: JSON.stringify({ action, mode: "duration", seconds, force: false, comment: "أمر سريع", replace_existing: true }),
      });
      applyStatusPayload(status);
      showToast("اتفعّل المؤقت السريع");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  }

  async function executeSlashCommand(raw) {
    const trimmed = raw.trim();
    if (!trimmed.startsWith("/")) return false;
    const parts = trimmed.split(/\s+/);
    const cmd = parts[0].toLowerCase();
    const arg = parts.slice(1).join(" ").trim();

    if (cmd === "/focus") {
      const minsMatch = arg.match(/^\d+/);
      if (minsMatch) {
        const mins = Math.max(5, Math.min(90, parseInt(minsMatch[0], 10)));
        const pomo = await api("/api/v1/pomodoro", {
          method: "POST",
          body: JSON.stringify({ action: "start", focus_minutes: mins }),
        });
        renderPomodoro(pomo);
        const st = await api("/api/v1/power/awake", {
          method: "POST",
          body: JSON.stringify({ enabled: true }),
        });
        applyStatusPayload(st);
        showToast(`بدأنا جلسة تركيز (${mins} دقيقة) مع وضع اليقظة`);
      } else {
        await runMacro("deep_focus");
      }
      return true;
    }
    if (cmd === "/night") {
      const sub = arg.toLowerCase();
      if (sub === "off" || sub === "0") {
        els.eyeOverlay.classList.add("hidden");
        state.nightMode = false;
        showToast("قفلنا الوضع الليلي الخافت");
      } else if (sub === "on" || sub === "1") {
        renderCountdown();
        els.eyeOverlay.classList.remove("hidden");
        state.nightMode = true;
        api("/api/v1/media", { method: "POST", body: JSON.stringify({ command: "screen_off" }) }).catch(() => {});
        showToast("اتفعّل الوضع الليلي الخافت");
      } else {
        const willOpen = els.eyeOverlay.classList.contains("hidden");
        if (willOpen) renderCountdown();
        els.eyeOverlay.classList.toggle("hidden", !willOpen);
        state.nightMode = willOpen;
      }
      return true;
    }
    if (cmd === "/vol") {
      const sub = (arg || "mute").toLowerCase();
      const map = { up: "volume_up", down: "volume_down", mute: "volume_mute" };
      const res = await api("/api/v1/media", {
        method: "POST",
        body: JSON.stringify({ command: map[sub] || "volume_mute" }),
      });
      showToast(res.label_ar);
      return true;
    }
    if (cmd === "/shutdown") {
      let seconds = 900;
      if (arg) {
        const secMatch = arg.match(/^(\d+)\s*(s|sec|secs|ث)$/i);
        const minMatch = arg.match(/^(\d+)\s*(m|min|mins|د)?$/i);
        if (secMatch) {
          seconds = Math.max(0, Math.min(86400, parseInt(secMatch[1], 10)));
        } else if (minMatch) {
          seconds = Math.max(0, Math.min(86400, parseInt(minMatch[1], 10) * 60));
        }
      }
      await quickSchedule("shutdown", seconds);
      return true;
    }
    if (cmd === "/cancel") {
      await triggerAbort();
      return true;
    }
    if (cmd === "/report") {
      els.downloadPdfBtn.click();
      return true;
    }
    if (cmd === "/note") {
      switchView("continuity");
      if (arg) {
        await loadScratchpad();
        const nextContent = state.scratchpadContent ? `${state.scratchpadContent}\n- ${arg}` : `- ${arg}`;
        els.scratchpadInput.value = nextContent;
        await api("/api/v1/scratchpad", { method: "PUT", body: JSON.stringify({ content: nextContent }) });
        showToast("ضيفنا الملاحظة للمفكرة");
      }
      return true;
    }
    return false;
  }

  function fuzzyScore(query, target) {
    const q = query.trim().toLowerCase();
    if (!q) return 1;
    const t = String(target || "").toLowerCase();
    if (t.includes(q)) return 100 - t.indexOf(q);
    const tokens = q.split(/\s+/).filter(Boolean);
    if (tokens.length > 1 && tokens.every((tok) => t.includes(tok))) {
      return 60;
    }
    let qi = 0;
    for (let ti = 0; ti < t.length && qi < q.length; ti++) {
      if (t[ti] === q[qi]) qi++;
    }
    return qi === q.length ? 30 : 0;
  }

  function buildDynamicPaletteItems() {
    const items = [...COMMANDS];
    const pages = (state.deckConfig && state.deckConfig.pages) || [];
    pages.forEach((p) => {
      (p.buttons || []).forEach((b) => {
        items.push({
          label: `اختصار: ${b.label}`,
          tag: "Deck",
          run: () =>
            api("/api/v1/deck/run", {
              method: "POST",
              body: JSON.stringify({ button_id: b.id }),
            }).then((r) => {
              if (r.status) applyStatusPayload(r.status);
              showToast(r.message || "اتنفّذ الاختصار");
            }),
        });
      });
    });

    const sendFiles = (state.filesSnapshot && state.filesSnapshot.send) || [];
    sendFiles.forEach((f) => {
      items.push({
        label: `تحميل ملف: ${f.name} (${formatBytes(f.size_bytes)})`,
        tag: "ملف",
        run: () => {
          const a = document.createElement("a");
          a.href = `/api/v1/files/download/${encodeURIComponent(f.name)}`;
          a.download = f.name;
          document.body.appendChild(a);
          a.click();
          a.remove();
        },
      });
    });

    (state.topProcesses || []).forEach((p) => {
      items.push({
        label: `عملية: ${p.name} (PID ${p.pid} • ${Number(p.cpu_percent).toFixed(1)}%)`,
        tag: "عملية",
        run: () => switchView("monitor"),
      });
    });

    return items;
  }

  let currentPaletteItems = [];
  function renderCmdList(filter = "") {
    const allItems = buildDynamicPaletteItems();
    const scored = allItems
      .map((item) => ({
        item,
        score: Math.max(fuzzyScore(filter, item.label), fuzzyScore(filter, item.tag)),
      }))
      .filter((x) => !filter.trim() || x.score > 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, 18);

    currentPaletteItems = scored.map((x) => x.item);
    els.cmdList.innerHTML = currentPaletteItems
      .map(
        (c, idx) =>
          `<button type="button" role="option" class="cmd-item" data-cmd-idx="${idx}">
            <span>${escapeHtml(c.label)}</span>
            <span class="badge mono">${escapeHtml(c.tag)}</span>
          </button>`
      )
      .join("");

    els.cmdList.querySelectorAll(".cmd-item").forEach((btn) => {
      btn.addEventListener("click", () => {
        const item = currentPaletteItems[parseInt(btn.dataset.cmdIdx, 10)];
        els.cmdOverlay.classList.add("hidden");
        if (item) item.run();
      });
    });
  }

  function openCmdPalette() {
    els.cmdSearchInput.value = "";
    renderCmdList("");
    els.cmdOverlay.classList.remove("hidden");
    setTimeout(() => els.cmdSearchInput.focus(), 20);
  }

  els.openCmdBtn.addEventListener("click", openCmdPalette);
  els.cmdSearchInput.addEventListener("input", () => renderCmdList(els.cmdSearchInput.value));
  els.cmdSearchInput.addEventListener("keydown", async (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      const val = els.cmdSearchInput.value.trim();
      els.cmdOverlay.classList.add("hidden");
      if (await executeSlashCommand(val)) return;
      const first = els.cmdList.querySelector(".cmd-item");
      if (first) first.click();
    }
  });
  els.cmdOverlay.addEventListener("click", (e) => {
    if (e.target === els.cmdOverlay) els.cmdOverlay.classList.add("hidden");
  });

  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      openCmdPalette();
    } else if (e.key === "Escape") {
      els.cmdOverlay.classList.add("hidden");
      els.eyeOverlay.classList.add("hidden");
      closeAiConfirmModal();
    }
  });

  // =========================================================================
  // Pairing Form Submit
  // =========================================================================

  els.pairForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    els.pairError.classList.add("hidden");
    try {
      await api("/api/v1/auth/pair", {
        method: "POST",
        skipAuthModal: true,
        body: JSON.stringify({
          code: els.pairCodeInput.value.trim(),
          device_label: els.pairLabelInput.value.trim() || undefined,
          remember: els.pairRememberInput.checked,
        }),
      });
      els.pairCodeInput.value = "";
      els.pairOverlay.classList.add("hidden");
      showToast("اتربط الجهاز بنجاح");
      await bootstrapStatus();
    } catch (err) {
      els.pairError.textContent = err.message;
      els.pairError.classList.remove("hidden");
    }
  });

  // =========================================================================
  // 1-Second Local Tickers & Fallback Sync
  // =========================================================================

  setInterval(() => {
    if (state.activeTimer && state.activeTimer.active && state.localRemaining > 0) {
      state.localRemaining -= 1;
    }
    renderCountdown();

    if (state.pomodoro && state.pomodoro.active && state.pomodoro.remaining_seconds > 0) {
      state.pomodoro.remaining_seconds -= 1;
      els.pomoClock.textContent = fmtMS(state.pomodoro.remaining_seconds);
    }

    if (state.isLocalConsole && state.view === "devices" && state.pairingExpiresIn > 0) {
      state.pairingExpiresIn -= 1;
      els.pairCountdown.textContent = `${state.pairingExpiresIn}s`;
      if (state.pairingExpiresIn === 0) {
        refreshPairingInfo(false);
      }
    }

    if (state.pendingAiNonce && state.pendingAiExpiresIn > 0) {
      state.pendingAiExpiresIn -= 1;
      els.aiConfirmCountdown.textContent = `${state.pendingAiExpiresIn}s`;
      if (state.pendingAiExpiresIn === 0) {
        closeAiConfirmModal();
        showToast("انتهت صلاحية تأكيد الأمر (30 ثانية)");
      }
    }
  }, 1000);

  setInterval(() => {
    if (state.authorized && !state.panicLocked) {
      fetchStatus();
      if (state.view === "devices") refreshNetBridgeStatus();
    }
  }, 4000);

  // =========================================================================
  // Auth Bootstrap (`#console=`, `#pair=`, `?view=pair`)
  // =========================================================================

  async function bootstrapStatus() {
    try {
      const auth = await api("/api/v1/auth/status", { skipAuthModal: true });
      state.authorized = Boolean(auth.authorized);
      state.isLocalConsole = Boolean(auth.is_local_console);
      state.panicLocked = Boolean(auth.panic_locked);
      state.lanEnabled = Boolean(auth.lan_enabled);

      if (state.panicLocked) {
        showPanicOverlay();
        return;
      }
      els.panicOverlay.classList.add("hidden");

      if (!state.authorized) {
        els.pairOverlay.classList.remove("hidden");
        return;
      }
      els.pairOverlay.classList.add("hidden");

      await Promise.all([
        fetchStatus(),
        loadDeck(),
        loadScratchpad(),
        refreshFilesList(),
        refreshAudioStatus(),
        refreshNetBridgeStatus(),
      ]);
      refreshPreview();
      connectTelemetryWs();
      if (state.view === "continuity") {
        connectFilesWs();
      }
      if (state.isLocalConsole && state.view === "devices") {
        refreshPairingInfo(false);
        refreshDevicesList();
      }
    } catch (err) {
      showToast(`تعذر الاتصال بجِسر: ${err.message}`);
    }
  }

  async function initBoot() {
    const params = new URLSearchParams(window.location.search);
    const wantPairView = params.get("view") === "pair";
    const hash = window.location.hash || "";

    if (hash.startsWith("#console=") || hash.startsWith("#pair=") || wantPairView) {
      history.replaceState(null, "", window.location.pathname);
    }

    if (hash.startsWith("#console=")) {
      let token = "";
      try {
        token = decodeURIComponent(hash.slice(9)).trim();
      } catch (_) {
        token = "";
      }
      if (token) {
        try {
          await api("/api/v1/auth/console", {
            method: "POST",
            skipAuthModal: true,
            body: JSON.stringify({ console_token: token }),
          });
        } catch (err) {
          showToast(`تعذر توثيق وحدة التحكم: ${err.message}`);
        }
      }
    } else if (hash.startsWith("#pair=")) {
      let code = "";
      try {
        code = decodeURIComponent(hash.slice(6)).trim();
      } catch (_) {
        code = "";
      }
      if (code) {
        try {
          await api("/api/v1/auth/pair", {
            method: "POST",
            skipAuthModal: true,
            body: JSON.stringify({ code, remember: true }),
          });
          showToast("اتربط الجهاز تلقائي من كود الـ QR");
        } catch (err) {
          showToast(`تعذر الربط التلقائي: ${err.message}`);
        }
      }
    }

    switchView(wantPairView ? "devices" : "overview");
    await bootstrapStatus();
  }

  initBoot();
})();
