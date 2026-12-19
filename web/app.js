(() => {
  "use strict";

  const APP_VERSION = document.querySelector('meta[name="jisr-version"]').content;
  const WORKLET_URL = `/audio-worklet.js?v=${encodeURIComponent(APP_VERSION)}`;
  const RING_CIRCUMFERENCE = 2 * Math.PI * 92; // 578.05
  const VIEW_META = {
    ai: { title: "المساعد الذكي", subtitle: "الأوامر والمحادثة" },
    overview: {
      title: "النظرة العامة والطاقة",
      subtitle: "تحكم سريع في طاقة الكمبيوتر، المؤقت، ووضع اليقظة",
    },
    remote: {
      title: "الصوت واللمس",
      subtitle: "لوحة لمس مباشرة، كتابة عربي وإنجليزي، وتحكم في الصوت والشاشة",
    },
    deck: {
      title: "التحكم السريع",
      subtitle: "أزرار سريعة موزّعة على النوافذ والنظام والدراسة والميديا — فلترة فورية بضغطة",
    },
    continuity: {
      title: "الملفات والاستمرارية",
      subtitle: "مزامنة الحافظة، فتح الروابط، ومفكرة Markdown مشتركة",
    },
    monitor: {
      title: "النظام والتشخيص",
      subtitle: "أداء المعالج والذاكرة لحظة بلحظة، العمليات، ومؤقت البومودورو",
    },
    devices: {
      title: "الربط والأمان",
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
    monitor: '<rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/>',
    camera: '<path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"/><circle cx="12" cy="13" r="3"/>',
    "panel-right": '<rect x="3" y="3" width="18" height="18" rx="2"/><line x1="15" y1="3" x2="15" y2="21"/>',
    "panel-left": '<rect x="3" y="3" width="18" height="18" rx="2"/><line x1="9" y1="3" x2="9" y2="21"/>',
    "app-window": '<rect x="2" y="4" width="20" height="16" rx="2"/><path d="M10 4v4M2 8h20M6 4v4"/>',
    layers: '<polygon points="12 2 2 7 12 12 22 7 12 2"/><polyline points="2 17 12 22 22 17"/><polyline points="2 12 12 17 22 12"/>',
    "chevron-right": '<polyline points="9 18 15 12 9 6"/>',
    "chevron-left": '<polyline points="15 18 9 12 15 6"/>',
    activity: '<polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>',
    plus: '<line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/>',
    "rotate-ccw": '<polyline points="1 4 1 10 7 10"/><path d="M3.51 15a9 9 0 1 0 2.13-9.36L1 10"/>',
    maximize: '<path d="M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3M16 21h3a2 2 0 0 0 2-2v-3"/>',
    copy: '<rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
    clipboard: '<path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><rect x="8" y="2" width="8" height="4" rx="1"/>',
    undo: '<path d="M3 7v6h6"/><path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13"/>',
    search: '<circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>',
    "zoom-in": '<circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/><line x1="11" y1="8" x2="11" y2="14"/><line x1="8" y1="11" x2="14" y2="11"/>',
    "zoom-out": '<circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/><line x1="8" y1="11" x2="14" y2="11"/>',
  };

  const state = {
    view: "deck",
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
    deckCategory: "all",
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
    pendingAiChallenges: [],
    pendingPowerConfirm: null,
    pendingPowerExpiresIn: 0,
    clipboardWs: null,
    clipboardSnapshot: {
      items: [],
      privacy_paused: false,
      privacy_pause_remaining_secs: 0,
      blocked_secrets_count: 0,
    },
    voiceCursorLang: "ar-EG",
    readinessPort: 0,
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
    hdrMicLivePill: $("hdrMicLivePill"),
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
    executeNowBtn: $("executeNowBtn"),
    executeNowBtnText: $("executeNowBtnText"),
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
    exportTelemetryCsvBtn: $("exportTelemetryCsvBtn"),
    exportTelemetryJsonBtn: $("exportTelemetryJsonBtn"),
    aiCommandForm: $("aiCommandForm"),
    aiPromptInput: $("aiPromptInput"),
    aiMicBtn: $("aiMicBtn"),
    aiMicNotice: $("aiMicNotice"),
    aiSendBtn: $("aiSendBtn"),
    aiModeBadge: $("aiModeBadge"),
    aiReplyBox: $("aiReplyBox"),
    aiReplyBadge: $("aiReplyBadge"),
    aiReplyText: $("aiReplyText"),
    aiProvidersCard: $("aiProvidersCard"),
    aiProviderPresets: $("aiProviderPresets"),
    aiProviderList: $("aiProviderList"),
    aiProviderForm: $("aiProviderForm"),
    aiProviderId: $("aiProviderId"),
    aiProviderName: $("aiProviderName"),
    aiProviderEndpoint: $("aiProviderEndpoint"),
    aiProviderModel: $("aiProviderModel"),
    aiProviderKey: $("aiProviderKey"),
    aiProviderTestBtn: $("aiProviderTestBtn"),
    aiProviderNotice: $("aiProviderNotice"),
    aiProviderPrimary: $("aiProviderPrimary"),
    aiProviderFallback: $("aiProviderFallback"),
    aiProviderSelectionSave: $("aiProviderSelectionSave"),

    // Remote
    trackpadArea: $("trackpadArea"),
    trackpadDot: $("trackpadDot"),
    trackpadSens: $("trackpadSens"),
    scrollStrip: $("scrollStrip"),
    remoteTypeForm: $("remoteTypeForm"),
    remoteTypeInput: $("remoteTypeInput"),
    voiceLangArBtn: $("voiceLangArBtn"),
    voiceLangEnBtn: $("voiceLangEnBtn"),
    voiceCursorForm: $("voiceCursorForm"),
    voiceCursorMicBtn: $("voiceCursorMicBtn"),
    voiceCursorMicText: $("voiceCursorMicText"),
    voiceCursorInput: $("voiceCursorInput"),
    voiceCursorSendBtn: $("voiceCursorSendBtn"),
    voiceCursorBadge: $("voiceCursorBadge"),
    voiceSupportNotice: $("voiceSupportNotice"),
    voiceSupportText: $("voiceSupportText"),
    keyboardDictationInput: $("keyboardDictationInput"),
    keyboardDictationSendBtn: $("keyboardDictationSendBtn"),
    keyboardDictationClearBtn: $("keyboardDictationClearBtn"),
    keyboardDictationAutoToggle: $("keyboardDictationAutoToggle"),
    keyboardDictationStatus: $("keyboardDictationStatus"),
    audioRelayCard: $("audioRelayCard"),
    audioSinkEl: $("audioRelaySink"),
    audioBackgroundTip: $("audioBackgroundTip"),
    audioEngineBadge: $("audioEngineBadge"),
    audioLatencyBadge: $("audioLatencyBadge"),
    audioInsecureNotice: $("audioInsecureNotice"),
    audioDeviceSelect: $("audioDeviceSelect"),
    audioDevicesRefreshBtn: $("audioDevicesRefreshBtn"),
    audioRelayToggleBtn: $("audioRelayToggleBtn"),
    audioRelayBtnText: $("audioRelayBtnText"),
    audioAutoDimToggle: $("audioAutoDimToggle"),
    audioBitrateVal: $("audioBitrateVal"),
    audioWorkletBufVal: $("audioWorkletBufVal"),
    audioDroppedVal: $("audioDroppedVal"),
    audioVuPct: $("audioVuPct"),
    audioVuFill: $("audioVuFill"),
    audioGainRange: $("audioGainRange"),
    audioGainVal: $("audioGainVal"),

    micUplinkCard: $("micUplinkCard"),
    micLiveBadge: $("micLiveBadge"),
    micVirtualNotice: $("micVirtualNotice"),
    micInsecureNotice: $("micInsecureNotice"),
    micLoopGuardNotice: $("micLoopGuardNotice"),
    micLoopGuardText: $("micLoopGuardText"),
    micDeviceSelect: $("micDeviceSelect"),
    micRateSelect: $("micRateSelect"),
    micGainRange: $("micGainRange"),
    micGainVal: $("micGainVal"),
    micGateRange: $("micGateRange"),
    micGateVal: $("micGateVal"),
    micVuPct: $("micVuPct"),
    micVuFill: $("micVuFill"),
    micPttBtn: $("micPttBtn"),
    micLiveToggleBtn: $("micLiveToggleBtn"),
    micMuteBtn: $("micMuteBtn"),
    micSelfTestBtn: $("micSelfTestBtn"),
    micSelfTestResult: $("micSelfTestResult"),

    // Deck
    deckPageTabs: $("deckPageTabs"),
    deckCategoryFilters: $("deckCategoryFilters"),
    deckToggleEditBtn: $("deckToggleEditBtn"),
    deckGrid: $("deckGrid"),
    deckEditorPanel: $("deckEditorPanel"),
    deckEditorList: $("deckEditorList"),
    deckAddBtn: $("deckAddBtn"),
    deckSaveBtn: $("deckSaveBtn"),

    // Continuity
    clipWsBadge: $("clipWsBadge"),
    clipPrivacyToggle: $("clipPrivacyToggle"),
    clipPrivacyLabel: $("clipPrivacyLabel"),
    oneTapPushClipBtn: $("oneTapPushClipBtn"),
    clipboardText: $("clipboardText"),
    pullClipboardBtn: $("pullClipboardBtn"),
    pushClipboardBtn: $("pushClipboardBtn"),
    clipHistoryCount: $("clipHistoryCount"),
    clearClipHistoryBtn: $("clearClipHistoryBtn"),
    clipHistoryList: $("clipHistoryList"),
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
    downloadTransfers: $("downloadTransfers"),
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
    readinessRefreshBtn: $("readinessRefreshBtn"),
    readinessConnectionBadge: $("readinessConnectionBadge"),
    readinessConnectionDetail: $("readinessConnectionDetail"),
    readinessMicBadge: $("readinessMicBadge"),
    readinessMicDetail: $("readinessMicDetail"),
    readinessMicSteps: $("readinessMicSteps"),
    readinessAiBadge: $("readinessAiBadge"),
    readinessAiDetail: $("readinessAiDetail"),
    readinessRuntimeDetail: $("readinessRuntimeDetail"),
    copyReadinessUsbBtn: $("copyReadinessUsbBtn"),
    copyReadinessFirewallBtn: $("copyReadinessFirewallBtn"),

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
    powerConfirmOverlay: $("powerConfirmOverlay"),
    powerConfirmCountdown: $("powerConfirmCountdown"),
    powerConfirmSummary: $("powerConfirmSummary"),
    powerConfirmCmd: $("powerConfirmCmd"),
    powerConfirmExecuteBtn: $("powerConfirmExecuteBtn"),
    powerConfirmCancelBtn: $("powerConfirmCancelBtn"),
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

  function renderEmptyState(question, stepText, _variant = "default") {
    return `
      <div class="empty-state">
        <div class="empty-illustrations" aria-hidden="true">
          <svg class="ill-card ill-card-left" viewBox="0 0 96 108" fill="none">
            <rect x="12" y="16" width="72" height="76" rx="16" fill="var(--ill-card-a)" stroke="var(--ill-stroke)" stroke-width="3"/>
            <path d="M28 42H68M28 58H56" stroke="var(--ill-ink)" stroke-width="3.5" stroke-linecap="round"/>
          </svg>
          <svg class="ill-card ill-card-right" viewBox="0 0 96 108" fill="none">
            <rect x="12" y="16" width="72" height="76" rx="16" fill="var(--ill-card-c)" stroke="var(--ill-stroke)" stroke-width="3"/>
            <circle cx="48" cy="48" r="14" fill="var(--surface)" stroke="var(--ill-stroke)" stroke-width="3"/>
            <path d="M43 48L47 52L55 44" stroke="var(--ill-ink)" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"/>
          </svg>
          <svg class="ill-card ill-card-center" viewBox="0 0 112 124" fill="none">
            <rect x="14" y="18" width="84" height="88" rx="20" fill="var(--ill-card-b)" stroke="var(--ill-stroke)" stroke-width="3.5"/>
            <path d="M34 72C38 54 46 46 56 46C66 46 74 54 78 72" stroke="var(--ill-ink)" stroke-width="4" stroke-linecap="round"/>
            <path d="M30 72H82" stroke="var(--ill-ink)" stroke-width="4" stroke-linecap="round"/>
            <circle cx="42" cy="72" r="5" fill="var(--surface)" stroke="var(--ill-stroke)" stroke-width="3"/>
            <circle cx="70" cy="72" r="5" fill="var(--surface)" stroke="var(--ill-stroke)" stroke-width="3"/>
          </svg>
        </div>
        <h3 class="empty-title">${escapeHtml(question)}</h3>
        <p class="empty-subtitle">${escapeHtml(stepText)}</p>
      </div>
    `;
  }

  // =========================================================================
  // Theme Persistence (`jisr_theme`) — Zero Flash Init
  // =========================================================================

  function applyTheme(theme) {
    const normalized = theme === "light" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", normalized);
    localStorage.setItem("jisr_theme", normalized);
    const metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) {
      metaTheme.setAttribute("content", normalized === "light" ? "#F5F7FB" : "#06080D");
    }
  }

  applyTheme(localStorage.getItem("jisr_theme") || "dark");
  requestAnimationFrame(() => document.documentElement.classList.add("theme-ready"));
  els.themeToggleBtn.addEventListener("click", () => {
    const curr = document.documentElement.getAttribute("data-theme");
    applyTheme(curr === "light" ? "dark" : "light");
    showToast(curr === "light" ? "تم تفعيل الوضع الليلي" : "تم تفعيل الوضع النهاري");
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
      clearPrivateUi();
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
  let micUplink = null;

  function updateConnection(online) {
    const pill = $("connectionPill");
    const loopback = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);
    const label = !online ? "مفصول" : state.isLocalConsole ? "محلي" : loopback ? "USB" : "LAN";
    if (pill.textContent !== label) pill.textContent = label;
    pill.classList.toggle("connected", online);
    els.panicLockBtn.disabled = !state.isLocalConsole;
    els.panicLockBtn.title = state.isLocalConsole ? "قفل طارئ فوري" : "القفل من الكمبيوتر فقط";
  }

  function clearPrivateUi() {
    $("providersDialog").close();
    els.aiProviderKey.value = "";
    $("chatHistory").replaceChildren();
    $("chatWelcome").hidden = false;
    els.aiReplyText.textContent = "";
    els.aiReplyBox.classList.add("hidden");
    els.aiPromptInput.value = "";
    updateConnection(false);
  }

  function showPanicOverlay() {
    clearPrivateUi();
    clearDownloadFeedback();
    els.fileUploadProgressWrap.classList.add("hidden");
    els.panicOverlay.classList.remove("hidden");
    els.panicUnlockBtn.classList.toggle("hidden", !state.isLocalConsole);
    els.panicOverlayDesc.textContent = state.isLocalConsole
      ? "القفل الطارئ مقفول على كل الأجهزة الخارجية. تقدر تفكه دلوقتي من هنا."
      : "كل الاتصالات الخارجية والـ WebSockets مقفولة دلوقتي. فك القفل متاح من شاشة الكمبيوتر الأساسية بس.";
    if (audioPlayer && audioPlayer.playing) {
      audioPlayer.stop(false);
    }
    if (micUplink) {
      micUplink.forceStopLocal();
    }
    if (state.filesWs) {
      try {
        state.filesWs.close();
      } catch (err) {
        console.debug("filesWs close:", err);
      }
      state.filesWs = null;
    }
    if (state.clipboardWs) {
      try {
        state.clipboardWs.close();
      } catch (err) {
        console.debug("clipboardWs close:", err);
      }
      state.clipboardWs = null;
    }
    state.clipboardSnapshot = {
      items: [],
      privacy_paused: false,
      privacy_pause_remaining_secs: 0,
      blocked_secrets_count: 0,
    };
    renderClipboardSnapshot();
    if (els.aiConfirmOverlay) {
      els.aiConfirmOverlay.classList.add("hidden");
    }
    closePowerConfirmModal();
    state.pendingAiNonce = null;
    state.pendingAiExpiresIn = 0;
    state.pendingAiChallenges = [];
  }

  // =========================================================================
  // View navigation
  // =========================================================================

  function switchView(viewId) {
    if (!VIEW_META[viewId]) viewId = "overview";
    if (viewId !== state.view) window.scrollTo(0, 0);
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

    if (viewId === "ai") {
      scrollChat();
    } else if (viewId === "remote") {
      ensureInputWs();
      refreshAudioDevices();
      refreshAudioStatus();
      if (micUplink) micUplink.refreshStatus();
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
      connectClipboardWs();
      renderClipboardSnapshot();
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
    const actionNamesAr = {
      shutdown: "إيقاف التشغيل",
      restart: "إعادة التشغيل",
      sleep: "وضع السكون",
      hibernate: "وضع الإسبات",
      lock: "قفل الشاشة",
    };
    if (els.executeNowBtnText) {
      els.executeNowBtnText.textContent = `نفّذ (${actionNamesAr[state.action] || "الطاقة"}) الآن`;
    }
    els.scheduleBtnText.textContent = isSmartGuard ? "فعّل الحارس الذكي" : "تفعيل المؤقت";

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
    } catch (err) {
      els.cmdPreview.textContent = `تعذر معاينة الأمر: ${err.message}`;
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
    } catch (err) {
      showToast(`مقدرناش ننسخ تلقائي: ${err.message}`);
    }
  });

  function closePowerConfirmModal() {
    state.pendingPowerConfirm = null;
    state.pendingPowerExpiresIn = 0;
    if (els.powerConfirmOverlay) {
      els.powerConfirmOverlay.classList.add("hidden");
    }
  }

  async function requestPowerConfirmation(plan) {
    try {
      const chall = await api("/api/v1/power/challenge", {
        method: "POST",
        body: JSON.stringify({ action: plan.action }),
      });
      state.pendingPowerConfirm = {
        ...plan,
        confirm_nonce: chall.confirm_nonce,
        action_ar: chall.action_ar || plan.action,
      };
      state.pendingPowerExpiresIn = Math.max(1, Number(chall.expires_in_secs || 30));
      if (els.powerConfirmCountdown) {
        els.powerConfirmCountdown.textContent = `${state.pendingPowerExpiresIn}s`;
      }
      if (els.powerConfirmSummary) {
        els.powerConfirmSummary.textContent = plan.summaryText;
      }
      if (els.powerConfirmCmd) {
        els.powerConfirmCmd.textContent = plan.cmdText || `${plan.action} (${chall.action_ar})`;
      }
      if (els.powerConfirmExecuteBtn) {
        els.powerConfirmExecuteBtn.disabled = false;
      }
      if (els.powerConfirmOverlay) {
        els.powerConfirmOverlay.classList.remove("hidden");
      }
    } catch (err) {
      showToast(`تعذر طلب رمز تأكيد الطاقة: ${err.message}`);
    }
  }

  async function executeConfirmedPowerPlan() {
    const plan = state.pendingPowerConfirm;
    if (!plan || !plan.confirm_nonce) {
      closePowerConfirmModal();
      return;
    }
    if (els.powerConfirmExecuteBtn) {
      els.powerConfirmExecuteBtn.disabled = true;
    }
    try {
      let status;
      if (plan.endpoint === "/api/v1/power/smart-guard") {
        status = await api("/api/v1/power/smart-guard", {
          method: "POST",
          body: JSON.stringify({
            ...plan.payload,
            confirm_nonce: plan.confirm_nonce,
          }),
        });
      } else {
        status = await api("/api/v1/power/schedule", {
          method: "POST",
          body: JSON.stringify({
            ...plan.payload,
            confirm_nonce: plan.confirm_nonce,
          }),
        });
      }
      closePowerConfirmModal();
      applyStatusPayload(status);
      showToast(plan.successToast);
    } catch (err) {
      closePowerConfirmModal();
      showToast(`فشل تنفيذ أمر الطاقة: ${err.message}`);
    } finally {
      if (els.powerConfirmExecuteBtn) {
        els.powerConfirmExecuteBtn.disabled = false;
      }
    }
  }

  if (els.powerConfirmExecuteBtn) {
    els.powerConfirmExecuteBtn.addEventListener("click", executeConfirmedPowerPlan);
  }
  if (els.powerConfirmCancelBtn) {
    els.powerConfirmCancelBtn.addEventListener("click", closePowerConfirmModal);
  }
  if (els.powerConfirmOverlay) {
    els.powerConfirmOverlay.addEventListener("click", (e) => {
      if (e.target === els.powerConfirmOverlay) closePowerConfirmModal();
    });
  }

  if (els.executeNowBtn) {
    els.executeNowBtn.addEventListener("click", async () => {
      const actionLabels = {
        shutdown: "إيقاف تشغيل الكمبيوتر فوراً",
        restart: "إعادة تشغيل الكمبيوتر فوراً",
        sleep: "إدخال الكمبيوتر في وضع السكون فوراً",
        hibernate: "إدخال الكمبيوتر في وضع الإسبات فوراً",
        lock: "قفل شاشة الكمبيوتر فوراً",
      };
      const force = els.forceToggle.checked;
      const cmdText =
        state.action === "shutdown" || state.action === "restart"
          ? `shutdown ${state.action === "shutdown" ? "/s" : "/r"} /t 0${force ? " /f" : ""}`
          : `Win32::${state.action}() [SeShutdownPrivilege]`;
      await requestPowerConfirmation({
        action: state.action,
        endpoint: "/api/v1/power/schedule",
        payload: {
          action: state.action,
          mode: "duration",
          seconds: 0,
          force,
          comment: els.commentInput.value || "تنفيذ فوري مؤكد",
          replace_existing: true,
        },
        summaryText: `${actionLabels[state.action] || state.action}${force ? " (مع إغلاق إجباري للبرامج /f)" : ""}`,
        cmdText,
        successToast: `تم إرسال وتنفيذ (${actionLabels[state.action] || state.action}) بنجاح`,
      });
    });
  }

  els.scheduleBtn.addEventListener("click", async () => {
    els.scheduleBtn.disabled = true;
    try {
      if (state.mode === "idle" || state.mode === "cpu_quiet") {
        const mins =
          state.mode === "idle"
            ? Math.max(1, parseInt(els.idleMinutesInput.value || "20", 10))
            : Math.max(1, parseInt(els.cpuHoldMinutesInput.value || "3", 10));
        const threshold = Math.max(3, parseInt(els.cpuThresholdInput.value || "12", 10));
        await requestPowerConfirmation({
          action: state.action,
          endpoint: "/api/v1/power/smart-guard",
          payload: {
            kind: state.mode,
            action: state.action,
            threshold_percent: threshold,
            target_seconds: mins * 60,
            force: els.forceToggle.checked,
          },
          summaryText:
            state.mode === "idle"
              ? `تفعيل حارس الخمول لمدة ${mins} دقيقة لتنفيذ (${state.action})`
              : `تفعيل حارس هدوء المعالج (<${threshold}% لمدة ${mins} دقيقة) لتنفيذ (${state.action})`,
          cmdText: `smart_guard(${state.mode}, ${state.action}, ${mins}m)`,
          successToast: "الحارس الذكي اشتغل وبدأ يراقب",
        });
      } else {
        const secs = getDurationSeconds();
        await requestPowerConfirmation({
          action: state.action,
          endpoint: "/api/v1/power/schedule",
          payload: {
            action: state.action,
            mode: state.mode,
            seconds: secs,
            target_time: els.clockInput.value || "06:00",
            force: els.forceToggle.checked,
            comment: els.commentInput.value,
            replace_existing: true,
          },
          summaryText:
            state.mode === "clock"
              ? `جدولة (${state.action}) عند الساعة ${els.clockInput.value || "06:00"}`
              : secs === 0
                ? `تنفيذ (${state.action}) فوراً الآن`
                : `جدولة مؤقت (${state.action}) بعد ${fmtHMS(secs)}`,
          cmdText: els.cmdPreview.textContent,
          successToast: secs === 0 ? "تم تنفيذ أمر الطاقة فوراً" : "تمام، المؤقت اتفعل بنجاح",
        });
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
    } catch (err) {
      console.debug("inputWs fallback active:", err);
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
    }).catch((err) => {
      showToast(`تعذر إرسال الإدخال: ${err.message}`);
    });
  }

  async function sendInputTypeText(text) {
    const payload = String(text || "");
    if (!payload.trim()) return { dispatched: false, skipped: true };
    // PC-side type_text sends up to 512 Unicode code points per call; chunk safely
    // by code point so Arabic/English surrogate pairs are never split or dropped.
    const codePoints = Array.from(payload);
    const chunkSize = 400;
    const chunks = [];
    for (let i = 0; i < codePoints.length; i += chunkSize) {
      chunks.push(codePoints.slice(i, i + chunkSize).join(""));
    }
    if (state.inputWs && state.inputWs.readyState === WebSocket.OPEN) {
      let sent = 0;
      try {
        for (; sent < chunks.length; sent++) {
          state.inputWs.send(encodeUtf8Frame(0x05, chunks[sent]));
        }
        return { dispatched: true, via: "ws", chunks: chunks.length };
      } catch (err) {
        console.debug("input ws type fallback:", err);
        for (let i = sent; i < chunks.length; i++) {
          await api("/api/v1/input", {
            method: "POST",
            body: JSON.stringify({ kind: "type", text: chunks[i] }),
          });
        }
        return { dispatched: true, via: "mixed", chunks: chunks.length };
      }
    }
    let last = null;
    for (const chunk of chunks) {
      last = await api("/api/v1/input", {
        method: "POST",
        body: JSON.stringify({ kind: "type", text: chunk }),
      });
    }
    return last || { dispatched: true, via: "http" };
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

  // Wave 4A: Voice-to-Cursor (ar-EG / en-US toggle -> POST /api/v1/continuity/voice-to-cursor)
  // + Wave 5: Free HTTP-LAN fallback via Android keyboard (Gboard) voice typing -> POST /api/v1/input
  function getSpeechRecognitionCtor() {
    return window.SpeechRecognition || window.webkitSpeechRecognition || null;
  }

  function speechRecognitionUnavailableReason() {
    if (!window.isSecureContext) {
      return "الإملاء بالمايك المباشر يحتاج USB أو HTTPS. استخدم «إملاء مباشر بكيبورد التابلت» تحت — شغّال 100% على Wi-Fi.";
    }
    if (!getSpeechRecognitionCtor()) {
      return "الإملاء بالمايك المباشر يحتاج USB أو HTTPS ومتصفح بيدعم التعرف على الكلام (Web Speech API). استخدم «إملاء مباشر بكيبورد التابلت» تحت — شغّال 100% على Wi-Fi.";
    }
    if (!navigator.mediaDevices || typeof navigator.mediaDevices.getUserMedia !== "function") {
      return "الإملاء بالمايك المباشر يحتاج USB أو HTTPS. استخدم «إملاء مباشر بكيبورد التابلت» تحت — شغّال 100% على Wi-Fi.";
    }
    return null;
  }

  function voiceReadyBadge() {
    const keyboardOnly = Boolean(speechRecognitionUnavailableReason());
    return `${keyboardOnly ? "KEYBOARD READY" : "READY"} // ${state.voiceCursorLang}`;
  }

  function showVoiceSupportNotice(message) {
    if (els.voiceSupportText) els.voiceSupportText.textContent = message;
    if (els.voiceSupportNotice) els.voiceSupportNotice.classList.remove("hidden");
  }

  function showAiMicNotice(message) {
    if (!els.aiMicNotice) return;
    els.aiMicNotice.textContent = message;
    els.aiMicNotice.classList.remove("hidden");
  }

  function refreshSpeechAvailabilityUi() {
    const reason = speechRecognitionUnavailableReason();
    if (!reason) return;
    for (const btn of [els.voiceCursorMicBtn, els.aiMicBtn]) {
      if (!btn) continue;
      btn.title = reason;
      btn.setAttribute("aria-label", reason);
    }
    showVoiceSupportNotice(reason);
    showAiMicNotice(reason);
    if (els.voiceCursorBadge) {
      els.voiceCursorBadge.textContent = voiceReadyBadge();
    }
  }

  function setVoiceCursorLang(lang) {
    state.voiceCursorLang = lang === "en-US" ? "en-US" : "ar-EG";
    if (els.voiceLangArBtn && els.voiceLangEnBtn) {
      els.voiceLangArBtn.classList.toggle("active", state.voiceCursorLang === "ar-EG");
      els.voiceLangEnBtn.classList.toggle("active", state.voiceCursorLang === "en-US");
    }
    if (els.voiceCursorBadge) {
      els.voiceCursorBadge.textContent = voiceReadyBadge();
    }
  }

  async function sendVoiceToCursorText(rawText) {
    const text = (rawText || "").trim();
    if (!text) {
      showToast("اكتب أو انطق نص الأول لإرساله للمؤشر");
      return;
    }
    if (els.voiceCursorSendBtn) els.voiceCursorSendBtn.disabled = true;
    try {
      const res = await api("/api/v1/continuity/voice-to-cursor", {
        method: "POST",
        body: JSON.stringify({ text, lang: state.voiceCursorLang }),
      });
      if (els.voiceCursorInput) els.voiceCursorInput.value = "";
      if (els.voiceCursorBadge) {
        els.voiceCursorBadge.textContent = `SENT (${res.chars} chars)`;
      }
      showToast(`اتكتب النص عند مؤشر الكمبيوتر (${res.chars} حرف)`);
    } catch (err) {
      if (els.voiceCursorBadge) {
        els.voiceCursorBadge.textContent = `BLOCKED // ${state.voiceCursorLang}`;
      }
      if (err && err.code === "FORBIDDEN_TARGET_PROCESS") {
        showVoiceSupportNotice(`${err.message} استخدم «إملاء مباشر بكيبورد التابلت» تحت أو وجّه المؤشر لنافذة عادية.`);
      }
      showToast(`تعذر الإملاء للمؤشر: ${err.message}`);
    } finally {
      if (els.voiceCursorSendBtn) els.voiceCursorSendBtn.disabled = false;
    }
  }

  if (els.voiceLangArBtn) {
    els.voiceLangArBtn.addEventListener("click", () => setVoiceCursorLang("ar-EG"));
  }
  if (els.voiceLangEnBtn) {
    els.voiceLangEnBtn.addEventListener("click", () => setVoiceCursorLang("en-US"));
  }
  if (els.voiceCursorForm) {
    els.voiceCursorForm.addEventListener("submit", (e) => {
      e.preventDefault();
      sendVoiceToCursorText(els.voiceCursorInput ? els.voiceCursorInput.value : "");
    });
  }

  (() => {
    if (!els.voiceCursorMicBtn) return;
    const SpeechRec = getSpeechRecognitionCtor();
    let rec = null;
    let active = false;

    const resetMicUi = () => {
      active = false;
      els.voiceCursorMicBtn.classList.remove("btn-danger-outline");
      els.voiceCursorMicBtn.classList.add("btn-selected");
      if (els.voiceCursorMicText) els.voiceCursorMicText.textContent = "ابدأ الإملاء";
      if (els.voiceCursorBadge) {
        els.voiceCursorBadge.textContent = voiceReadyBadge();
      }
    };

    els.voiceCursorMicBtn.addEventListener("click", () => {
      if (active && rec) {
        try {
          rec.stop();
        } catch (err) {
          console.debug("speech stop:", err);
        }
        return;
      }
      const reason = speechRecognitionUnavailableReason();
      if (reason) {
        showVoiceSupportNotice(reason);
        showToast(reason);
        if (els.keyboardDictationInput) {
          els.keyboardDictationInput.focus();
          if (typeof els.keyboardDictationInput.scrollIntoView === "function") {
            els.keyboardDictationInput.scrollIntoView({ block: "center", behavior: "smooth" });
          }
        }
        return;
      }
      rec = new SpeechRec();
      rec.lang = state.voiceCursorLang;
      rec.interimResults = false;
      rec.continuous = false;
      rec.maxAlternatives = 1;

      rec.onstart = () => {
        active = true;
        if (els.voiceSupportNotice) els.voiceSupportNotice.classList.add("hidden");
        els.voiceCursorMicBtn.classList.remove("btn-selected");
        els.voiceCursorMicBtn.classList.add("btn-danger-outline");
        if (els.voiceCursorMicText) els.voiceCursorMicText.textContent = "جاري الاستماع...";
        if (els.voiceCursorBadge) {
          els.voiceCursorBadge.textContent = `LISTENING // ${state.voiceCursorLang}`;
        }
      };
      rec.onresult = (ev) => {
        let transcript = "";
        if (ev.results && ev.results.length) {
          for (let i = 0; i < ev.results.length; i++) {
            const result = ev.results[i];
            if (!result) continue;
            if (result.isFinal || i === ev.results.length - 1) {
              if (result[0] && result[0].transcript) transcript += result[0].transcript;
            }
          }
        }
        transcript = transcript.trim();
        if (transcript) {
          if (els.voiceCursorInput) els.voiceCursorInput.value = transcript;
          sendVoiceToCursorText(transcript);
        }
      };
      rec.onerror = (ev) => {
        const code = (ev && ev.error) || "mic";
        if (code === "aborted") return;
        const messages = {
          "not-allowed": "الإملاء بالمايك المباشر يحتاج USB أو HTTPS أو إذن الميكروفون — استخدم «إملاء مباشر بكيبورد التابلت» تحت.",
          "service-not-allowed": "الإملاء بالمايك المباشر يحتاج USB أو HTTPS — استخدم «إملاء مباشر بكيبورد التابلت» تحت.",
          "no-speech": "مسمعتش ولا كلمة — جرّب تاني أو استخدم «إملاء مباشر بكيبورد التابلت».",
          "audio-capture": "مفيش مايك متاح للمتصفح — استخدم «إملاء مباشر بكيبورد التابلت».",
          network: "خدمة التعرف على الكلام مش متاحة دلوقتي — استخدم «إملاء مباشر بكيبورد التابلت».",
        };
        const msg = messages[code] || `تعذر التقاط الصوت (${code}).`;
        showVoiceSupportNotice(msg);
        showToast(msg);
      };
      rec.onend = () => {
        resetMicUi();
      };
      try {
        rec.start();
      } catch (err) {
        resetMicUi();
        showToast(`تعذر بدء الميكروفون: ${err.message}`);
      }
    });
  })();

  // =========================================================================
  // Wave 5: Free "إملاء مباشر بكيبورد التابلت" (Gboard voice typing -> /api/v1/input)
  // Works on HTTP LAN without Web Speech API or HTTPS; supports Arabic + English.
  // =========================================================================
  const keyboardDictation = {
    autoTimer: null,
    sending: false,
    pending: false,
    composing: false,
  };

  function setKeyboardDictationStatus(message) {
    if (els.keyboardDictationStatus) els.keyboardDictationStatus.textContent = message;
  }

  function clearKeyboardDictationTimer() {
    if (keyboardDictation.autoTimer) {
      clearTimeout(keyboardDictation.autoTimer);
      keyboardDictation.autoTimer = null;
    }
  }

  async function flushKeyboardDictation(auto = false) {
    clearKeyboardDictationTimer();
    if (!els.keyboardDictationInput) return false;
    const raw = els.keyboardDictationInput.value;
    const text = raw.trim();
    if (!text) {
      if (!auto) {
        setKeyboardDictationStatus("اكتب أو اتكلم الأول وبعدين ابعت للمؤشر.");
        els.keyboardDictationInput.focus();
      }
      return false;
    }
    if (keyboardDictation.sending) {
      keyboardDictation.pending = true;
      return false;
    }
    keyboardDictation.sending = true;
    if (els.keyboardDictationSendBtn) els.keyboardDictationSendBtn.disabled = true;
    setKeyboardDictationStatus("جاري الإرسال للمؤشر...");
    try {
      const outgoing = auto && !/\s$/.test(raw) ? `${text} ` : text;
      await sendInputTypeText(outgoing);
      const current = els.keyboardDictationInput.value;
      if (current === raw) {
        els.keyboardDictationInput.value = "";
      } else if (current.startsWith(raw)) {
        els.keyboardDictationInput.value = current.slice(raw.length);
      } else {
        const idx = current.indexOf(raw);
        if (idx >= 0) {
          els.keyboardDictationInput.value = current.slice(0, idx) + current.slice(idx + raw.length);
        }
      }
      const sentChars = Array.from(text).length;
      setKeyboardDictationStatus(`تم الإرسال للمؤشر (${sentChars} حرف) — كمّل كلامك عادي.`);
      if (els.voiceCursorBadge) {
        els.voiceCursorBadge.textContent = `SENT (${sentChars}) // ${state.voiceCursorLang}`;
      }
      return true;
    } catch (err) {
      setKeyboardDictationStatus(`تعذر الإرسال: ${err.message}`);
      showToast(`تعذر إرسال الإملاء: ${err.message}`);
      return false;
    } finally {
      keyboardDictation.sending = false;
      if (els.keyboardDictationSendBtn) els.keyboardDictationSendBtn.disabled = false;
      if (keyboardDictation.pending) {
        keyboardDictation.pending = false;
        queueKeyboardDictation();
      }
    }
  }

  function queueKeyboardDictation() {
    clearKeyboardDictationTimer();
    if (!els.keyboardDictationInput) return;
    if (keyboardDictation.composing) {
      setKeyboardDictationStatus("جاري التعرف على الكلام… سيتم الإرسال بعد ثبات الجملة.");
      return;
    }
    const val = els.keyboardDictationInput.value;
    if (!val.trim()) {
      setKeyboardDictationStatus("جاهز — اكتب أو اتكلم بكيبورد التابلت والنص هيتبعت فوراً عند المؤشر.");
      return;
    }
    const autoOn = !els.keyboardDictationAutoToggle || els.keyboardDictationAutoToggle.checked;
    if (!autoOn) {
      setKeyboardDictationStatus("اضغط «إرسال فوري للمؤشر» لما تخلص الكلام.");
      return;
    }
    setKeyboardDictationStatus("جاري الكتابة… هيتبعت تلقائياً بعد الجملة أو أول وقفة قصيرة.");
    if (/[.!?؟…۔\n]\s*$/.test(val)) {
      flushKeyboardDictation(true);
      return;
    }
    keyboardDictation.autoTimer = setTimeout(() => {
      keyboardDictation.autoTimer = null;
      if (els.keyboardDictationInput && els.keyboardDictationInput.value.trim()) {
        flushKeyboardDictation(true);
      }
    }, 1600);
  }

  if (els.keyboardDictationInput) {
    els.keyboardDictationInput.addEventListener("input", () => {
      queueKeyboardDictation();
    });
    els.keyboardDictationInput.addEventListener("compositionstart", () => {
      keyboardDictation.composing = true;
      clearKeyboardDictationTimer();
      setKeyboardDictationStatus("جاري التعرف على الكلام… سيتم الإرسال بعد ثبات الجملة.");
    });
    els.keyboardDictationInput.addEventListener("compositionend", () => {
      keyboardDictation.composing = false;
      queueKeyboardDictation();
    });
    els.keyboardDictationInput.addEventListener("keydown", (ev) => {
      if (ev.isComposing || ev.keyCode === 229) return;
      if (ev.key === "Enter" && !ev.shiftKey) {
        ev.preventDefault();
        flushKeyboardDictation(false);
      }
    });
  }
  if (els.keyboardDictationSendBtn) {
    els.keyboardDictationSendBtn.addEventListener("click", () => flushKeyboardDictation(false));
  }
  if (els.keyboardDictationClearBtn) {
    els.keyboardDictationClearBtn.addEventListener("click", () => {
      clearKeyboardDictationTimer();
      if (els.keyboardDictationInput) {
        els.keyboardDictationInput.value = "";
        els.keyboardDictationInput.focus();
      }
      setKeyboardDictationStatus("اتمسح — ابدأ كلام جديد وقت ما تحب.");
    });
  }
  if (els.keyboardDictationAutoToggle) {
    els.keyboardDictationAutoToggle.addEventListener("change", () => {
      if (els.keyboardDictationAutoToggle.checked) {
        queueKeyboardDictation();
        showToast("اتفعّل البث التلقائي بعد كل جملة");
      } else {
        clearKeyboardDictationTimer();
        setKeyboardDictationStatus("البث التلقائي مقفول — اضغط «إرسال فوري للمؤشر» بنفسك.");
      }
    });
  }
  refreshSpeechAvailabilityUi();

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
    } catch (err) {
      if (!els.deckGrid.children.length || els.deckGrid.firstElementChild.matches("[role=status]")) {
        els.deckGrid.textContent = "تعذّر التحميل. افتح لوحة التحكم للمحاولة مجددًا.";
      }
      showToast(`تعذر تحميل الاختصارات: ${err.message}`);
    }
  }

  const DECK_CATEGORIES = ["all", "system", "study", "media"];

  function syncDeckCategoryFilters() {
    if (!els.deckCategoryFilters) return;
    els.deckCategoryFilters.querySelectorAll("[data-deck-category]").forEach((btn) => {
      const active = btn.dataset.deckCategory === state.deckCategory;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-pressed", active ? "true" : "false");
    });
  }

  function renderDeck() {
    const pages = state.deckConfig.pages || [];
    if (!DECK_CATEGORIES.includes(state.deckCategory)) {
      state.deckCategory = "all";
    }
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

    syncDeckCategoryFilters();

    const page = pages[state.deckPageIndex];
    const allButtons = page && Array.isArray(page.buttons) ? page.buttons : [];
    if (!page || !allButtons.length) {
      els.deckGrid.innerHTML = `<div class="card" style="grid-column: 1 / -1;">${renderEmptyState(
        "لسه مفيش أزرار في الصفحة دي؟",
        "افتح «تعديل الأزرار» وضيف أول اختصار تحبه.",
        "default"
      )}</div>`;
    } else {
      const visibleButtons =
        state.deckCategory === "all"
          ? allButtons
          : allButtons.filter((btn) => (btn.category || "") === state.deckCategory);

      if (!visibleButtons.length) {
        els.deckGrid.innerHTML = `<div class="card" style="grid-column: 1 / -1;">${renderEmptyState(
          "مفيش أزرار في الفئة دي",
          "جرّب فئة تانية أو ارجع لـ «الكل» عشان تشوف كل الاختصارات.",
          "default"
        )}</div>`;
      } else {
        els.deckGrid.innerHTML = visibleButtons
          .map((btn) => {
            const tint = ["yellow", "blue", "teal", "neutral"].includes(btn.tint) ? btn.tint : "neutral";
            const subtitle = (btn.payload && btn.payload.subtitle) || `${btn.kind} // ${btn.action}`;
            return `
            <button type="button" class="deck-tile" data-run-button="${escapeHtml(btn.id)}" data-category="${escapeHtml(btn.category || "")}">
              <div class="deck-tile-top">
                <span class="icon-box-40 tint-${tint}">${renderIconSvg(btn.icon)}</span>
                <span class="deck-tile-title">${escapeHtml(btn.label)}</span>
              </div>
              <span class="deck-tile-sub">${escapeHtml(subtitle)}</span>
            </button>
          `;
          })
          .join("");
      }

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
    const categoryOptions = [
      { v: "", l: "غير مصنّف" },
      { v: "system", l: "النوافذ والنظام" },
      { v: "study", l: "الدراسة والتصفح" },
      { v: "media", l: "الميديا والشاشة" },
    ];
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
            <span>الفئة</span>
            <select class="select-input deck-f-category">
              ${categoryOptions.map((c) => `<option value="${c.v}" ${(b.category || "") === c.v ? "selected" : ""}>${c.l}</option>`).join("")}
            </select>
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

  if (els.deckCategoryFilters) {
    els.deckCategoryFilters.addEventListener("click", (evt) => {
      const btn = evt.target.closest("[data-deck-category]");
      if (!btn) return;
      const next = btn.dataset.deckCategory;
      state.deckCategory = DECK_CATEGORIES.includes(next) ? next : "all";
      renderDeck();
    });
  }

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
      category: ["system", "study", "media"].includes(state.deckCategory) ? state.deckCategory : "media",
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
        page.buttons[idx].category = row.querySelector(".deck-f-category").value;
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
  // View 4: Continuity (Smart RAM Clipboard Ring, Share Drop, Scratchpad)
  // =========================================================================

  function renderClipboardSnapshot(snap) {
    if (snap && typeof snap === "object") {
      state.clipboardSnapshot = {
        items: Array.isArray(snap.items) ? snap.items : state.clipboardSnapshot.items || [],
        privacy_paused: Boolean(snap.privacy_paused),
        privacy_pause_remaining_secs: Number(snap.privacy_pause_remaining_secs || 0),
        blocked_secrets_count: Number(
          snap.blocked_secrets_count ?? state.clipboardSnapshot.blocked_secrets_count ?? 0
        ),
      };
    }
    const cur = state.clipboardSnapshot;
    if (els.clipHistoryCount) {
      els.clipHistoryCount.textContent = String(cur.items.length);
    }
    if (els.clipPrivacyToggle) {
      els.clipPrivacyToggle.checked = cur.privacy_paused;
    }
    if (els.clipPrivacyLabel) {
      els.clipPrivacyLabel.textContent = cur.privacy_paused
        ? `إيقاف الخصوصية شغّال (${fmtMS(cur.privacy_pause_remaining_secs)})`
        : "إيقاف الخصوصية المؤقت (5 دقائق)";
    }
    if (!els.clipHistoryList) return;
    if (!cur.items.length) {
      els.clipHistoryList.innerHTML = `<p class="card-sub">سجل الـ RAM فاضي حالياً — أي نص آمن تنسخه على الكمبيوتر هيظهر هنا لحظياً (المفاتيح السرية بتتحجب تلقائياً).</p>`;
      return;
    }
    const srcLabels = { pc: "PC", tablet: "Tablet", share_drop: "Share Drop" };
    els.clipHistoryList.innerHTML = cur.items
      .map(
        (item, idx) => `
        <div class="clip-item">
          <div class="clip-item-body">
            <p class="clip-item-text">${escapeHtml(item.text)}</p>
            <div class="clip-item-meta mono">${escapeHtml(srcLabels[item.source] || item.source)} • ${escapeHtml((item.timestamp || "").slice(11, 19))}</div>
          </div>
          <div class="cta-row">
            <button type="button" class="btn btn-secondary btn-compact clip-copy-local-btn" data-clip-idx="${idx}">نسخ هنا</button>
          </div>
        </div>`
      )
      .join("");

    els.clipHistoryList.querySelectorAll(".clip-copy-local-btn").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const item = cur.items[parseInt(btn.dataset.clipIdx, 10)];
        if (!item) return;
        els.clipboardText.value = item.text;
        try {
          await navigator.clipboard.writeText(item.text);
          showToast("اتنسخ النص لحافظة التابلت");
        } catch (err) {
          showToast(`اتنقل النص للمربع (${err.message})`);
        }
      });
    });
  }

  let clipWsReconnectTimer = null;
  async function connectClipboardWs() {
    if (!state.authorized || state.panicLocked) return;
    if (
      state.clipboardWs &&
      (state.clipboardWs.readyState === WebSocket.OPEN ||
        state.clipboardWs.readyState === WebSocket.CONNECTING)
    ) {
      return;
    }
    try {
      const ws = await openAuthenticatedWs("/ws/clipboard");
      state.clipboardWs = ws;
      ws.onopen = () => {
        if (els.clipWsBadge) els.clipWsBadge.textContent = "LIVE RAM";
      };
      ws.onmessage = (ev) => {
        try {
          const msg = JSON.parse(ev.data);
          if (!msg || typeof msg !== "object") return;
          if (msg.type === "snapshot") {
            renderClipboardSnapshot(msg);
          } else if (msg.type === "clipped" && msg.item) {
            const nextItems = [
              msg.item,
              ...(state.clipboardSnapshot.items || []).filter((i) => i.text !== msg.item.text),
            ].slice(0, 20);
            renderClipboardSnapshot({
              items: nextItems,
              privacy_paused: msg.privacy_paused,
              privacy_pause_remaining_secs: msg.privacy_pause_remaining_secs,
            });
            if (msg.item.source === "pc") {
              els.clipboardText.value = msg.item.text;
              showToast("وصل نص جديد من حافظة الكمبيوتر");
            }
          } else if (msg.type === "cleared") {
            renderClipboardSnapshot({
              ...state.clipboardSnapshot,
              items: [],
            });
          } else if (msg.type === "privacy_state") {
            renderClipboardSnapshot({
              ...state.clipboardSnapshot,
              privacy_paused: msg.privacy_paused,
              privacy_pause_remaining_secs: msg.privacy_pause_remaining_secs,
            });
          }
        } catch (err) {
          console.warn("clipboardWs frame parse:", err);
        }
      };
      ws.onclose = () => {
        if (state.clipboardWs === ws) state.clipboardWs = null;
        if (els.clipWsBadge) els.clipWsBadge.textContent = "RAM RING";
        clearTimeout(clipWsReconnectTimer);
        if (state.authorized && !state.panicLocked) {
          clipWsReconnectTimer = setTimeout(connectClipboardWs, 3500);
        }
      };
      ws.onerror = () => ws.close();
    } catch (err) {
      console.debug("clipboardWs deferred:", err);
    }
  }

  if (els.clipPrivacyToggle) {
    els.clipPrivacyToggle.addEventListener("change", async () => {
      try {
        const res = await api("/api/v1/clipboard/privacy-pause", {
          method: "POST",
          body: JSON.stringify({
            paused: els.clipPrivacyToggle.checked,
            duration_secs: 300,
          }),
        });
        if (res.snapshot) renderClipboardSnapshot(res.snapshot);
        showToast(
          els.clipPrivacyToggle.checked
            ? "تم تفعيل إيقاف الخصوصية لمدة 5 دقائق (لن يتم بث الحافظة)"
            : "تم استئناف مزامنة الحافظة التلقائية"
        );
      } catch (err) {
        els.clipPrivacyToggle.checked = !els.clipPrivacyToggle.checked;
        showToast(`خطأ: ${err.message}`);
      }
    });
  }

  if (els.clearClipHistoryBtn) {
    els.clearClipHistoryBtn.addEventListener("click", async () => {
      try {
        const res = await api("/api/v1/clipboard/clear", {
          method: "POST",
          body: "{}",
        });
        if (res.snapshot) renderClipboardSnapshot(res.snapshot);
        showToast("اتمسح سجل الحافظة من ذاكرة الـ RAM");
      } catch (err) {
        showToast(`خطأ: ${err.message}`);
      }
    });
  }

  if (els.oneTapPushClipBtn) {
    els.oneTapPushClipBtn.addEventListener("click", async () => {
      let textToSend = "";
      if (navigator.clipboard && navigator.clipboard.readText) {
        try {
          textToSend = (await navigator.clipboard.readText()) || "";
        } catch (err) {
          console.debug("clipboard.readText permission fallback:", err);
          textToSend = els.clipboardText.value;
        }
      } else {
        textToSend = els.clipboardText.value;
      }
      if (!textToSend.trim()) {
        textToSend = els.clipboardText.value;
      }
      if (!textToSend.trim()) {
        showToast("الصق النص في المربع أو انسخ نصاً على التابلت الأول");
        els.clipboardText.focus();
        return;
      }
      try {
        const res = await api("/api/v1/clipboard", {
          method: "POST",
          body: JSON.stringify({ text: textToSend }),
        });
        els.clipboardText.value = textToSend;
        if (res.snapshot) renderClipboardSnapshot(res.snapshot);
        showToast("اتنسخت حافظة التابلت للكمبيوتر فوراً");
      } catch (err) {
        showToast(`خطأ: ${err.message}`);
      }
    });
  }

  els.pullClipboardBtn.addEventListener("click", async () => {
    try {
      const res = await api("/api/v1/clipboard");
      els.clipboardText.value = res.text || "";
      if (res.snapshot) renderClipboardSnapshot(res.snapshot);
      showToast("سحبنا نص الحافظة من الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.pushClipboardBtn.addEventListener("click", async () => {
    try {
      const res = await api("/api/v1/clipboard", {
        method: "POST",
        body: JSON.stringify({ text: els.clipboardText.value }),
      });
      if (res.snapshot) renderClipboardSnapshot(res.snapshot);
      showToast("اتنسخ النص لحافظة الكمبيوتر");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    }
  });

  els.openUrlForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const raw = els.openUrlInput.value.trim();
    if (!raw) return;
    try {
      const res = await api("/api/continuity/share-drop", {
        method: "POST",
        body: JSON.stringify({ content: raw, open_if_url: true }),
      });
      els.openUrlInput.value = "";
      if (res.snapshot) renderClipboardSnapshot(res.snapshot);
      showToast(
        res.drop && res.drop.kind === "url"
          ? "تم إرسال وفتح الرابط الآمن على الكمبيوتر"
          : "تم إرسال النص لحافظة الكمبيوتر عبر Share Drop"
      );
    } catch (err) {
      showToast(`مرفوض أمنياً: ${err.message}`);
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
    } catch (err) {
      els.scratchpadMeta.textContent = `تعذر تحميل المفكرة: ${err.message}`;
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
    } catch (err) {
      console.warn("pairing info:", err);
    }
  }

  async function refreshDevicesList() {
    if (!state.isLocalConsole || !state.authorized || state.panicLocked) return;
    try {
      const data = await api("/api/v1/auth/devices");
      renderDevicesList(data.devices || []);
    } catch (err) {
      console.warn("devices list:", err);
    }
  }

  let aiProviderState = { providers: [], primary_id: null, fallback_id: null };

  function providerDraftFromForm() {
    return {
      id: els.aiProviderId.value || null,
      name: els.aiProviderName.value.trim(),
      endpoint: els.aiProviderEndpoint.value.trim(),
      model: els.aiProviderModel.value.trim(),
      api_key: els.aiProviderKey.value,
      preset: Boolean(aiProviderState.providers.find((p) => p.id === els.aiProviderId.value)?.preset),
    };
  }

  function showAiProviderNotice(message, success = false) {
    if (!els.aiProviderNotice) return;
    els.aiProviderNotice.textContent = message;
    els.aiProviderNotice.classList.toggle("is-warning", !success);
    els.aiProviderNotice.classList.toggle("is-success", success);
    els.aiProviderNotice.classList.remove("hidden");
  }

  function renderAiProviders() {
    const providers = aiProviderState.providers;
    const optionHtml = (selectedId) => `<option value="">— غير محدد —</option>${providers.map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === selectedId ? "selected" : ""}>${escapeHtml(p.name)}</option>`).join("")}`;
    els.aiProviderPrimary.innerHTML = optionHtml(aiProviderState.primary_id);
    els.aiProviderFallback.innerHTML = optionHtml(aiProviderState.fallback_id);
    els.aiProviderList.innerHTML = providers.length ? providers.map((p) => `
      <div class="card">
        <div class="card-header">
          <div><h3 class="card-title">${escapeHtml(p.name)}</h3><p class="card-sub mono ltr">${escapeHtml(p.model)} · ${p.has_key ? "مفتاح محفوظ" : "بدون مفتاح"}</p></div>
          <span class="badge">${p.id === aiProviderState.primary_id ? "أساسي" : p.id === aiProviderState.fallback_id ? "احتياطي" : p.preset ? "جاهز" : "مخصص"}</span>
        </div>
        <div class="inline-form">
          <button type="button" class="btn btn-secondary" data-provider-primary="${escapeHtml(p.id)}">تعيين أساسي</button>
          <button type="button" class="btn btn-secondary" data-provider-fallback="${escapeHtml(p.id)}">تعيين احتياطي</button>
          <button type="button" class="btn btn-secondary" data-provider-edit="${escapeHtml(p.id)}">تعديل</button>
          <button type="button" class="btn btn-secondary" data-provider-delete="${escapeHtml(p.id)}">حذف</button>
        </div>
      </div>`).join("") : '<p class="card-sub">لا توجد مزودات محفوظة.</p>';
    els.aiProviderPresets.innerHTML = providers.filter((p) => p.preset).map((p) => `<button type="button" class="btn btn-secondary" data-provider-quick="${escapeHtml(p.id)}">استخدام ${escapeHtml(p.name)}</button>`).join("");
  }

  async function loadAiProviders() {
    if (!state.isLocalConsole || !state.authorized || state.panicLocked) {
      els.aiProvidersCard?.classList.toggle("hidden", !state.isLocalConsole || state.panicLocked);
      return;
    }
    els.aiProvidersCard?.classList.remove("hidden");
    try {
      const data = await api("/api/v1/ai/providers");
      aiProviderState = { providers: data.providers || [], primary_id: data.primary_id || null, fallback_id: data.fallback_id || null };
      renderAiProviders();
    } catch (error) {
      showAiProviderNotice(error.message || "تعذر تحميل المزودين.");
    }
  }

  async function saveAiProviders() {
    if (!state.isLocalConsole || state.panicLocked) throw new Error("إعداد المزودين متاح من شاشة الكمبيوتر فقط وبعد فك Panic Lock.");
    const result = await api("/api/v1/ai/providers", {
      method: "PUT",
      body: JSON.stringify({ providers: aiProviderState.providers.map((p) => ({ ...p, api_key: "" })), primary_id: aiProviderState.primary_id, fallback_id: aiProviderState.fallback_id }),
    });
    aiProviderState = { providers: result.providers || [], primary_id: result.primary_id || null, fallback_id: result.fallback_id || null };
    renderAiProviders();
  }

  async function testAiProvider(draft) {
    const result = await api("/api/v1/ai/providers/test", { method: "POST", body: JSON.stringify(draft) });
    showAiProviderNotice(result.message || "تم الاختبار.", Boolean(result.success));
    return Boolean(result.success);
  }

  els.aiProviderList?.addEventListener("click", async (event) => {
    const button = event.target.closest("button[data-provider-primary],button[data-provider-fallback],button[data-provider-edit],button[data-provider-delete]");
    if (!button) return;
    const id = button.dataset.providerPrimary || button.dataset.providerFallback || button.dataset.providerEdit || button.dataset.providerDelete;
    const provider = aiProviderState.providers.find((p) => p.id === id);
    if (!provider) return;
    try {
      if (button.dataset.providerEdit) {
        els.aiProviderId.value = provider.id;
        els.aiProviderName.value = provider.name;
        els.aiProviderEndpoint.value = provider.endpoint;
        els.aiProviderModel.value = provider.model;
        els.aiProviderKey.value = "";
        els.aiProviderName.focus();
      } else if (button.dataset.providerDelete) {
        aiProviderState.providers = aiProviderState.providers.filter((p) => p.id !== id);
        if (aiProviderState.primary_id === id) aiProviderState.primary_id = null;
        if (aiProviderState.fallback_id === id) aiProviderState.fallback_id = null;
        await saveAiProviders();
      } else {
        if (button.dataset.providerPrimary) aiProviderState.primary_id = id;
        if (button.dataset.providerFallback) aiProviderState.fallback_id = id;
        await saveAiProviders();
      }
    } catch (error) { showAiProviderNotice(error.message || "تعذر تحديث المزود."); }
  });

  els.aiProviderPresets?.addEventListener("click", async (event) => {
    const button = event.target.closest("[data-provider-quick]");
    if (!button) return;
    aiProviderState.primary_id = button.dataset.providerQuick;
    try { await saveAiProviders(); showAiProviderNotice("تم تعيين المزود الأساسي.", true); }
    catch (error) { showAiProviderNotice(error.message || "تعذر تعيين المزود."); }
  });

  els.aiProviderForm?.addEventListener("submit", async (event) => {
    event.preventDefault();
    const draft = providerDraftFromForm();
    const prior = aiProviderState.providers.find((p) => p.id === draft.id);
    const id = draft.id || `custom-${Date.now()}`;
    const updated = { ...prior, ...draft, id, has_key: Boolean(draft.api_key) || Boolean(prior?.has_key), preset: draft.preset };
    const index = aiProviderState.providers.findIndex((p) => p.id === id);
    if (index < 0) aiProviderState.providers.push(updated); else aiProviderState.providers[index] = updated;
    if (!aiProviderState.primary_id) aiProviderState.primary_id = id;
    try {
      await saveAiProviders();
      const success = await testAiProvider({ ...draft, id });
      if (success) { els.aiProviderForm.reset(); els.aiProviderId.value = ""; }
    } catch (error) { showAiProviderNotice(error.message || "تعذر حفظ المزود."); }
  });

  els.aiProviderTestBtn?.addEventListener("click", async () => {
    try { await testAiProvider(providerDraftFromForm()); }
    catch (error) { showAiProviderNotice(error.message || "تعذر اختبار المزود."); }
  });

  els.aiProviderSelectionSave?.addEventListener("click", async () => {
    aiProviderState.primary_id = els.aiProviderPrimary.value || null;
    aiProviderState.fallback_id = els.aiProviderFallback.value || null;
    try { await saveAiProviders(); showAiProviderNotice("تم حفظ الأساسي والاحتياطي.", true); }
    catch (error) { showAiProviderNotice(error.message || "تعذر حفظ الاختيار."); }
  });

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
      failed: "فشل",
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
    } catch (err) {
      showToast(`مقدرناش ننسخ تلقائي: ${err.message}`);
    }
  });

  els.copyPairCodeBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.pairCodeText.textContent);
      showToast("اتنسخ رمز الإقران");
    } catch (err) {
      showToast(`مقدرناش ننسخ تلقائي: ${err.message}`);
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
  els.exportTelemetryCsvBtn.addEventListener("click", () => downloadTelemetryExport("csv"));
  els.exportTelemetryJsonBtn.addEventListener("click", () => downloadTelemetryExport("json"));

  async function downloadTelemetryExport(format) {
    const btn = format === "csv" ? els.exportTelemetryCsvBtn : els.exportTelemetryJsonBtn;
    btn.disabled = true;
    try {
      const res = await fetch(`/api/v1/telemetry/export?format=${format}`, {
        credentials: "same-origin",
        headers: { Accept: format === "csv" ? "text/csv" : "application/json" },
      });
      if (!res.ok) {
        const envelope = await res.json().catch(() => null);
        const data = envelope && envelope.data;
        if (res.status === 401) {
          state.authorized = false;
          clearPrivateUi();
          els.pairOverlay.classList.remove("hidden");
        } else if (res.status === 503 && data && data.code === "PANIC_LOCKED") {
          state.panicLocked = true;
          showPanicOverlay();
        }
        throw new Error((data && data.message) || `HTTP ${res.status}`);
      }
      const blob = await res.blob();
      const objectUrl = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = objectUrl;
      link.download = format === "csv" ? "jisr-telemetry.csv" : "jisr-telemetry.json";
      document.body.appendChild(link);
      link.click();
      link.remove();
      window.setTimeout(() => URL.revokeObjectURL(objectUrl), 1000);
      showToast("تم تصدير بيانات الأداء بنجاح");
    } catch (err) {
      showToast(`خطأ: ${err.message}`);
    } finally {
      btn.disabled = false;
    }
  }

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
  // Wave 2 & 4B: Jisr Audio Hub (`AudioWorklet` + Pure-Rust IMA-ADPCM + HUD)
  // =========================================================================

  const JS_IMA_INDEX_TABLE = new Int8Array([-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8]);
  const JS_IMA_STEP_TABLE = new Uint16Array([
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
  ]);

  function decodeAdpcmFallback(packetBytes) {
    if (!packetBytes || packetBytes.length < 4) return null;
    const ch = packetBytes[0] === 1 ? 1 : 2;
    const frames = packetBytes[2] | (packetBytes[3] << 8);
    if (frames <= 0) return { int16: new Int16Array(0), channels: ch };
    const headerEnd = 4 + ch * 4;
    if (packetBytes.length < headerEnd) return null;
    const view = new DataView(packetBytes.buffer, packetBytes.byteOffset, packetBytes.byteLength);
    const states = [
      { pred: view.getInt16(4, true), index: Math.min(88, packetBytes[6]) },
      ch === 2 ? { pred: view.getInt16(8, true), index: Math.min(88, packetBytes[10]) } : { pred: 0, index: 0 },
    ];
    const step = (nib, st) => {
      const s = JS_IMA_STEP_TABLE[st.index];
      let d = s >> 3;
      if (nib & 4) d += s;
      if (nib & 2) d += s >> 1;
      if (nib & 1) d += s >> 2;
      let p = st.pred + (nib & 8 ? -d : d);
      if (p > 32767) p = 32767;
      else if (p < -32768) p = -32768;
      st.pred = p;
      st.index = Math.max(0, Math.min(88, st.index + JS_IMA_INDEX_TABLE[nib & 0x0f]));
      return p;
    };
    const out = new Int16Array(frames * ch);
    out[0] = states[0].pred;
    if (ch === 2) {
      out[1] = states[1].pred;
      for (let f = 1; f < frames; f++) {
        const b = packetBytes[headerEnd + f - 1];
        out[f * 2] = step(b & 0x0f, states[0]);
        out[f * 2 + 1] = step((b >> 4) & 0x0f, states[1]);
      }
    } else {
      let idx = 1;
      let off = headerEnd;
      while (idx < frames && off < packetBytes.length) {
        const b = packetBytes[off++];
        out[idx++] = step(b & 0x0f, states[0]);
        if (idx < frames) out[idx++] = step((b >> 4) & 0x0f, states[0]);
      }
    }
    return { int16: out, channels: ch };
  }

  class JisrAudioPlayer {
    constructor() {
      this.ctx = null;
      this.gainNode = null;
      this.workletNode = null;
      this.mediaStreamDest = null;
      this.audioSinkEl = null;
      this.mediaElementActive = false;
      this.workletLoaded = false;
      this.ws = null;
      this.wakeLock = null;
      this.playing = false;
      this.paused = false;
      this.engine = "idle";
      this.sampleRate = 48000;
      this.channels = 2;
      this.gain = 1.0;
      this.nextPlayTime = 0;
      this.fallbackEnvelope = null;
      this.fallbackFadeAt = null;
      this.targetLeadSec = 0.025;
      this.maxDriftSec = 0.075;
      this.fallbackDrops = 0;
      this._onForeground = () => this.handleForegroundResume();
      document.addEventListener("visibilitychange", this._onForeground);
      window.addEventListener("pageshow", this._onForeground);
      window.addEventListener("focus", this._onForeground);
      this.updateSecureNotice();
    }

    updateSecureNotice() {
      const insecure = !window.isSecureContext;
      if (els.audioInsecureNotice) {
        els.audioInsecureNotice.classList.toggle("hidden", !insecure);
      }
    }

    ensureAudioSinkElement() {
      if (this.audioSinkEl) return this.audioSinkEl;
      let el = els.audioSinkEl || document.getElementById("audioRelaySink");
      if (!el) {
        el = document.createElement("audio");
        el.id = "audioRelaySink";
        el.setAttribute("playsinline", "");
        el.setAttribute("webkit-playsinline", "");
        el.setAttribute("aria-hidden", "true");
        el.className = "audio-sink";
        el.preload = "none";
        document.body.appendChild(el);
        els.audioSinkEl = el;
      }
      this.audioSinkEl = el;
      return el;
    }

    useDirectOutputSync() {
      if (!this.ctx || !this.gainNode) return;
      this.mediaElementActive = false;
      try {
        this.gainNode.disconnect();
      } catch (err) {
        console.debug("gain disconnect:", err);
      }
      try {
        this.gainNode.connect(this.ctx.destination);
      } catch (err) {
        console.debug("gain direct connect:", err);
      }
    }

    ensureMediaOutputSync() {
      if (!this.ctx || !this.gainNode) return false;
      if (typeof this.ctx.createMediaStreamDestination !== "function") {
        this.useDirectOutputSync();
        return false;
      }
      try {
        if (!this.mediaStreamDest) {
          this.mediaStreamDest = this.ctx.createMediaStreamDestination();
        }
        const sink = this.ensureAudioSinkElement();
        if (!sink) {
          this.useDirectOutputSync();
          return false;
        }
        if (sink.srcObject !== this.mediaStreamDest.stream) {
          sink.srcObject = this.mediaStreamDest.stream;
        }
        try {
          this.gainNode.disconnect();
        } catch (err) {
          console.debug("gain disconnect media:", err);
        }
        this.gainNode.connect(this.mediaStreamDest);
        this.mediaElementActive = true;
        return true;
      } catch (err) {
        console.debug("media stream destination fallback:", err);
        this.useDirectOutputSync();
        return false;
      }
    }

    playAudioSinkSync() {
      if (!this.mediaElementActive || !this.audioSinkEl) return;
      try {
        this.audioSinkEl.muted = false;
        this.audioSinkEl.volume = 1;
        const playResult = this.audioSinkEl.play();
        if (playResult && typeof playResult.catch === "function") {
          playResult.catch((err) => {
            console.debug("audio sink play fallback:", err);
            this.useDirectOutputSync();
          });
        }
      } catch (err) {
        console.debug("audio sink play error:", err);
        this.useDirectOutputSync();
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
        this.mediaStreamDest = null;
        this.audioSinkEl = null;
        this.mediaElementActive = false;
        this.workletLoaded = false;
        this.ctx.onstatechange = () => {
          if (
            this.playing &&
            !this.paused &&
            this.ctx &&
            this.ctx.state === "suspended" &&
            document.visibilityState === "visible"
          ) {
            this.ctx.resume().catch((err) => console.debug("audio statechange resume:", err));
          }
        };
      }
      if (!this.mediaElementActive) {
        this.ensureMediaOutputSync();
      }
      if (this.ctx.state === "suspended") {
        this.ctx.resume().catch((err) => console.debug("audio resume:", err));
      }
      return this.ctx;
    }

    handleForegroundResume() {
      if (!this.playing || this.paused || !this.ctx) return;
      if (document.visibilityState !== "visible") return;
      if (this.ctx.state !== "running") {
        this.ctx.resume().catch((err) => console.debug("audio foreground resume:", err));
      }
      this.playAudioSinkSync();
    }

    setMediaSessionPlaybackState(stateName) {
      if (!("mediaSession" in navigator)) return;
      try {
        navigator.mediaSession.playbackState = stateName;
      } catch (err) {
        console.debug("mediaSession state:", err);
      }
    }

    configureMediaSessionHandlers() {
      if (!("mediaSession" in navigator)) return;
      const handlers = {
        play: () => this.resumePlayback(),
        pause: () => this.pausePlayback(),
        stop: () => this.stop(true),
      };
      for (const [action, handler] of Object.entries(handlers)) {
        try {
          navigator.mediaSession.setActionHandler(action, handler);
        } catch (err) {
          console.debug(`mediaSession ${action}:`, err);
        }
      }
    }

    setupMediaSession() {
      if (!("mediaSession" in navigator) || typeof MediaMetadata === "undefined") return;
      try {
        navigator.mediaSession.metadata = new MediaMetadata({
          title: "جِسر — بث صوت الكمبيوتر",
          artist: "بث مباشر من الكمبيوتر",
          album: "Jisr Audio Hub",
        });
        this.configureMediaSessionHandlers();
        this.setMediaSessionPlaybackState("playing");
      } catch (err) {
        console.debug("mediaSession:", err);
      }
    }

    pausePlayback() {
      if (!this.playing) return;
      this.paused = true;
      this.resetFallback();
      if (this.ctx && this.ctx.state === "running") {
        this.ctx.suspend().catch((err) => console.debug("audio pause suspend:", err));
      }
      if (this.audioSinkEl) {
        try {
          this.audioSinkEl.pause();
        } catch (err) {
          console.debug("audio sink pause:", err);
        }
      }
      this.setMediaSessionPlaybackState("paused");
      this.renderUi();
    }

    resumePlayback() {
      if (!this.playing) {
        this.startFromClick();
        return;
      }
      this.paused = false;
      if (this.ctx && this.ctx.state !== "running") {
        this.ctx.resume().catch((err) => console.debug("audio resume playback:", err));
      }
      if (this.workletNode) {
        try {
          this.workletNode.port.postMessage({ type: "reset" });
        } catch (err) {
          console.debug("worklet reset on resume:", err);
        }
      }
      this.playAudioSinkSync();
      this.setMediaSessionPlaybackState("playing");
      this.renderUi();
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

    async acquireWakeLockAndMediaSession() {
      this.setupMediaSession();
      if (navigator.wakeLock && navigator.wakeLock.request) {
        try {
          this.wakeLock = await navigator.wakeLock.request("screen");
        } catch (err) {
          console.debug("wakeLock unavailable:", err);
        }
      }
    }

    releaseWakeLockAndMediaSession() {
      if (this.wakeLock) {
        const wl = this.wakeLock;
        this.wakeLock = null;
        wl.release().catch((err) => console.debug("wakeLock release:", err));
      }
      if ("mediaSession" in navigator) {
        try {
          navigator.mediaSession.metadata = null;
          navigator.mediaSession.playbackState = "none";
        } catch (err) {
          console.debug("mediaSession reset:", err);
        }
      }
    }

    async startFromClick() {
      this.updateSecureNotice();
      const ctx = this.ensureAudioContextSync();
      this.paused = false;
      this.playAudioSinkSync();
      this.setupMediaSession();
      const canWorklet = Boolean(
        window.isSecureContext && typeof AudioWorkletNode !== "undefined" && ctx.audioWorklet
      );

      this.playing = true;
      this.engine = canWorklet ? "worklet" : "fallback";
      this.resetFallback();
      this.fallbackDrops = 0;
      this.renderUi();

      try {
        if (canWorklet) {
          if (!this.workletLoaded) {
            await ctx.audioWorklet.addModule(WORKLET_URL);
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
            if (msg && msg.type === "telemetry") {
              if (els.audioLatencyBadge) {
                els.audioLatencyBadge.textContent = `${msg.bufferedMs} ms`;
              }
              if (els.audioWorkletBufVal) {
                els.audioWorkletBufVal.textContent = `${msg.bufferedMs} ms`;
              }
              if (els.audioVuFill && typeof msg.vuLevel === "number") {
                els.audioVuFill.style.width = `${msg.vuLevel}%`;
                if (els.audioVuPct) els.audioVuPct.textContent = `${msg.vuLevel}%`;
              }
            }
          };
          this.workletNode.connect(this.gainNode);
        }

        const st = await api("/api/v1/audio/status", {
          method: "POST",
          body: JSON.stringify({ enabled: true }),
        });
        applyAudioStatusUi(st);

        if (!this.playing) return;
        const ws = await openAuthenticatedWs("/ws/audio");
        ws.binaryType = "arraybuffer";
        this.ws = ws;
        this.acquireWakeLockAndMediaSession();

        ws.onmessage = (ev) => {
          if (!this.playing || this.ws !== ws) return;
          if (typeof ev.data === "string") {
            try {
              const msg = JSON.parse(ev.data);
              if (msg.type === "meta") {
                this.sampleRate = Number(msg.sample_rate) || 48000;
                this.channels = msg.channels === 1 ? 1 : 2;
                const tLead = Number(msg.target_lead_ms) || 25;
                const mLead = Number(msg.max_lead_ms) || 75;
                if (this.targetLeadSec !== tLead / 1000) this.resetFallback();
                this.targetLeadSec = tLead / 1000;
                this.maxDriftSec = mLead / 1000;
                applyAudioStatusUi(msg);
                if (this.workletNode) {
                  this.workletNode.port.postMessage({
                    type: "meta",
                    sampleRate: this.sampleRate,
                    channels: this.channels,
                    targetLeadMs: tLead,
                    maxLeadMs: mLead,
                  });
                }
              } else if (msg.type === "stats") {
                if (els.audioBitrateVal && typeof msg.bitrate_kbps === "number") {
                  els.audioBitrateVal.textContent = `${msg.bitrate_kbps.toFixed(1)} KB/s`;
                }
                if (els.audioDroppedVal && typeof msg.dropped_frames === "number") {
                  els.audioDroppedVal.textContent = String(msg.dropped_frames + this.fallbackDrops);
                }
                if (!this.workletNode && els.audioVuFill && typeof msg.vu_level === "number") {
                  els.audioVuFill.style.width = `${msg.vu_level}%`;
                  if (els.audioVuPct) els.audioVuPct.textContent = `${msg.vu_level}%`;
                }
              } else if (msg.type === "error") {
                showToast(msg.message || "تعذر تشغيل بث الصوت");
                this.stop(false);
              }
            } catch (err) {
              console.warn("audio control frame:", err);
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
        if (err && err.code === "FEEDBACK_LOOP_BLOCKED" && els.micLoopGuardNotice) {
          els.micLoopGuardText.textContent = err.message;
          els.micLoopGuardNotice.classList.remove("hidden");
        }
        showToast(`تعذر تشغيل Audio Hub: ${err.message}`);
        this.stop(false);
      }
    }

    resetFallback() {
      // Detach the entire queue, including sources scheduled before a pause.
      if (this.fallbackEnvelope) this.fallbackEnvelope.disconnect();
      this.fallbackEnvelope = null;
      this.fallbackFadeAt = null;
      this.nextPlayTime = 0;
    }

    scheduleFallbackPcm(arrayBuffer) {
      if (!this.ctx || !this.gainNode || this.paused || this.ctx.state !== "running") return;
      // A Wi-Fi burst can fill the queue in one event loop turn. Never rewind
      // the start time over sources that Web Audio has already scheduled.
      if (this.nextPlayTime - this.ctx.currentTime > this.maxDriftSec) {
        this.fallbackDrops += 1;
        this.fallbackFadeAt = null;
        return;
      }
      const u8 = new Uint8Array(arrayBuffer);
      let int16;
      let channels = this.channels === 1 ? 1 : 2;
      if (u8.length >= 4 && u8[0] === 0x4a && u8[1] === 0x41) {
        if (u8[2] === 1) {
          const decoded = decodeAdpcmFallback(u8.subarray(4));
          if (!decoded) return;
          int16 = decoded.int16;
          channels = decoded.channels;
        } else {
          const count = Math.floor((arrayBuffer.byteLength - 4) / 2);
          int16 = new Int16Array(arrayBuffer, 4, count);
        }
      } else {
        int16 = new Int16Array(arrayBuffer);
      }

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

      if (!this.fallbackEnvelope) {
        this.fallbackEnvelope = this.ctx.createGain();
        this.fallbackEnvelope.connect(this.gainNode);
      }
      const envelope = this.fallbackEnvelope.gain;
      const now = this.ctx.currentTime;
      const fade = Math.min(0.003, audioBuf.duration / 2);
      if (this.nextPlayTime < now + fade) {
        this.nextPlayTime = now + this.targetLeadSec;
        this.fallbackFadeAt = null;
      }

      // Leave a short fade at the tail until the next contiguous packet arrives.
      // During normal playback the gain stays flat across packet boundaries.
      if (this.fallbackFadeAt !== null) {
        envelope.cancelScheduledValues(this.fallbackFadeAt);
      } else {
        envelope.setValueAtTime(0, this.nextPlayTime);
        envelope.linearRampToValueAtTime(1, this.nextPlayTime + fade);
      }
      const end = this.nextPlayTime + audioBuf.duration;
      this.fallbackFadeAt = end - fade;
      envelope.setValueAtTime(1, this.fallbackFadeAt);
      envelope.linearRampToValueAtTime(0, end);

      const src = this.ctx.createBufferSource();
      src.buffer = audioBuf;
      src.connect(this.fallbackEnvelope);
      src.start(this.nextPlayTime);
      this.nextPlayTime = end;

      const ms = Math.max(0, Math.round((this.nextPlayTime - now) * 1000));
      if (els.audioLatencyBadge) els.audioLatencyBadge.textContent = `${ms} ms`;
      if (els.audioWorkletBufVal) els.audioWorkletBufVal.textContent = `${ms} ms`;
    }

    async stop(notifyServer = true) {
      this.playing = false;
      this.paused = false;
      this.resetFallback();
      this.releaseWakeLockAndMediaSession();

      if (this.audioSinkEl) {
        try {
          this.audioSinkEl.pause();
        } catch (err) {
          console.debug("audio sink stop:", err);
        }
      }

      if (this.ws) {
        const ws = this.ws;
        this.ws = null;
        try {
          ws.close();
        } catch (err) {
          console.debug("audio ws close:", err);
        }
      }

      if (this.workletNode) {
        try {
          this.workletNode.port.postMessage({ type: "reset" });
          this.workletNode.disconnect();
        } catch (err) {
          console.debug("worklet disconnect:", err);
        }
        this.workletNode = null;
      }

      if (this.ctx && this.ctx.state === "running") {
        this.ctx.suspend().catch((err) => console.debug("audio stop suspend:", err));
      }

      this.engine = "idle";
      this.renderUi();

      if (notifyServer && state.authorized && !state.panicLocked) {
        try {
          const st = await api("/api/v1/audio/status", {
            method: "POST",
            body: JSON.stringify({ enabled: false }),
          });
          applyAudioStatusUi(st);
        } catch (err) {
          console.debug("audio status disable:", err);
        }
      }
    }

    renderUi() {
      if (els.audioRelayBtnText) {
        els.audioRelayBtnText.textContent = this.playing
          ? this.paused
            ? "استكمال بث الصوت"
            : "إيقاف بث الصوت"
          : "تشغيل بث الصوت";
      }
      if (els.audioRelayToggleBtn) {
        const danger = this.playing && !this.paused;
        els.audioRelayToggleBtn.classList.toggle("btn-danger-outline", danger);
        els.audioRelayToggleBtn.classList.toggle("btn-selected", !danger);
      }
      if (els.audioEngineBadge) {
        if (!this.playing) {
          els.audioEngineBadge.textContent = window.isSecureContext ? "WORKLET READY" : "COMPAT READY";
        } else if (this.paused) {
          els.audioEngineBadge.textContent = "PAUSED";
        } else {
          els.audioEngineBadge.textContent = this.engine === "worklet" ? "WORKLET" : "SCHEDULER";
        }
      }
      if (!this.playing) {
        if (els.audioLatencyBadge) els.audioLatencyBadge.textContent = "-- ms";
        if (els.audioWorkletBufVal) els.audioWorkletBufVal.textContent = "-- ms";
        if (els.audioBitrateVal) els.audioBitrateVal.textContent = "0.0 KB/s";
        if (els.audioVuFill) els.audioVuFill.style.width = "0%";
        if (els.audioVuPct) els.audioVuPct.textContent = "0%";
      }
    }
  }

  audioPlayer = new JisrAudioPlayer();

  function applyAudioStatusUi(st) {
    if (!st) return;
    state.audioRelayEnabled = Boolean(st.enabled);
    if (els.audioAutoDimToggle && typeof st.auto_dim === "boolean") {
      els.audioAutoDimToggle.checked = st.auto_dim;
    }
    if (st.codec) {
      document.querySelectorAll("[data-audio-codec]").forEach((b) => {
        b.classList.toggle("active", b.dataset.audioCodec === st.codec);
      });
    }
    if (st.latency_preset) {
      document.querySelectorAll("[data-audio-preset]").forEach((b) => {
        b.classList.toggle("active", b.dataset.audioPreset === st.latency_preset);
      });
    }
    if (st.speaker_mode) {
      document.querySelectorAll("[data-speaker-mode]").forEach((b) => {
        b.classList.toggle("active", b.dataset.speakerMode === st.speaker_mode);
      });
    }
    if (els.audioDeviceSelect && typeof st.selected_device === "string") {
      els.audioDeviceSelect.value = st.selected_device || "";
    }
    if (els.audioDroppedVal && typeof st.dropped_frames === "number") {
      els.audioDroppedVal.textContent = String(st.dropped_frames);
    }
  }

  async function refreshAudioDevices() {
    if (!state.authorized || state.panicLocked) return;
    try {
      const data = await api("/api/v1/audio/devices");
      if (els.audioDeviceSelect && Array.isArray(data.capture_devices)) {
        const cur = els.audioDeviceSelect.value;
        els.audioDeviceSelect.innerHTML =
          `<option value="">الافتراضي للنظام (System Default)</option>` +
          data.capture_devices
            .map(
              (d) =>
                `<option value="${escapeHtml(d.name)}">${escapeHtml(d.name)}${d.is_default ? " ★" : ""}${d.is_virtual ? " [Virtual]" : ""}</option>`
            )
            .join("");
        if (cur) els.audioDeviceSelect.value = cur;
      }
      if (els.micDeviceSelect && Array.isArray(data.uplink_devices)) {
        const curMic = els.micDeviceSelect.value;
        els.micDeviceSelect.innerHTML =
          `<option value="">تلقائي (VB-Cable / الافتراضي)</option>` +
          data.uplink_devices
            .map(
              (d) =>
                `<option value="${escapeHtml(d.name)}">${d.is_virtual ? "[Virtual Mic Cable] " : ""}${escapeHtml(d.name)}</option>`
            )
            .join("");
        if (curMic) els.micDeviceSelect.value = curMic;
      }
      if (els.micVirtualNotice) {
        els.micVirtualNotice.classList.toggle("hidden", Boolean(data.virtual_cable_detected));
      }
    } catch (err) {
      console.debug("audio devices:", err);
    }
  }

  async function refreshAudioStatus() {
    if (!state.authorized || state.panicLocked) return;
    try {
      const st = await api("/api/v1/audio/status");
      applyAudioStatusUi(st);
      audioPlayer.updateSecureNotice();
      audioPlayer.renderUi();
    } catch (err) {
      console.debug("audio status:", err);
    }
  }

  async function updateAudioConfig(patch, toastMsg) {
    try {
      if (els.micLoopGuardNotice) els.micLoopGuardNotice.classList.add("hidden");
      const st = await api("/api/v1/audio/status", {
        method: "POST",
        body: JSON.stringify(patch),
      });
      applyAudioStatusUi(st);
      if (toastMsg) showToast(toastMsg);
    } catch (err) {
      if (err && err.code === "FEEDBACK_LOOP_BLOCKED" && els.micLoopGuardNotice) {
        els.micLoopGuardText.textContent = err.message;
        els.micLoopGuardNotice.classList.remove("hidden");
      }
      showToast(`تعذر التحديث: ${err.message}`);
      refreshAudioStatus();
    }
  }

  if (els.audioDevicesRefreshBtn) {
    els.audioDevicesRefreshBtn.addEventListener("click", async () => {
      await refreshAudioDevices();
      showToast("تم تحديث قائمة أجهزة الصوت");
    });
  }

  if (els.audioDeviceSelect) {
    els.audioDeviceSelect.addEventListener("change", () => {
      updateAudioConfig({ device_name: els.audioDeviceSelect.value || "default" }, "تم تغيير مصدر التقاط الصوت");
    });
  }

  document.querySelectorAll("[data-audio-codec]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const c = btn.dataset.audioCodec;
      updateAudioConfig({ codec: c }, c === "adpcm" ? "اتفعّل ضغط ADPCM 4:1 للـ Wi-Fi" : "اتفعّل وضع PCM الخام للـ USB");
    });
  });

  document.querySelectorAll("[data-audio-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const p = btn.dataset.audioPreset;
      updateAudioConfig({ latency_preset: p }, `تم ضبط زمن التأخير: ${p}`);
    });
  });

  document.querySelectorAll("[data-speaker-mode]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const m = btn.dataset.speakerMode;
      updateAudioConfig({ speaker_mode: m }, "تم تحديث وضع سماعة الكمبيوتر");
    });
  });

  if (els.audioRelayToggleBtn) {
    els.audioRelayToggleBtn.addEventListener("click", () => {
      if (audioPlayer.playing) {
        if (audioPlayer.paused) {
          audioPlayer.resumePlayback();
        } else {
          audioPlayer.stop(true);
        }
      } else {
        audioPlayer.startFromClick();
      }
    });
  }

  if (els.audioAutoDimToggle) {
    els.audioAutoDimToggle.addEventListener("change", () => {
      updateAudioConfig(
        { speaker_mode: els.audioAutoDimToggle.checked ? "dim_1_percent" : "keep" },
        els.audioAutoDimToggle.checked ? "اتفعّل تخفيض سماعة الكمبيوتر لـ 1%" : "رجعنا صوت سماعة الكمبيوتر"
      );
    });
  }

  if (els.audioGainRange) {
    els.audioGainRange.addEventListener("input", () => {
      audioPlayer.setGainPercent(els.audioGainRange.value);
    });
  }

  // =========================================================================
  // Wave 4B: Zero-Ghost-Mic Tablet -> PC Virtual Mic Uplink
  // =========================================================================

  class JisrMicUplink {
    constructor() {
      this.active = false;
      this.selfTesting = false;
      this.mode = "off"; // off | ptt | live
      this.muted = false;
      this.sampleRate = 48000;
      this.ctx = null;
      this.stream = null;
      this.sourceNode = null;
      this.workletNode = null;
      this.workletLoaded = false;
      this.ws = null;
      this.updateSecureUi();
    }

    updateSecureUi() {
      const insecure = !window.isSecureContext || !navigator.mediaDevices || !navigator.mediaDevices.getUserMedia;
      if (els.micInsecureNotice) {
        els.micInsecureNotice.classList.toggle("hidden", !insecure);
      }
    }

    setLiveIndicators(isLive, labelText) {
      if (els.hdrMicLivePill) {
        els.hdrMicLivePill.classList.toggle("hidden", !isLive);
      }
      if (els.micLiveBadge) {
        els.micLiveBadge.textContent = labelText || (isLive ? "MIC LIVE" : "OFF");
        els.micLiveBadge.classList.toggle("is-live-mic", isLive);
      }
      if (els.micLiveToggleBtn) {
        els.micLiveToggleBtn.textContent = this.active && this.mode === "live"
          ? "إيقاف المايك فوراً"
          : "تشغيل البث المباشر (Live)";
        els.micLiveToggleBtn.classList.toggle("btn-danger-outline", this.active && this.mode === "live");
      }
      if (els.micPttBtn) {
        els.micPttBtn.classList.toggle("is-live", this.active && this.mode === "ptt");
      }
      if (!isLive) {
        if (els.micVuFill) els.micVuFill.style.width = "0%";
        if (els.micVuPct) els.micVuPct.textContent = "0%";
      }
    }

    async refreshStatus() {
      if (!state.authorized || state.panicLocked) return;
      try {
        const st = await api("/api/v1/mic/status");
        this.muted = Boolean(st.muted);
        if (els.micMuteBtn) {
          els.micMuteBtn.classList.toggle("btn-danger-outline", this.muted);
          els.micMuteBtn.textContent = this.muted ? "إلغاء الكتم" : "كتم فوري (Mute)";
        }
        if (els.micDeviceSelect && typeof st.target_device === "string" && st.target_device) {
          els.micDeviceSelect.value = st.target_device;
        }
        if (els.micVirtualNotice) {
          els.micVirtualNotice.classList.toggle("hidden", Boolean(st.virtual_cable_detected));
        }
      } catch (err) {
        console.debug("mic status:", err);
      }
    }

    async updateConfig(patch) {
      try {
        if (els.micLoopGuardNotice) els.micLoopGuardNotice.classList.add("hidden");
        const st = await api("/api/v1/mic/status", {
          method: "POST",
          body: JSON.stringify(patch),
        });
        this.muted = Boolean(st.muted);
        if (els.micMuteBtn) {
          els.micMuteBtn.classList.toggle("btn-danger-outline", this.muted);
          els.micMuteBtn.textContent = this.muted ? "إلغاء الكتم" : "كتم فوري (Mute)";
        }
      } catch (err) {
        if (err && err.code === "FEEDBACK_LOOP_BLOCKED" && els.micLoopGuardNotice) {
          els.micLoopGuardText.textContent = err.message;
          els.micLoopGuardNotice.classList.remove("hidden");
        }
        showToast(`تعذر ضبط المايك: ${err.message}`);
      }
    }

    teardownAudioGraph() {
      if (this.workletNode) {
        try {
          this.workletNode.port.postMessage({ type: "stop" });
          this.workletNode.disconnect();
        } catch (err) {
          console.debug("mic worklet disconnect:", err);
        }
        this.workletNode = null;
      }
      if (this.sourceNode) {
        try {
          this.sourceNode.disconnect();
        } catch (err) {
          console.debug("mic source disconnect:", err);
        }
        this.sourceNode = null;
      }
      if (this.stream) {
        this.stream.getTracks().forEach((t) => {
          try {
            t.stop();
          } catch (err) {
            console.debug("mic track stop:", err);
          }
        });
        this.stream = null;
      }
      if (this.ws) {
        const ws = this.ws;
        this.ws = null;
        try {
          ws.close();
        } catch (err) {
          console.debug("mic ws close:", err);
        }
      }
    }

    forceStopLocal() {
      this.active = false;
      this.selfTesting = false;
      this.mode = "off";
      this.teardownAudioGraph();
      this.setLiveIndicators(false, "OFF");
    }

    async stop(notifyServer = true) {
      this.forceStopLocal();
      if (els.micSelfTestResult) {
        els.micSelfTestResult.textContent = "الحالة: المايك مقفول ولا يسجل أي صوت (Zero-Ghost-Mic).";
      }
      if (notifyServer && state.authorized && !state.panicLocked) {
        try {
          await api("/api/v1/mic/status", {
            method: "POST",
            body: JSON.stringify({ enabled: false }),
          });
        } catch (err) {
          console.debug("mic disable:", err);
        }
      }
    }

    async startCapture(modeName) {
      this.updateSecureUi();
      if (!window.isSecureContext || !navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
        showToast("الميكروفون يتطلب اتصالاً آمناً (127.0.0.1 عبر USB أو HTTPS)");
        return;
      }
      if (this.active || this.selfTesting) {
        await this.stop(true);
      }

      this.active = true;
      this.mode = modeName;
      this.setLiveIndicators(true, modeName === "ptt" ? "PTT LIVE" : "MIC LIVE");

      try {
        const AudioCtx = window.AudioContext || window.webkitAudioContext;
        if (!this.ctx || this.ctx.state === "closed") {
          this.ctx = new AudioCtx({ latencyHint: "interactive" });
          this.workletLoaded = false;
        }
        if (this.ctx.state === "suspended") {
          await this.ctx.resume();
        }
        if (!this.workletLoaded) {
          await this.ctx.audioWorklet.addModule(WORKLET_URL);
          this.workletLoaded = true;
        }

        const stream = await navigator.mediaDevices.getUserMedia({
          audio: {
            channelCount: 1,
            echoCancellation: true,
            noiseSuppression: true,
            autoGainControl: false,
          },
          video: false,
        });
        if (!this.active) {
          stream.getTracks().forEach((t) => t.stop());
          return;
        }
        this.stream = stream;

        this.sampleRate = Number(els.micRateSelect ? els.micRateSelect.value : 48000) || 48000;
        const gainVal = Number(els.micGainRange ? els.micGainRange.value : 1.0) || 1.0;
        const gateVal = (Number(els.micGateRange ? els.micGateRange.value : 1.5) || 0) / 100.0;
        const targetDev = els.micDeviceSelect ? els.micDeviceSelect.value || "default" : "default";

        if (els.micLoopGuardNotice) els.micLoopGuardNotice.classList.add("hidden");
        await api("/api/v1/mic/status", {
          method: "POST",
          body: JSON.stringify({
            enabled: true,
            mode: modeName,
            sample_rate: this.sampleRate,
            gain: gainVal,
            noise_gate: gateVal,
            target_device: targetDev,
          }),
        });
        if (!this.active) return;

        const ws = await openAuthenticatedWs("/ws/mic");
        ws.binaryType = "arraybuffer";
        this.ws = ws;

        ws.onmessage = (ev) => {
          if (!this.active || typeof ev.data !== "string") return;
          try {
            const msg = JSON.parse(ev.data);
            if (msg.type === "vu" && typeof msg.vu_level === "number") {
              if (els.micVuFill) els.micVuFill.style.width = `${msg.vu_level}%`;
              if (els.micVuPct) els.micVuPct.textContent = `${msg.vu_level}%`;
            } else if (msg.type === "error") {
              showToast(msg.message || "تم إيقاف المايك");
              this.stop(false);
            }
          } catch (err) {
            console.warn("mic ws parse:", err);
          }
        };
        ws.onclose = () => {
          if (this.ws === ws) {
            this.ws = null;
            if (this.active) this.stop(false);
          }
        };

        this.sourceNode = this.ctx.createMediaStreamSource(stream);
        this.workletNode = new AudioWorkletNode(this.ctx, "jisr-mic-worklet", {
          numberOfInputs: 1,
          numberOfOutputs: 0,
        });
        this.workletNode.port.postMessage({ type: "config", targetRate: this.sampleRate });
        this.workletNode.port.onmessage = (ev) => {
          const msg = ev.data;
          if (!this.active || !msg || msg.type !== "mic_chunk") return;
          if (this.ws && this.ws.readyState === WebSocket.OPEN) {
            this.ws.send(msg.buffer);
          }
          if (els.micVuFill && typeof msg.vuLevel === "number") {
            els.micVuFill.style.width = `${msg.vuLevel}%`;
            if (els.micVuPct) els.micVuPct.textContent = `${msg.vuLevel}%`;
          }
        };
        this.sourceNode.connect(this.workletNode);
        if (els.micSelfTestResult) {
          els.micSelfTestResult.textContent = modeName === "ptt"
            ? "بث Push-to-Talk نشط — ارفع إيدك للإيقاف الفوري."
            : "المايك شغّال بالبث المباشر للكمبيوتر (Zero-Ghost-Mic).";
        }
      } catch (err) {
        if (err && err.code === "FEEDBACK_LOOP_BLOCKED" && els.micLoopGuardNotice) {
          els.micLoopGuardText.textContent = err.message;
          els.micLoopGuardNotice.classList.remove("hidden");
        }
        showToast(`تعذر تشغيل المايك: ${err.message}`);
        await this.stop(true);
      }
    }

    async runSelfTest() {
      this.updateSecureUi();
      if (this.selfTesting) {
        await this.stop(false);
        return;
      }
      if (this.active) {
        await this.stop(true);
      }
      try {
        const res = await api("/api/v1/mic/selftest", { method: "POST", body: "{}" });
        if (els.micSelfTestResult) {
          els.micSelfTestResult.textContent = res.message || "تم فحص جهاز الخرج";
        }
        if (window.isSecureContext && navigator.mediaDevices && navigator.mediaDevices.getUserMedia) {
          const AudioCtx = window.AudioContext || window.webkitAudioContext;
          if (!this.ctx || this.ctx.state === "closed") {
            this.ctx = new AudioCtx({ latencyHint: "interactive" });
            this.workletLoaded = false;
          }
          if (this.ctx.state === "suspended") await this.ctx.resume();
          if (!this.workletLoaded) {
            await this.ctx.audioWorklet.addModule(WORKLET_URL);
            this.workletLoaded = true;
          }
          const stream = await navigator.mediaDevices.getUserMedia({ audio: true, video: false });
          this.selfTesting = true;
          this.stream = stream;
          this.setLiveIndicators(true, "SELF-TEST");
          this.sourceNode = this.ctx.createMediaStreamSource(stream);
          this.workletNode = new AudioWorkletNode(this.ctx, "jisr-mic-worklet", {
            numberOfInputs: 1,
            numberOfOutputs: 0,
          });
          this.workletNode.port.onmessage = (ev) => {
            const msg = ev.data;
            if (!this.selfTesting || !msg || msg.type !== "mic_chunk") return;
            if (els.micVuFill && typeof msg.vuLevel === "number") {
              els.micVuFill.style.width = `${msg.vuLevel}%`;
              if (els.micVuPct) els.micVuPct.textContent = `${msg.vuLevel}%`;
            }
          };
          this.sourceNode.connect(this.workletNode);
          setTimeout(() => {
            if (this.selfTesting) {
              this.stop(false);
              showToast("انتهى الفحص الذاتي للمايك بنجاح");
            }
          }, 4000);
        }
      } catch (err) {
        showToast(`فشل الفحص الذاتي: ${err.message}`);
        this.forceStopLocal();
      }
    }
  }

  micUplink = new JisrMicUplink();

  if (els.micPttBtn) {
    const startPtt = (e) => {
      e.preventDefault();
      if (!micUplink.active || micUplink.mode !== "ptt") {
        micUplink.startCapture("ptt");
      }
    };
    const endPtt = () => {
      if (micUplink.active && micUplink.mode === "ptt") {
        micUplink.stop(true);
      }
    };
    els.micPttBtn.addEventListener("pointerdown", startPtt);
    els.micPttBtn.addEventListener("pointerup", endPtt);
    els.micPttBtn.addEventListener("pointercancel", endPtt);
    els.micPttBtn.addEventListener("keydown", (e) => {
      if ((e.key === " " || e.key === "Enter") && !e.repeat) startPtt(e);
    });
    els.micPttBtn.addEventListener("keyup", (e) => {
      if (e.key === " " || e.key === "Enter") endPtt();
    });
  }

  if (els.micLiveToggleBtn) {
    els.micLiveToggleBtn.addEventListener("click", () => {
      if (micUplink.active && micUplink.mode === "live") {
        micUplink.stop(true);
      } else {
        micUplink.startCapture("live");
      }
    });
  }

  if (els.micMuteBtn) {
    els.micMuteBtn.addEventListener("click", () => {
      micUplink.updateConfig({ muted: !micUplink.muted });
    });
  }

  if (els.micSelfTestBtn) {
    els.micSelfTestBtn.addEventListener("click", () => micUplink.runSelfTest());
  }

  if (els.micDeviceSelect) {
    els.micDeviceSelect.addEventListener("change", () => {
      micUplink.updateConfig({ target_device: els.micDeviceSelect.value || "default" });
    });
  }

  if (els.micRateSelect) {
    els.micRateSelect.addEventListener("change", () => {
      const sr = Number(els.micRateSelect.value) || 48000;
      micUplink.updateConfig({ sample_rate: sr });
      if (micUplink.workletNode) {
        micUplink.workletNode.port.postMessage({ type: "config", targetRate: sr });
      }
    });
  }

  if (els.micGainRange) {
    els.micGainRange.addEventListener("input", () => {
      const g = Number(els.micGainRange.value) || 1.0;
      if (els.micGainVal) els.micGainVal.textContent = `${g.toFixed(1)}x`;
      micUplink.updateConfig({ gain: g });
    });
  }

  if (els.micGateRange) {
    els.micGateRange.addEventListener("input", () => {
      const pct = Number(els.micGateRange.value) || 0;
      if (els.micGateVal) els.micGateVal.textContent = `${pct.toFixed(1)}%`;
      micUplink.updateConfig({ noise_gate: pct / 100.0 });
    });
  }

  window.addEventListener("pagehide", () => {
    if (micUplink && micUplink.active) micUplink.stop(true);
    if (audioPlayer && audioPlayer.playing) audioPlayer.stop(true);
  });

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

  const downloadFeedback = new Map();
  let uploadHideTimer;

  function clearDownloadFeedback() {
    for (const entry of downloadFeedback.values()) clearTimeout(entry.timer);
    downloadFeedback.clear();
    els.downloadTransfers.replaceChildren();
  }

  function updateProgress(bar, status, loaded, total, finished = false) {
    if (finished || total > 0) {
      const pct = finished ? 100 : Math.min(99, Math.floor(loaded * 100 / total));
      bar.value = pct;
      status.textContent = `${pct}% · ${formatBytes(loaded)} / ${formatBytes(total)}`;
    } else {
      bar.removeAttribute("value");
      status.textContent = formatBytes(loaded);
    }
  }

  function finishDownload(id, message) {
    const entry = downloadFeedback.get(id);
    if (!entry) return;
    clearTimeout(entry.timer);
    downloadFeedback.delete(id);
    entry.row.remove();
    showToast(message);
  }

  function trackDownload(id, name) {
    const row = document.createElement("div");
    row.className = "transfer-progress";
    row.innerHTML = `<div class="sidebar-status-row">
        <strong>تنزيل · <bdi></bdi></strong><span dir="auto">جاري الاتصال…</span>
      </div><progress max="100" aria-label="تقدّم إرسال الملف من الكمبيوتر"></progress>`;
    row.querySelector("bdi").textContent = name;
    els.downloadTransfers.append(row);
    const entry = {
      row, status: row.querySelector("span"), bar: row.querySelector("progress"),
      timeout: () => finishDownload(id, "تابع حالة الملف في تنزيلات المتصفح."),
    };
    downloadFeedback.set(id, entry);
    entry.timer = setTimeout(entry.timeout, 15000);
  }

  function onDownloadProgress(msg) {
    const id = msg.transfer_id;
    const entry = downloadFeedback.get(id);
    if (!entry) return;
    if (msg.aborted) {
      finishDownload(id, "نقل الملف اتوقف. راجع الاتصال وحاول تاني.");
      return;
    }
    const done = msg.bytes_sent === msg.total_bytes;
    updateProgress(entry.bar, entry.status, msg.bytes_sent, msg.total_bytes, done);
    clearTimeout(entry.timer);
    if (done) {
      downloadFeedback.delete(id);
      entry.timer = setTimeout(() => entry.row.remove(), 2200);
      showToast("الكمبيوتر خلّص إرسال الملف. راجع تنزيلات المتصفح.");
    } else {
      entry.timer = setTimeout(entry.timeout, 30000);
    }
  }

  function downloadFile(name) {
    if (state.panicLocked) return showToast("التنزيل متوقف بسبب القفل الطارئ.");
    if (!state.authorized) return showToast("اربط الجهاز الأول عشان تنزّل الملف.");
    const link = document.createElement("a");
    link.href = `/api/v1/files/download/${encodeURIComponent(name)}`;
    link.download = name;
    if (state.filesWs?.readyState === WebSocket.OPEN) {
      const id = Array.from(crypto.getRandomValues(new Uint8Array(16)),
        (n) => n.toString(16).padStart(2, "0")).join("");
      link.search = `?transfer=${id}`;
      trackDownload(id, name);
    } else {
      showToast("تابع حالة الملف في تنزيلات المتصفح.");
    }
    document.body.append(link);
    link.click();
    link.remove();
  }

  async function openFolder(button) {
    if (state.panicLocked) return showToast("فتح المجلدات متوقف بسبب القفل الطارئ.");
    if (!state.authorized) return showToast("اربط الجهاز الأول عشان تفتح المجلد.");
    const kind = button.dataset.folder;
    const label = kind === "drops" ? "مجلد المستلم" : "مجلد الإرسال";
    button.disabled = true;
    try {
      const result = await api("/api/files/open-folder", {
        method: "POST", body: JSON.stringify(kind),
      });
      if (!result?.launched) throw new Error();
      showToast(`تم إرسال طلب فتح ${label} على الكمبيوتر.`);
    } catch (err) {
      if (state.panicLocked) showToast("فتح المجلدات متوقف بسبب القفل الطارئ.");
      else if (!state.authorized) showToast("انتهت الجلسة. اربط الجهاز تاني.");
      else if (err.code === "FOLDER_UNAVAILABLE") showToast(err.message);
      else showToast(`تعذّر فتح ${label}. راجع اتصال الكمبيوتر وحاول تاني.`);
    } finally {
      button.disabled = false;
    }
  }

  document.querySelectorAll("#filesCard [data-folder]").forEach((button) => {
    button.addEventListener("click", () => openFolder(button));
  });

  function fileDetails(file) {
    const date = (file.modified_at || "").slice(0, 16).replace("T", " ");
    return escapeHtml(formatBytes(file.size_bytes) + (date ? ` · ${date}` : ""));
  }

  function fileType(name) {
    const ext = /\.([a-z0-9]{1,8})$/i.exec(name);
    return ext ? ext[1].toUpperCase() : "ملف";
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
      els.filesDiskMeta.textContent = `متاح: \u2066${Number(cur.free_disk_gb).toFixed(1)} GB\u2069 (حد \u2066${cur.min_free_disk_gb} GB\u2069)`;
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
                <strong class="file-name"><bdi>${escapeHtml(f.name)}</bdi></strong>
                <div class="card-sub mono" dir="ltr">${fileDetails(f)}</div>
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
        els.filesSendList.innerHTML = cur.send.map((f) => `
          <div class="device-row send-file">
            <bdi class="file-type mono" dir="auto">${fileType(f.name)}</bdi>
            <div class="file-info">
              <strong class="file-name"><bdi>${escapeHtml(f.name)}</bdi></strong>
              <div class="card-sub mono" dir="ltr">${fileDetails(f)}</div>
            </div>
            <button type="button" class="btn btn-selected" aria-label="تنزيل ${escapeHtml(f.name)}">
              <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/></svg>تنزيل
            </button>
          </div>`).join("");
        els.filesSendList.querySelectorAll("button").forEach((btn, i) => {
          btn.addEventListener("click", () => downloadFile(cur.send[i].name));
        });
      }
    }
  }

  async function refreshFilesList() {
    if (!state.authorized || state.panicLocked) return;
    try {
      const snap = await api("/api/v1/files");
      renderFilesSnapshot(snap);
    } catch (err) {
      console.debug("files list:", err);
    }
  }

  function uploadFileStream(file) {
    if (!file) return;
    if (!state.authorized || state.panicLocked) {
      showToast("سجّل دخول أو افتح القفل الأول قبل الرفع");
      return;
    }

    if (state.localUploadActive) return showToast("استنى لحد ما الرفع الحالي يخلص.");
    clearTimeout(uploadHideTimer);
    state.localUploadActive = true;
    els.fileUploadProgressWrap.classList.remove("hidden");
    els.fileUploadName.textContent = file.name;
    updateProgress(els.fileUploadBarFill, els.fileUploadStatus, 0, file.size);

    const xhr = new XMLHttpRequest();
    xhr.open("POST", "/api/v1/files/upload");
    xhr.withCredentials = true;
    xhr.setRequestHeader("X-Jisr-Client", "1");
    xhr.setRequestHeader("X-File-Name", encodeURIComponent(file.name));

    xhr.upload.onprogress = (ev) => {
      updateProgress(els.fileUploadBarFill, els.fileUploadStatus, ev.loaded, ev.total || file.size);
    };

    xhr.onload = () => {
      state.localUploadActive = false;
      let parsed = null;
      try {
        parsed = JSON.parse(xhr.responseText || "{}");
      } catch (err) {
        console.warn("upload json parse:", err);
        parsed = null;
      }
      const payload = parsed && typeof parsed === "object" && "data" in parsed ? parsed.data : parsed;

      if (xhr.status === 401) {
        state.authorized = false;
        clearPrivateUi();
        els.pairOverlay.classList.remove("hidden");
      } else if (xhr.status === 503 && payload && payload.code === "PANIC_LOCKED") {
        state.panicLocked = true;
        showPanicOverlay();
      }

      if (xhr.status >= 200 && xhr.status < 300 && parsed?.ok === true) {
        updateProgress(els.fileUploadBarFill, els.fileUploadStatus, file.size, file.size, true);
        if (payload && payload.snapshot) {
          renderFilesSnapshot(payload.snapshot);
        } else {
          refreshFilesList();
        }
        showToast(`اترفع الملف (${file.name}) بنجاح`);
        uploadHideTimer = setTimeout(() => {
          if (!state.localUploadActive) {
            els.fileUploadProgressWrap.classList.add("hidden");
          }
        }, 1600);
      } else {
        els.fileUploadProgressWrap.classList.add("hidden");
        showToast((payload && payload.message) || `فشل رفع الملف (HTTP ${xhr.status})`);
      }
    };

    xhr.onabort = xhr.onerror = () => {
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
          } else if (msg.type === "download_progress") {
            onDownloadProgress(msg);
          } else if (msg.type === "upload_progress" && !state.localUploadActive) {
            clearTimeout(uploadHideTimer);
            els.fileUploadProgressWrap.classList.remove("hidden");
            els.fileUploadName.textContent = msg.filename || "--";
            updateProgress(els.fileUploadBarFill, els.fileUploadStatus, msg.bytes_written, msg.total_bytes);
          } else if (msg.type === "upload_complete") {
            if (!state.localUploadActive) {
              els.fileUploadProgressWrap.classList.add("hidden");
            }
            refreshFilesList();
          } else if (msg.type === "upload_aborted" && !state.localUploadActive) {
            els.fileUploadProgressWrap.classList.add("hidden");
            if (msg.reason) showToast(msg.reason);
          } else if (msg.type === "refresh") {
            refreshFilesList();
          }
        } catch (err) {
          console.warn("filesWs frame:", err);
        }
      };
      ws.onclose = () => {
        if (state.filesWs === ws) {
          state.filesWs = null;
          if (downloadFeedback.size) showToast("المتابعة اتقطعت. راجع تنزيلات المتصفح.");
          clearDownloadFeedback();
          if (!state.localUploadActive) els.fileUploadProgressWrap.classList.add("hidden");
        }
        clearTimeout(filesWsReconnectTimer);
        if (state.authorized && !state.panicLocked && state.view === "continuity") {
          filesWsReconnectTimer = setTimeout(connectFilesWs, 3000);
        }
      };
      ws.onerror = () => ws.close();
    } catch (err) {
      console.debug("filesWs connect:", err);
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
    } catch (err) {
      console.debug("net-bridge status:", err);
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
      } catch (err) {
        showToast(`مقدرناش ننسخ تلقائي: ${err.message}`);
      }
    });
  }
  if (els.copyNbPassBtn) {
    els.copyNbPassBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(els.netBridgePass.textContent);
        showToast("اتنسخت كلمة المرور المؤقتة");
      } catch (err) {
        showToast(`مقدرناش ننسخ تلقائي: ${err.message}`);
      }
    });
  }
  if (els.copyAdbCmdBtn) {
    els.copyAdbCmdBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(els.adbReverseCmd.textContent);
        showToast("اتنسخ أمر ADB");
      } catch (err) {
        showToast(`مقدرناش ننسخ تلقائي: ${err.message}`);
      }
    });
  }

  // =========================================================================
  // Wave 2: Zero-Knowledge AI Orchestrator + ar-EG Voice + confirm_nonce
  // =========================================================================

  function showCurrentAiConfirmation(res) {
    const challenge = state.pendingAiChallenges[0];
    if (!challenge) {
      closeAiConfirmModal();
      return;
    }
    state.pendingAiNonce = challenge.confirm_nonce;
    state.pendingAiExpiresIn = Math.max(1, Number(res.expires_in_secs || 30));
    els.aiConfirmSummary.textContent = challenge.action_summary_ar || "تأكيد تنفيذ الأمر";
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

  function openAiConfirmModal(res) {
    state.pendingAiChallenges = Array.isArray(res.steps)
      ? res.steps.filter((step) => step.status === "pending_confirmation" && step.confirm_nonce)
      : [];
    if (!state.pendingAiChallenges.length && res.confirm_nonce) {
      state.pendingAiChallenges = [{ confirm_nonce: res.confirm_nonce, action_summary_ar: res.action_summary_ar }];
    }
    showCurrentAiConfirmation(res);
  }

  function closeAiConfirmModal() {
    state.pendingAiNonce = null;
    state.pendingAiExpiresIn = 0;
    state.pendingAiChallenges = [];
    els.aiConfirmOverlay.classList.add("hidden");
  }

  $("providersOpen").addEventListener("click", () => {
    if (state.isLocalConsole && state.authorized && !state.panicLocked) $("providersDialog").showModal();
  });

  function scrollChat() {
    const log = $("conversation");
    log.scrollTop = log.scrollHeight;
  }

  function appendBubble(text, fromUser) {
    const bubble = document.createElement("p");
    bubble.className = fromUser ? "user-bubble" : "assistant-bubble";
    bubble.dir = "auto";
    bubble.textContent = text;
    const history = $("chatHistory");
    history.append(bubble);
    if (history.childElementCount > 40) history.firstElementChild.remove();
  }

  async function submitAiPrompt(rawPrompt) {
    if (els.aiSendBtn.disabled || !state.authorized || state.panicLocked) return;
    const prompt = (rawPrompt || "").trim();
    if (!prompt) return;

    // 0ms offline slash commands work right here too if user types /...
    if (prompt.startsWith("/") && (await executeSlashCommand(prompt))) {
      els.aiPromptInput.value = "";
      return;
    }

    $("chatWelcome").hidden = true;
    if (els.aiReplyText.textContent) appendBubble(els.aiReplyText.textContent, false);
    els.aiReplyText.textContent = "";
    els.aiReplyBox.classList.add("hidden");
    appendBubble(prompt, true);
    els.aiPromptInput.value = "";
    scrollChat();
    els.aiSendBtn.disabled = true;
    els.aiModeBadge.textContent = "جاري التحليل...";
    try {
      const res = await api("/api/v1/ai/command", {
        method: "POST",
        body: JSON.stringify({ prompt }),
      });

      if (!state.authorized || state.panicLocked) return;
      els.aiReplyBox.classList.remove("hidden");
      els.aiReplyBadge.textContent = res.used_fallback ? "وضع احتياطي" : "BYOK AI";
      const stepLines = Array.isArray(res.steps) ? res.steps.map((step) => {
        const label = step.status === "executed" ? "تم التنفيذ" : step.status === "pending_confirmation" ? "في انتظار التأكيد" : "فشل";
        return `${step.index}. ${label}: ${step.action_summary_ar}${step.error ? ` (${step.error})` : ""}`;
      }) : [];
      els.aiReplyText.textContent = stepLines.length
        ? `${res.reply_ar || "نتيجة الخطة"}\n${stepLines.join("\n")}`
        : (res.reply_ar || res.action_summary_ar || "تمت معالجة الطلب");
      els.aiModeBadge.textContent = res.used_fallback ? "احتياطي" : "BYOK AI";

      if (res.requires_confirmation && res.confirm_nonce) {
        openAiConfirmModal(res);
      } else {
        showToast(res.reply_ar || "اتنفّذ الأمر بنجاح");
        fetchStatus();
      }
    } catch (err) {
      if (state.authorized && !state.panicLocked) appendBubble("تعذّر إكمال الطلب. حاول مجددًا.", false);
      els.aiModeBadge.textContent = "خطأ";
      showToast(`خطأ المساعد: ${err.message}`);
    } finally {
      els.aiSendBtn.disabled = false;
      scrollChat();
    }
  }

  if (els.aiCommandForm) {
    els.aiCommandForm.addEventListener("submit", (e) => {
      e.preventDefault();
      submitAiPrompt(els.aiPromptInput.value);
    });
  }

  document.querySelectorAll(".ai-quick-prompt[data-ai-prompt]").forEach((button) => {
    button.addEventListener("click", () => {
      if (els.aiSendBtn.disabled) return;
      const prompt = button.dataset.aiPrompt || "";
      els.aiPromptInput.value = prompt;
      submitAiPrompt(prompt);
    });
  });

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
        const remainingChallenges = state.pendingAiChallenges.slice(1);
        els.aiReplyBox.classList.remove("hidden");
        els.aiReplyText.textContent += `\nتم التنفيذ بعد التأكيد: ${res.reply_ar || res.action_summary_ar || "اكتملت الخطوة"}`;
        closeAiConfirmModal();
        if (remainingChallenges.length) {
          state.pendingAiChallenges = remainingChallenges;
          showCurrentAiConfirmation({ expires_in_secs: 30, scrubbed_prompt: "" });
        }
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

  // Free Web Speech API (ar-EG) — gracefully explains USB/HTTPS requirement on HTTP LAN
  (() => {
    if (!els.aiMicBtn) return;
    const SpeechRec = getSpeechRecognitionCtor();
    let recognition = null;
    let listening = false;

    els.aiMicBtn.addEventListener("click", () => {
      const reason = speechRecognitionUnavailableReason();
      if (reason) {
        showAiMicNotice(reason);
        showToast(reason);
        if (els.aiPromptInput) els.aiPromptInput.focus();
        return;
      }
      if (listening && recognition) {
        try {
          recognition.stop();
        } catch (err) {
          console.debug("ai speech stop:", err);
        }
        return;
      }
      recognition = new SpeechRec();
      recognition.lang = "ar-EG";
      recognition.interimResults = false;
      recognition.continuous = false;
      recognition.maxAlternatives = 1;

      recognition.onstart = () => {
        listening = true;
        if (els.aiMicNotice) els.aiMicNotice.classList.add("hidden");
        els.aiMicBtn.classList.add("is-active");
        els.aiModeBadge.textContent = "بسمعك (ar-EG)...";
      };
      recognition.onresult = (ev) => {
        let transcript = "";
        if (ev.results && ev.results.length) {
          for (let i = 0; i < ev.results.length; i++) {
            const result = ev.results[i];
            if (!result) continue;
            if (result.isFinal || i === ev.results.length - 1) {
              if (result[0] && result[0].transcript) transcript += result[0].transcript;
            }
          }
        }
        transcript = transcript.trim();
        if (transcript) {
          els.aiPromptInput.value = transcript;
          submitAiPrompt(transcript);
        }
      };
      recognition.onerror = (ev) => {
        const code = (ev && ev.error) || "mic";
        if (code === "aborted") return;
        const msg =
          code === "not-allowed" || code === "service-not-allowed"
            ? "الإملاء بالمايك المباشر يحتاج USB أو HTTPS أو إذن الميكروفون — استخدم مايك كيبورد أندرويد في خانة الأمر."
            : code === "no-speech"
              ? "مسمعتش ولا كلمة، جرّب تاني أو اكتب الأمر."
              : "مقدرتش ألقط الصوت، جرّب تاني أو اكتب الأمر";
        showAiMicNotice(msg);
        showToast(msg);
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
      } catch (err) {
        listening = false;
        els.aiMicBtn.classList.remove("is-active");
        showToast(`تعذر تشغيل الميكروفون: ${err.message}`);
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
    if (data.clipboard) renderClipboardSnapshot(data.clipboard);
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
      // A suspended PWA can outlive its server. Reuse the normal status poll.
      if (data?.app_version && data.app_version !== APP_VERSION &&
          !state.localUploadActive && !downloadFeedback.size &&
          els.scratchpadInput.value === state.scratchpadContent) {
        const next = new URL(location.href);
        next.searchParams.set("v", data.app_version);
        if (next.href !== location.href) {
          location.replace(next.href);
          return;
        }
      }
      els.pairOverlay.classList.add("hidden");
      applyStatusPayload(data);
      updateConnection(true);
    } catch (err) {
      updateConnection(false);
      console.debug("status sync:", err);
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
        } catch (err) {
          console.warn("telemetryWs frame:", err);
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
    } catch (err) {
      console.debug("telemetryWs reconnect:", err);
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
    { label: "المساعد الذكي (AI Command)", tag: "AI", run: () => { switchView("ai"); if (els.aiPromptInput) els.aiPromptInput.focus(); } },
    { label: "فتح لوحة اللمس والوسائط", tag: "عرض", run: () => switchView("remote") },
    { label: "تبديل الوضع الداكن / الفاتح", tag: "مظهر", run: () => els.themeToggleBtn.click() },
  ];

  async function quickSchedule(action, seconds) {
    await requestPowerConfirmation({
      action,
      endpoint: "/api/v1/power/schedule",
      payload: {
        action,
        mode: "duration",
        seconds,
        force: false,
        comment: "أمر سريع",
        replace_existing: true,
      },
      summaryText:
        seconds === 0
          ? `تنفيذ (${action}) فوراً الآن`
          : `جدولة أمر سريع (${action}) بعد ${fmtHMS(seconds)}`,
      cmdText: `shutdown /s /t ${seconds}`,
      successToast: "اتفعّل أمر الطاقة السريع بنجاح",
    });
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
        api("/api/v1/media", { method: "POST", body: JSON.stringify({ command: "screen_off" }) }).catch((err) => {
          showToast(`تعذر إطفاء الشاشة: ${err.message}`);
        });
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
        run: () => downloadFile(f.name),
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
    if ($("providersDialog").open) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      openCmdPalette();
    } else if (e.key === "Escape") {
      els.cmdOverlay.classList.add("hidden");
      els.eyeOverlay.classList.add("hidden");
      closeAiConfirmModal();
      closePowerConfirmModal();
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

    if (state.pendingPowerConfirm && state.pendingPowerExpiresIn > 0) {
      state.pendingPowerExpiresIn -= 1;
      if (els.powerConfirmCountdown) {
        els.powerConfirmCountdown.textContent = `${state.pendingPowerExpiresIn}s`;
      }
      if (state.pendingPowerExpiresIn === 0) {
        closePowerConfirmModal();
        showToast("انتهت صلاحية رمز تأكيد الطاقة (30 ثانية)");
      }
    }

    if (
      state.clipboardSnapshot &&
      state.clipboardSnapshot.privacy_paused &&
      state.clipboardSnapshot.privacy_pause_remaining_secs > 0
    ) {
      state.clipboardSnapshot.privacy_pause_remaining_secs -= 1;
      if (state.clipboardSnapshot.privacy_pause_remaining_secs === 0) {
        state.clipboardSnapshot.privacy_paused = false;
      }
      if (els.clipPrivacyLabel) {
        els.clipPrivacyLabel.textContent = state.clipboardSnapshot.privacy_paused
          ? `إيقاف الخصوصية شغّال (${fmtMS(state.clipboardSnapshot.privacy_pause_remaining_secs)})`
          : "إيقاف الخصوصية المؤقت (5 دقائق)";
      }
      if (els.clipPrivacyToggle) {
        els.clipPrivacyToggle.checked = state.clipboardSnapshot.privacy_paused;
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

  function setReadinessBadge(element, label, status) {
    element.className = "badge";
    if (status === "ready") element.classList.add("badge-ok");
    if (status === "warning") element.classList.add("readiness-state-warning");
    if (status === "missing") element.classList.add("readiness-state-missing");
    element.textContent = label;
  }

  async function copyReadinessCommand(command) {
    try {
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(command);
      } else {
        const field = document.createElement("textarea");
        field.value = command;
        field.setAttribute("readonly", "");
        field.style.position = "fixed";
        field.style.opacity = "0";
        document.body.appendChild(field);
        field.select();
        const copied = document.execCommand("copy");
        field.remove();
        if (!copied) throw new Error("المتصفح منع النسخ");
      }
      showToast("اتنسخ الأمر");
    } catch (err) {
      showToast(`مقدرناش ننسخ الأمر: ${err.message}`);
    }
  }

  async function refreshSystemReadiness() {
    if (els.readinessRefreshBtn) els.readinessRefreshBtn.disabled = true;
    try {
      const readiness = await api("/api/v1/readiness");
      const connection = readiness.connection || {};
      const browserSecure = window.isSecureContext === true;
      const https = window.location.protocol === "https:";
      const secureMicContext = browserSecure && (connection.is_loopback || https);
      state.readinessPort = Number(readiness.active_port) || 0;

      if (secureMicContext) {
        setReadinessBadge(els.readinessConnectionBadge, "جاهز — USB أو HTTPS", "ready");
        els.readinessConnectionDetail.textContent = "المتصفح والاتصال يسمحان باستخدام المايك والإملاء الصوتي.";
      } else {
        setReadinessBadge(els.readinessConnectionBadge, "تنبيه — المايك والإملاء غير متاحين", "warning");
        els.readinessConnectionDetail.textContent = connection.kind === "lan_http"
          ? "الميكروفون والإملاء المباشر يحتاجان USB/localhost أو HTTPS. الاتصال الحالي HTTP عبر LAN؛ وضع كيبورد التابلت شغّال عادي."
          : "المتصفح لا يعتبر الاتصال سياقًا آمنًا للمايك والإملاء المباشر؛ استخدم USB/localhost أو HTTPS. وضع كيبورد التابلت شغّال عادي.";
      }

      const microphone = readiness.microphone || {};
      $("cableState").textContent = microphone.vb_cable_detected ? "VB-Cable جاهز" : "VB-Cable اختياري للميكروفون";
      if (microphone.vb_cable_detected) {
        setReadinessBadge(els.readinessMicBadge, "جاهز — VB-Cable موجود", "ready");
        els.readinessMicDetail.textContent = `الجهاز: ${microphone.device_name || "CABLE Input"}`;
        els.readinessMicSteps.classList.add("hidden");
      } else {
        setReadinessBadge(els.readinessMicBadge, "ناقص — VB-Cable", "missing");
        els.readinessMicDetail.textContent = "مش لاقيين تعريف VB-Cable ضمن أجهزة الصوت.";
        els.readinessMicSteps.classList.remove("hidden");
      }

      const assistant = readiness.assistant || {};
      if (assistant.configured) {
        setReadinessBadge(els.readinessAiBadge, "المساعد مهيأ", "ready");
        const fallback = assistant.fallback_configured ? "الاحتياطي: موجود" : "الاحتياطي: غير مضبوط";
        els.readinessAiDetail.textContent = `${assistant.provider || "مزود غير معروف"} — ${assistant.model || "موديل غير محدد"} · ${fallback}`;
      } else {
        setReadinessBadge(els.readinessAiBadge, "أوفلاين", "missing");
        els.readinessAiDetail.textContent = "مافيش مزود أساسي مُهيأ؛ المساعد الخارجي غير متاح.";
      }

      els.readinessRuntimeDetail.textContent = `البورت النشط: ${state.readinessPort} · Panic Lock: ${readiness.panic_locked ? "مفعّل" : "غير مفعّل"}`;
    } catch (err) {
      $("cableState").textContent = "يمكن إعادة فحص VB-Cable من قسم النظام";
      setReadinessBadge(els.readinessConnectionBadge, "تعذر الفحص", "missing");
      els.readinessConnectionDetail.textContent = err.message;
    } finally {
      if (els.readinessRefreshBtn) els.readinessRefreshBtn.disabled = false;
    }
  }

  function bindReadinessControls() {
    els.readinessRefreshBtn.addEventListener("click", refreshSystemReadiness);
    els.copyReadinessUsbBtn.addEventListener("click", () => {
      const port = state.readinessPort;
      if (!port) return showToast("أعد فحص الجاهزية لمعرفة البورت النشط");
      copyReadinessCommand(`adb reverse tcp:${port} tcp:${port}`);
    });
    els.copyReadinessFirewallBtn.addEventListener("click", () => {
      const port = state.readinessPort;
      if (!port) return showToast("أعد فحص الجاهزية لمعرفة البورت النشط");
      copyReadinessCommand(`netsh advfirewall firewall add rule name="Jisr" dir=in action=allow protocol=TCP localport=${port} profile=private`);
    });
  }

  async function bootstrapStatus() {
    try {
      const auth = await api("/api/v1/auth/status", { skipAuthModal: true });
      state.authorized = Boolean(auth.authorized);
      state.isLocalConsole = Boolean(auth.is_local_console);
      state.panicLocked = Boolean(auth.panic_locked);
      $("providersOpen").classList.toggle("hidden", !state.isLocalConsole || !state.authorized);
      await loadAiProviders();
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
        refreshAudioDevices(),
        refreshAudioStatus(),
        micUplink ? micUplink.refreshStatus() : Promise.resolve(),
        refreshNetBridgeStatus(),
        refreshSystemReadiness(),
      ]);
      refreshPreview();
      connectTelemetryWs();
      connectClipboardWs();
      if (state.view === "continuity") {
        connectFilesWs();
      }
      if (state.isLocalConsole && state.view === "devices") {
        refreshPairingInfo(false);
        refreshDevicesList();
      }
    } catch (err) {
      updateConnection(false);
      showToast(`تعذر الاتصال بجِسر: ${err.message}`);
    }
  }

  async function initBoot() {
    bindReadinessControls();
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

    switchView(wantPairView ? "devices" : "deck");
    await bootstrapStatus();
  }

  initBoot();
})();
