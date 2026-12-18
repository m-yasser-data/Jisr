//! Zero-Ghost-Mic Tablet -> PC Virtual Microphone Uplink (`src/mic_uplink.rs`):
//! - Strictly opt-in (`enabled = false` at launch), visibly indicated, ZERO disk writes
//! - Dedicated `std::thread` (`jisr-mic-uplink`) owning `!Send`/`!Sync` `cpal::Stream`
//! - Linear resampler (`16000 / 24000 / 48000 Hz` -> target device rate), Gain (0.5x-3.0x), RMS Noise Gate
//! - Instant stop & RAM buffer wipe on Panic Lock, Mute, WebSocket disconnect, or shutdown
//! - Enforces Audio Feedback Loop Guard via shared `AudioLoopGuard`

use crate::audio_relay::{
    is_virtual_audio_device_name, list_audio_output_devices, resample_mono_i16, AudioDeviceInfo,
    AudioLoopGuard,
};
use crate::security::SecurityManager;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use windows_sys::Win32::Foundation::{S_FALSE, S_OK};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

pub const MIC_FRAME_MAGIC_0: u8 = 0x4A; // 'J'
pub const MIC_FRAME_MAGIC_1: u8 = 0x4D; // 'M'

const MAX_UPLINK_RING_SAMPLES: usize = 48_000 / 5; // ~200ms bounded RAM mono ring at 48kHz

struct ComInitGuard {
    should_uninit: bool,
}

impl Drop for ComInitGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MicUplinkStatus {
    pub enabled: bool,
    pub live: bool,
    pub muted: bool,
    pub mode: String,
    pub sample_rate: u32,
    pub gain: f32,
    pub noise_gate: f32,
    pub target_device: Option<String>,
    pub virtual_cable_detected: bool,
    pub active_client: bool,
    pub vu_level: u32,
    pub frames_received: u64,
    pub device_sample_rate: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MicSelfTestResult {
    pub ok: bool,
    pub device_name: String,
    pub is_virtual: bool,
    pub sample_rate: u32,
    pub channels: u16,
    pub message: String,
}

pub struct MicClientGuard {
    active_client: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    vu_level: Arc<AtomicU32>,
    ring: Arc<Mutex<VecDeque<i16>>>,
    loop_guard: Arc<AudioLoopGuard>,
    wakeup: Arc<(Mutex<()>, Condvar)>,
}

impl Drop for MicClientGuard {
    fn drop(&mut self) {
        self.active_client.store(false, Ordering::SeqCst);
        self.enabled.store(false, Ordering::SeqCst);
        self.vu_level.store(0, Ordering::Relaxed);
        if let Ok(mut guard) = self.ring.lock() {
            guard.clear();
        }
        let _ = self.loop_guard.check_and_set_uplink(false, None);
        self.wakeup.1.notify_all();
    }
}

struct MicWorkerShared {
    security: Arc<SecurityManager>,
    enabled: Arc<AtomicBool>,
    muted: AtomicBool,
    active_client: Arc<AtomicBool>,
    shutdown: AtomicBool,
    mode: Mutex<String>,
    sample_rate: AtomicU32,
    gain_pct: AtomicU32,         // 50..=300 => 0.5x..=3.0x
    noise_gate_milli: AtomicU32, // 0..=250 => 0.000..=0.250
    target_device: Mutex<Option<String>>,
    stream_generation: AtomicU64,
    vu_level: Arc<AtomicU32>,
    frames_received: AtomicU64,
    device_sample_rate: AtomicU32,
    ring: Arc<Mutex<VecDeque<i16>>>,
    wakeup: Arc<(Mutex<()>, Condvar)>,
}

pub struct MicUplinkHub {
    shared: Arc<MicWorkerShared>,
    loop_guard: Arc<AudioLoopGuard>,
    worker_handle: Mutex<Option<JoinHandle<()>>>,
}

pub fn list_uplink_devices() -> (Vec<AudioDeviceInfo>, bool) {
    let mut devices = list_audio_output_devices();
    let has_virtual = devices.iter().any(|d| d.is_virtual);
    devices.sort_by(|a, b| {
        b.is_virtual
            .cmp(&a.is_virtual)
            .then_with(|| a.name.cmp(&b.name))
    });
    (devices, has_virtual)
}

impl MicUplinkHub {
    pub fn new(
        security: Arc<SecurityManager>,
        loop_guard: Arc<AudioLoopGuard>,
        probe_hardware: bool,
    ) -> Arc<Self> {
        let default_virtual = if probe_hardware {
            let (devs, _) = list_uplink_devices();
            devs.into_iter().find(|d| d.is_virtual).map(|d| d.name)
        } else {
            None
        };

        let shared = Arc::new(MicWorkerShared {
            security,
            enabled: Arc::new(AtomicBool::new(false)),
            muted: AtomicBool::new(false),
            active_client: Arc::new(AtomicBool::new(false)),
            shutdown: AtomicBool::new(false),
            mode: Mutex::new("ptt".to_string()),
            sample_rate: AtomicU32::new(48_000),
            gain_pct: AtomicU32::new(100),
            noise_gate_milli: AtomicU32::new(15),
            target_device: Mutex::new(default_virtual),
            stream_generation: AtomicU64::new(1),
            vu_level: Arc::new(AtomicU32::new(0)),
            frames_received: AtomicU64::new(0),
            device_sample_rate: AtomicU32::new(48_000),
            ring: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_UPLINK_RING_SAMPLES))),
            wakeup: Arc::new((Mutex::new(()), Condvar::new())),
        });

        let handle = if probe_hardware {
            let thread_shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("jisr-mic-uplink".to_string())
                .spawn(move || mic_worker_loop(thread_shared))
                .ok()
        } else {
            None
        };

        Arc::new(Self {
            shared,
            loop_guard,
            worker_handle: Mutex::new(handle),
        })
    }

    pub fn is_enabled(&self) -> bool {
        self.shared.enabled.load(Ordering::SeqCst)
    }

    pub fn current_target_device(&self) -> Option<String> {
        self.shared
            .target_device
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    pub fn set_enabled(&self, enabled: bool, actor: &str) -> Result<MicUplinkStatus, String> {
        if enabled && self.shared.security.is_panic_locked() {
            return Err("لا يمكن تشغيل مايك التابلت أثناء القفل الطارئ.".to_string());
        }
        let target = self.current_target_device();
        self.loop_guard
            .check_and_set_uplink(enabled, target.as_deref())?;

        self.shared.enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            self.clear_ram_ring();
            self.shared.vu_level.store(0, Ordering::Relaxed);
        }
        self.shared.wakeup.1.notify_all();
        self.shared.security.audit(
            "MIC_UPLINK_TOGGLED",
            None,
            None,
            &format!("actor={actor} enabled={enabled}"),
        );
        Ok(self.status())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn configure(
        &self,
        muted: Option<bool>,
        mode: Option<&str>,
        sample_rate: Option<u32>,
        gain: Option<f32>,
        noise_gate: Option<f32>,
        target_device: Option<Option<&str>>,
        actor: &str,
    ) -> Result<MicUplinkStatus, String> {
        let mut need_reopen = false;

        if let Some(dev_opt) = target_device {
            let cleaned = dev_opt
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"))
                .map(str::to_string);
            if self.is_enabled() {
                self.loop_guard
                    .check_and_set_uplink(true, cleaned.as_deref())?;
            }
            if let Ok(mut guard) = self.shared.target_device.lock() {
                if *guard != cleaned {
                    *guard = cleaned;
                    need_reopen = true;
                }
            }
        }

        if let Some(m) = muted {
            self.shared.muted.store(m, Ordering::SeqCst);
            if m {
                self.clear_ram_ring();
                self.shared.vu_level.store(0, Ordering::Relaxed);
            }
        }

        if let Some(raw_mode) = mode {
            let norm = match raw_mode.trim().to_ascii_lowercase().as_str() {
                "live" => "live",
                _ => "ptt",
            };
            if let Ok(mut guard) = self.shared.mode.lock() {
                *guard = norm.to_string();
            }
        }

        if let Some(sr) = sample_rate {
            let clean_sr = match sr {
                16_000 | 24_000 | 48_000 => sr,
                _ => {
                    return Err("معدل العينة المدعوم للمايك: 16000 أو 24000 أو 48000 Hz.".to_string())
                }
            };
            self.shared.sample_rate.store(clean_sr, Ordering::SeqCst);
        }

        if let Some(g) = gain {
            let pct = ((g.clamp(0.5, 3.0) * 100.0).round()) as u32;
            self.shared.gain_pct.store(pct, Ordering::SeqCst);
        }

        if let Some(ng) = noise_gate {
            let milli = ((ng.clamp(0.0, 0.25) * 1000.0).round()) as u32;
            self.shared.noise_gate_milli.store(milli, Ordering::SeqCst);
        }

        if need_reopen {
            self.shared.stream_generation.fetch_add(1, Ordering::SeqCst);
        }
        self.shared.wakeup.1.notify_all();
        self.shared.security.audit(
            "MIC_UPLINK_CONFIGURED",
            None,
            None,
            &format!("actor={actor}"),
        );
        Ok(self.status())
    }

    pub fn register_client(&self) -> Result<MicClientGuard, String> {
        if self.shared.security.is_panic_locked() {
            return Err("تم إيقاف المايك بسبب القفل الطارئ.".to_string());
        }
        if !self.is_enabled() {
            return Err("مايك التابلت مغلق (Zero-Ghost-Mic).".to_string());
        }
        if self
            .shared
            .active_client
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("يوجد جهاز متصل بالمايك بالفعل.".to_string());
        }
        self.shared.wakeup.1.notify_all();
        Ok(MicClientGuard {
            active_client: Arc::clone(&self.shared.active_client),
            enabled: Arc::clone(&self.shared.enabled),
            vu_level: Arc::clone(&self.shared.vu_level),
            ring: Arc::clone(&self.shared.ring),
            loop_guard: Arc::clone(&self.loop_guard),
            wakeup: Arc::clone(&self.shared.wakeup),
        })
    }

    pub fn ingest_binary_frame(&self, bytes: &[u8]) -> Result<u32, String> {
        if self.shared.security.is_panic_locked() || !self.is_enabled() {
            return Err("المايك غير مفعل.".to_string());
        }
        if bytes.len() < 4 || bytes[0] != MIC_FRAME_MAGIC_0 || bytes[1] != MIC_FRAME_MAGIC_1 {
            return Err("إطار صوت مايك غير صالح.".to_string());
        }
        let src_rate = u16::from_le_bytes([bytes[2], bytes[3]]) as u32;
        if !(8_000..=48_000).contains(&src_rate) {
            return Err("معدل العينة غير مدعوم.".to_string());
        }

        let pcm_bytes = &bytes[4..];
        if pcm_bytes.len() < 2 || pcm_bytes.len() % 2 != 0 {
            return Ok(0);
        }

        let muted = self.shared.muted.load(Ordering::Relaxed);
        let gain = (self.shared.gain_pct.load(Ordering::Relaxed) as f32) / 100.0;
        let gate = (self.shared.noise_gate_milli.load(Ordering::Relaxed) as f32) / 1000.0;

        let mut mono_in = Vec::with_capacity(pcm_bytes.len() / 2);
        let mut sum_sq: f64 = 0.0;
        let mut peak: f32 = 0.0;
        for chunk in pcm_bytes.chunks_exact(2) {
            let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0;
            sum_sq += (s as f64) * (s as f64);
            peak = peak.max(s.abs());
        }
        let rms = (sum_sq / ((pcm_bytes.len() / 2) as f64)).sqrt() as f32;
        let gated_out = muted || rms < gate;

        for chunk in pcm_bytes.chunks_exact(2) {
            if gated_out {
                mono_in.push(0i16);
            } else {
                let s = (i16::from_le_bytes([chunk[0], chunk[1]]) as f32) * gain;
                mono_in.push(s.round().clamp(-32768.0, 32767.0) as i16);
            }
        }

        let vu = if muted {
            0
        } else {
            ((peak * gain * 100.0).round() as u32).min(100)
        };
        self.shared.vu_level.store(vu, Ordering::Relaxed);
        self.shared.frames_received.fetch_add(1, Ordering::Relaxed);

        let dst_rate = self
            .shared
            .device_sample_rate
            .load(Ordering::Relaxed)
            .max(8_000);
        let resampled = resample_mono_i16(&mono_in, src_rate, dst_rate);

        if !resampled.is_empty() {
            if let Ok(mut guard) = self.shared.ring.lock() {
                for sample in resampled {
                    if guard.len() >= MAX_UPLINK_RING_SAMPLES {
                        guard.pop_front();
                    }
                    guard.push_back(sample);
                }
            }
        }

        Ok(vu)
    }

    pub fn selftest_device(&self) -> MicSelfTestResult {
        let target = self.current_target_device();
        let (devices, _) = list_uplink_devices();
        let matched = if let Some(ref name) = target {
            devices
                .into_iter()
                .find(|d| d.name.eq_ignore_ascii_case(name))
        } else {
            devices.into_iter().find(|d| d.is_virtual || d.is_default)
        };

        match matched {
            Some(dev) => {
                let msg = if dev.is_virtual {
                    format!(
                        "جهاز الكابل الافتراضي جاهز ({} @ {} Hz).",
                        dev.name, dev.sample_rate
                    )
                } else {
                    format!(
                        "تم العثور على ({} @ {} Hz) — يُنصح باختيار VB-Cable (CABLE Input) لاستخدامه كمايك في Discord/Zoom.",
                        dev.name, dev.sample_rate
                    )
                };
                MicSelfTestResult {
                    ok: true,
                    device_name: dev.name,
                    is_virtual: dev.is_virtual,
                    sample_rate: dev.sample_rate,
                    channels: dev.channels,
                    message: msg,
                }
            }
            None => MicSelfTestResult {
                ok: false,
                device_name: target.unwrap_or_else(|| "غير متاح".to_string()),
                is_virtual: false,
                sample_rate: 48_000,
                channels: 2,
                message: "لم يتم العثور على جهاز تشغيل صوتي متوافق أو VB-Cable على هذا الجهاز."
                    .to_string(),
            },
        }
    }

    fn clear_ram_ring(&self) {
        if let Ok(mut guard) = self.shared.ring.lock() {
            guard.clear();
        }
    }

    pub fn handle_panic_lock(&self) {
        self.shared.enabled.store(false, Ordering::SeqCst);
        self.shared.active_client.store(false, Ordering::SeqCst);
        self.shared.vu_level.store(0, Ordering::Relaxed);
        self.clear_ram_ring();
        let _ = self
            .loop_guard
            .check_and_set_uplink(false, self.current_target_device().as_deref());
        self.shared.wakeup.1.notify_all();
    }

    pub fn status(&self) -> MicUplinkStatus {
        let (_, virtual_detected) = list_uplink_devices();
        let enabled = self.is_enabled();
        let active_client = self.shared.active_client.load(Ordering::SeqCst);
        let muted = self.shared.muted.load(Ordering::SeqCst);
        MicUplinkStatus {
            enabled,
            live: enabled && active_client && !muted && !self.shared.security.is_panic_locked(),
            muted,
            mode: self
                .shared
                .mode
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "ptt".to_string()),
            sample_rate: self.shared.sample_rate.load(Ordering::Relaxed),
            gain: (self.shared.gain_pct.load(Ordering::Relaxed) as f32) / 100.0,
            noise_gate: (self.shared.noise_gate_milli.load(Ordering::Relaxed) as f32) / 1000.0,
            target_device: self.current_target_device(),
            virtual_cable_detected: virtual_detected,
            active_client,
            vu_level: self.shared.vu_level.load(Ordering::Relaxed),
            frames_received: self.shared.frames_received.load(Ordering::Relaxed),
            device_sample_rate: Some(self.shared.device_sample_rate.load(Ordering::Relaxed)),
        }
    }

    pub fn shutdown(&self) {
        self.shared.shutdown.store(true, Ordering::SeqCst);
        self.shared.enabled.store(false, Ordering::SeqCst);
        self.clear_ram_ring();
        self.loop_guard.clear_all();
        self.shared.wakeup.1.notify_all();
        if let Ok(mut guard) = self.worker_handle.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

fn mic_worker_loop(shared: Arc<MicWorkerShared>) {
    let hr_com = unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
    let _com_guard = ComInitGuard {
        should_uninit: hr_com == S_OK || hr_com == S_FALSE,
    };

    let mut active_stream: Option<(cpal::Stream, Arc<AtomicBool>, u64)> = None;

    loop {
        let want_stream = !shared.shutdown.load(Ordering::SeqCst)
            && shared.enabled.load(Ordering::SeqCst)
            && !shared.security.is_panic_locked()
            && shared.active_client.load(Ordering::SeqCst);

        if !want_stream {
            if active_stream.take().is_some() {
                if let Ok(mut g) = shared.ring.lock() {
                    g.clear();
                }
                shared.vu_level.store(0, Ordering::Relaxed);
            }
            if shared.shutdown.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(guard) = shared.wakeup.0.lock() {
                drop(shared.wakeup.1.wait(guard));
            }
            continue;
        }

        let cur_gen = shared.stream_generation.load(Ordering::SeqCst);
        if let Some((_, ref err_flag, stream_gen)) = active_stream {
            if err_flag.load(Ordering::SeqCst) || stream_gen != cur_gen {
                active_stream.take();
            }
        }

        if active_stream.is_none() {
            let err_flag = Arc::new(AtomicBool::new(false));
            let target = shared.target_device.lock().ok().and_then(|g| g.clone());
            match open_playback_stream(
                target.as_deref(),
                &shared.ring,
                &shared.device_sample_rate,
                &shared.wakeup,
                &err_flag,
            ) {
                Ok(stream) => {
                    active_stream = Some((stream, err_flag, cur_gen));
                }
                Err(err) => {
                    shared.security.audit("MIC_PLAYBACK_ERROR", None, None, &err);
                    if let Ok(guard) = shared.wakeup.0.lock() {
                        drop(
                            shared
                                .wakeup
                                .1
                                .wait_timeout(guard, Duration::from_millis(750)),
                        );
                    }
                    continue;
                }
            }
        }

        if let Ok(guard) = shared.wakeup.0.lock() {
            drop(shared.wakeup.1.wait(guard));
        }
    }

    drop(active_stream);
    if let Ok(mut g) = shared.ring.lock() {
        g.clear();
    }
}

fn find_uplink_output_device(target: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    if let Some(wanted) = target.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if let Ok(name) = dev.name() {
                    if name.eq_ignore_ascii_case(wanted) {
                        return Ok(dev);
                    }
                }
            }
        }
        return Err(format!("جهاز المايك الافتراضي غير موجود: {wanted}"));
    }
    if let Ok(devices) = host.output_devices() {
        for dev in devices {
            if let Ok(name) = dev.name() {
                if is_virtual_audio_device_name(&name) {
                    return Ok(dev);
                }
            }
        }
    }
    host.default_output_device()
        .ok_or_else(|| "لم يتم العثور على جهاز تشغيل صوتي للمايك.".to_string())
}

fn open_playback_stream(
    target_device: Option<&str>,
    ring: &Arc<Mutex<VecDeque<i16>>>,
    device_sample_rate: &AtomicU32,
    wakeup: &Arc<(Mutex<()>, Condvar)>,
    err_flag: &Arc<AtomicBool>,
) -> Result<cpal::Stream, String> {
    let device = find_uplink_output_device(target_device)?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("default_output_config failed: {e}"))?;

    let sample_rate = supported.sample_rate().0.max(8_000);
    let channels = (supported.channels() as usize).max(1);
    let sample_format = supported.sample_format();
    let stream_config: cpal::StreamConfig = supported.into();
    device_sample_rate.store(sample_rate, Ordering::SeqCst);

    let tx_err_flag = Arc::clone(err_flag);
    let tx_wakeup = Arc::clone(wakeup);
    let err_cb = move |_err: cpal::StreamError| {
        tx_err_flag.store(true, Ordering::SeqCst);
        tx_wakeup.1.notify_all();
    };

    let ring_ref = Arc::clone(ring);
    let stream = match sample_format {
        cpal::SampleFormat::F32 => device.build_output_stream(
            &stream_config,
            move |data: &mut [f32], _| {
                fill_output_buffer(&ring_ref, data, channels, |s| (s as f32) / 32768.0);
            },
            err_cb,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_output_stream(
            &stream_config,
            move |data: &mut [i16], _| {
                fill_output_buffer(&ring_ref, data, channels, |s| s);
            },
            err_cb,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_output_stream(
            &stream_config,
            move |data: &mut [u16], _| {
                fill_output_buffer(&ring_ref, data, channels, |s| (s as i32 + 32768) as u16);
            },
            err_cb,
            None,
        ),
        other => return Err(format!("Unsupported playback sample format: {other:?}")),
    }
    .map_err(|e| format!("build_output_stream failed: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("cpal mic playback stream.play() failed: {e}"))?;
    Ok(stream)
}

fn fill_output_buffer<T: Copy>(
    ring: &Mutex<VecDeque<i16>>,
    out: &mut [T],
    channels: usize,
    from_i16: impl Fn(i16) -> T,
) {
    let mut guard = match ring.try_lock() {
        Ok(g) => g,
        Err(_) => {
            for s in out.iter_mut() {
                *s = from_i16(0);
            }
            return;
        }
    };
    for frame in out.chunks_exact_mut(channels) {
        let sample = guard.pop_front().unwrap_or(0);
        let val = from_i16(sample);
        for slot in frame.iter_mut() {
            *slot = val;
        }
    }
}
