//! Real-Time WASAPI Loopback Audio Relay (`src/audio_relay.rs`):
//! - Dedicated `std::thread` (`jisr-audio-relay`) owning `!Send`/`!Sync` `cpal::Stream` (never on Tokio)
//! - Zero-idle short-circuit via `Condvar` when `!enabled || active_clients == 0 || panic_locked`
//! - Interleaved `pcm_s16le` ~20 ms `Bytes` chunks (downmixing `> 2` channels to stereo)
//! - Readiness `tokio::sync::watch` signal so `/ws/audio` never emits `sample_rate: 0`
//! - 1% PC Speaker Auto-Dim via inline Win32 COM vtables (`IMMDeviceEnumerator`, `IMMDevice`, `IAudioEndpointVolume`)
//!   with deterministic `(original_scalar_vol, original_mute)` restore on disconnect/disable/auto_dim-off/Panic Lock/exit

use crate::api::TrayRuntimeFlags;
use crate::security::SecurityManager;
use bytes::Bytes;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::sync::{broadcast, watch};
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::{BOOL, S_FALSE, S_OK};
use windows_sys::Win32::Media::Audio::{eConsole, eRender, MMDeviceEnumerator};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};

const IID_IMM_DEVICE_ENUMERATOR: GUID = GUID {
    data1: 0xA956_64D2,
    data2: 0x9614,
    data3: 0x4F35,
    data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
};

const IID_IAUDIO_ENDPOINT_VOLUME: GUID = GUID {
    data1: 0x5CDF_2C82,
    data2: 0x841E,
    data3: 0x4546,
    data4: [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A],
};

#[repr(C)]
struct IMMDeviceEnumerator {
    vtbl: *const IMMDeviceEnumeratorVtbl,
}

#[repr(C)]
struct IMMDeviceEnumeratorVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    enum_audio_endpoints:
        unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> HRESULT,
    get_default_audio_endpoint:
        unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut IMMDevice) -> HRESULT,
    get_device: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut IMMDevice) -> HRESULT,
    register_endpoint_notification_callback:
        unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    unregister_endpoint_notification_callback:
        unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
}

#[repr(C)]
struct IMMDevice {
    vtbl: *const IMMDeviceVtbl,
}

#[repr(C)]
struct IMMDeviceVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    activate: unsafe extern "system" fn(
        *mut c_void,
        *const GUID,
        u32,
        *mut c_void,
        *mut *mut c_void,
    ) -> HRESULT,
    open_property_store: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
    get_id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT,
    get_state: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
}

#[repr(C)]
struct IAudioEndpointVolume {
    vtbl: *const IAudioEndpointVolumeVtbl,
}

#[repr(C)]
struct IAudioEndpointVolumeVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    register_control_change_notify:
        unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    unregister_control_change_notify:
        unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    get_channel_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    set_master_volume_level:
        unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> HRESULT,
    set_master_volume_level_scalar:
        unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> HRESULT,
    get_master_volume_level: unsafe extern "system" fn(*mut c_void, *mut f32) -> HRESULT,
    get_master_volume_level_scalar: unsafe extern "system" fn(*mut c_void, *mut f32) -> HRESULT,
    set_channel_volume_level:
        unsafe extern "system" fn(*mut c_void, u32, f32, *const GUID) -> HRESULT,
    set_channel_volume_level_scalar:
        unsafe extern "system" fn(*mut c_void, u32, f32, *const GUID) -> HRESULT,
    get_channel_volume_level:
        unsafe extern "system" fn(*mut c_void, u32, *mut f32) -> HRESULT,
    get_channel_volume_level_scalar:
        unsafe extern "system" fn(*mut c_void, u32, *mut f32) -> HRESULT,
    set_mute: unsafe extern "system" fn(*mut c_void, BOOL, *const GUID) -> HRESULT,
    get_mute: unsafe extern "system" fn(*mut c_void, *mut BOOL) -> HRESULT,
}

#[derive(Debug, Clone, Copy)]
struct SavedEndpointVolume {
    scalar: f32,
    muted: bool,
}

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

unsafe fn with_endpoint_volume<R>(
    f: impl FnOnce(*mut IAudioEndpointVolume, &IAudioEndpointVolumeVtbl) -> Option<R>,
) -> Option<R> {
    let mut enum_raw: *mut c_void = std::ptr::null_mut();
    let hr = CoCreateInstance(
        &MMDeviceEnumerator,
        std::ptr::null_mut(),
        CLSCTX_ALL,
        &IID_IMM_DEVICE_ENUMERATOR,
        &mut enum_raw,
    );
    if hr < 0 || enum_raw.is_null() {
        return None;
    }
    let enumerator = enum_raw as *mut IMMDeviceEnumerator;
    let enum_vtbl = &*(*enumerator).vtbl;

    let mut device: *mut IMMDevice = std::ptr::null_mut();
    let hr_dev = (enum_vtbl.get_default_audio_endpoint)(
        enumerator as *mut c_void,
        eRender,
        eConsole,
        &mut device,
    );
    if hr_dev < 0 || device.is_null() {
        (enum_vtbl.release)(enumerator as *mut c_void);
        return None;
    }
    let dev_vtbl = &*(*device).vtbl;

    let mut vol_raw: *mut c_void = std::ptr::null_mut();
    let hr_act = (dev_vtbl.activate)(
        device as *mut c_void,
        &IID_IAUDIO_ENDPOINT_VOLUME,
        CLSCTX_ALL,
        std::ptr::null_mut(),
        &mut vol_raw,
    );
    let result = if hr_act >= 0 && !vol_raw.is_null() {
        let vol = vol_raw as *mut IAudioEndpointVolume;
        let vol_vtbl = &*(*vol).vtbl;
        let out = f(vol, vol_vtbl);
        (vol_vtbl.release)(vol as *mut c_void);
        out
    } else {
        None
    };

    (dev_vtbl.release)(device as *mut c_void);
    (enum_vtbl.release)(enumerator as *mut c_void);
    result
}

fn apply_1pct_auto_dim() -> Option<SavedEndpointVolume> {
    unsafe {
        with_endpoint_volume(|vol, vtbl| {
            let mut orig_scalar: f32 = 0.5;
            let mut orig_mute: BOOL = 0;
            let hr_gvol = (vtbl.get_master_volume_level_scalar)(vol as *mut c_void, &mut orig_scalar);
            let hr_gmute = (vtbl.get_mute)(vol as *mut c_void, &mut orig_mute);
            if hr_gvol < 0 || hr_gmute < 0 {
                return None;
            }
            let _ = (vtbl.set_mute)(vol as *mut c_void, 0, std::ptr::null());
            let _ = (vtbl.set_master_volume_level_scalar)(
                vol as *mut c_void,
                0.01,
                std::ptr::null(),
            );
            Some(SavedEndpointVolume {
                scalar: orig_scalar.clamp(0.0, 1.0),
                muted: orig_mute != 0,
            })
        })
    }
}

fn restore_endpoint_volume(saved: SavedEndpointVolume) {
    unsafe {
        let _ = with_endpoint_volume(|vol, vtbl| {
            let _ = (vtbl.set_master_volume_level_scalar)(
                vol as *mut c_void,
                saved.scalar.clamp(0.0, 1.0),
                std::ptr::null(),
            );
            let _ = (vtbl.set_mute)(
                vol as *mut c_void,
                if saved.muted { 1 } else { 0 },
                std::ptr::null(),
            );
            Some(())
        });
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioStreamMeta {
    pub sample_rate: u32,
    pub channels: u16,
    pub format: &'static str,
    pub frame_ms: u16,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioStatus {
    pub enabled: bool,
    pub auto_dim: bool,
    pub active_clients: usize,
    pub streaming: bool,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub format: &'static str,
    pub frame_ms: u16,
}

pub struct AudioClientGuard {
    active_clients: Arc<AtomicUsize>,
    wakeup: Arc<(Mutex<()>, Condvar)>,
}

impl Drop for AudioClientGuard {
    fn drop(&mut self) {
        self.active_clients.fetch_sub(1, Ordering::SeqCst);
        self.wakeup.1.notify_all();
    }
}

struct AudioWorkerShared {
    security: Arc<SecurityManager>,
    enabled: AtomicBool,
    auto_dim_enabled: AtomicBool,
    shutdown: AtomicBool,
    active_clients: Arc<AtomicUsize>,
    wakeup: Arc<(Mutex<()>, Condvar)>,
    pcm_tx: broadcast::Sender<Bytes>,
    meta_tx: watch::Sender<Option<AudioStreamMeta>>,
}

pub struct AudioRelayHub {
    shared: Arc<AudioWorkerShared>,
    tray_flags: Arc<TrayRuntimeFlags>,
    worker_handle: Mutex<Option<JoinHandle<()>>>,
}

impl AudioRelayHub {
    pub fn new(security: Arc<SecurityManager>, tray_flags: Arc<TrayRuntimeFlags>) -> Arc<Self> {
        let initial_enabled = tray_flags.audio_relay_enabled.load(Ordering::SeqCst);
        let (pcm_tx, _) = broadcast::channel(64);
        let (meta_tx, _) = watch::channel(None);

        let shared = Arc::new(AudioWorkerShared {
            security,
            enabled: AtomicBool::new(initial_enabled),
            auto_dim_enabled: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
            active_clients: Arc::new(AtomicUsize::new(0)),
            wakeup: Arc::new((Mutex::new(()), Condvar::new())),
            pcm_tx,
            meta_tx,
        });

        let thread_shared = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("jisr-audio-relay".to_string())
            .spawn(move || audio_worker_loop(thread_shared))
            .ok();

        Arc::new(Self {
            shared,
            tray_flags,
            worker_handle: Mutex::new(handle),
        })
    }

    pub fn is_enabled(&self) -> bool {
        self.shared.enabled.load(Ordering::SeqCst)
    }

    pub fn is_auto_dim(&self) -> bool {
        self.shared.auto_dim_enabled.load(Ordering::SeqCst)
    }

    pub fn set_enabled(&self, enabled: bool, actor: &str) -> Result<AudioStatus, String> {
        if enabled && self.shared.security.is_panic_locked() {
            return Err("لا يمكن تفعيل بث الصوت أثناء القفل الطارئ.".to_string());
        }
        self.shared.enabled.store(enabled, Ordering::SeqCst);
        self.tray_flags
            .audio_relay_enabled
            .store(enabled, Ordering::SeqCst);
        self.shared.wakeup.1.notify_all();
        self.shared.security.audit(
            "AUDIO_RELAY_TOGGLED",
            None,
            None,
            &format!("actor={actor} enabled={enabled}"),
        );
        Ok(self.status())
    }

    pub fn set_auto_dim(&self, auto_dim: bool, actor: &str) -> AudioStatus {
        self.shared.auto_dim_enabled.store(auto_dim, Ordering::SeqCst);
        self.shared.wakeup.1.notify_all();
        self.shared.security.audit(
            "AUDIO_AUTO_DIM_UPDATED",
            None,
            None,
            &format!("actor={actor} auto_dim={auto_dim}"),
        );
        self.status()
    }

    pub fn handle_panic_lock(&self) {
        self.shared.enabled.store(false, Ordering::SeqCst);
        self.tray_flags
            .audio_relay_enabled
            .store(false, Ordering::SeqCst);
        self.shared.wakeup.1.notify_all();
    }

    pub fn status(&self) -> AudioStatus {
        let meta = self.shared.meta_tx.borrow().clone();
        AudioStatus {
            enabled: self.is_enabled(),
            auto_dim: self.is_auto_dim(),
            active_clients: self.shared.active_clients.load(Ordering::SeqCst),
            streaming: meta.is_some(),
            sample_rate: meta.as_ref().map(|m| m.sample_rate),
            channels: meta.as_ref().map(|m| m.channels),
            format: "pcm_s16le",
            frame_ms: 20,
        }
    }

    pub fn register_client(
        &self,
    ) -> (
        AudioClientGuard,
        broadcast::Receiver<Bytes>,
        watch::Receiver<Option<AudioStreamMeta>>,
    ) {
        let pcm_rx = self.shared.pcm_tx.subscribe();
        let meta_rx = self.shared.meta_tx.subscribe();
        self.shared.active_clients.fetch_add(1, Ordering::SeqCst);
        self.shared.wakeup.1.notify_all();

        let guard = AudioClientGuard {
            active_clients: Arc::clone(&self.shared.active_clients),
            wakeup: Arc::clone(&self.shared.wakeup),
        };
        (guard, pcm_rx, meta_rx)
    }

    pub fn shutdown(&self) {
        self.shared.shutdown.store(true, Ordering::SeqCst);
        self.shared.enabled.store(false, Ordering::SeqCst);
        self.tray_flags
            .audio_relay_enabled
            .store(false, Ordering::SeqCst);
        self.shared.wakeup.1.notify_all();
        if let Ok(mut guard) = self.worker_handle.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

fn audio_worker_loop(shared: Arc<AudioWorkerShared>) {
    let hr_com = unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
    let _com_guard = ComInitGuard {
        should_uninit: hr_com == S_OK || hr_com == S_FALSE,
    };

    let mut active_stream: Option<(cpal::Stream, Arc<AtomicBool>)> = None;
    let mut dim_state: Option<SavedEndpointVolume> = None;

    loop {
        let want_stream = !shared.shutdown.load(Ordering::SeqCst)
            && shared.enabled.load(Ordering::SeqCst)
            && !shared.security.is_panic_locked()
            && shared.active_clients.load(Ordering::SeqCst) > 0;

        if !want_stream {
            if active_stream.take().is_some() {
                let _ = shared.meta_tx.send(None);
            }
            if let Some(saved) = dim_state.take() {
                restore_endpoint_volume(saved);
            }
            if shared.shutdown.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(guard) = shared.wakeup.0.lock() {
                drop(shared.wakeup.1.wait(guard));
            }
            continue;
        }

        if let Some((_, ref err_flag)) = active_stream {
            if err_flag.load(Ordering::SeqCst) {
                active_stream.take();
                let _ = shared.meta_tx.send(None);
            }
        }

        if active_stream.is_none() {
            let err_flag = Arc::new(AtomicBool::new(false));
            match open_wasapi_loopback_stream(&shared.pcm_tx, &shared.wakeup, &err_flag) {
                Ok((stream, meta)) => {
                    let _ = shared.meta_tx.send(Some(meta));
                    active_stream = Some((stream, err_flag));
                }
                Err(err) => {
                    let _ = shared.meta_tx.send(None);
                    if let Some(saved) = dim_state.take() {
                        restore_endpoint_volume(saved);
                    }
                    shared.security.audit("AUDIO_CAPTURE_ERROR", None, None, &err);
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

        let want_dim = shared.auto_dim_enabled.load(Ordering::SeqCst);
        if want_dim && dim_state.is_none() {
            dim_state = apply_1pct_auto_dim();
        } else if !want_dim && dim_state.is_some() {
            if let Some(saved) = dim_state.take() {
                restore_endpoint_volume(saved);
            }
        }

        if let Ok(guard) = shared.wakeup.0.lock() {
            drop(shared.wakeup.1.wait(guard));
        }
    }

    drop(active_stream);
    let _ = shared.meta_tx.send(None);
    if let Some(saved) = dim_state.take() {
        restore_endpoint_volume(saved);
    }
}

fn open_wasapi_loopback_stream(
    pcm_tx: &broadcast::Sender<Bytes>,
    wakeup: &Arc<(Mutex<()>, Condvar)>,
    err_flag: &Arc<AtomicBool>,
) -> Result<(cpal::Stream, AudioStreamMeta), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "No default WASAPI output device found".to_string())?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("default_output_config failed: {e}"))?;

    let sample_rate = supported.sample_rate().0.max(1);
    let src_channels = (supported.channels() as usize).max(1);
    let out_channels = if src_channels > 2 { 2 } else { src_channels };
    let sample_format = supported.sample_format();
    let stream_config: cpal::StreamConfig = supported.into();

    let frames_per_chunk = ((sample_rate as usize * 20) / 1000).max(1);
    let bytes_per_chunk = frames_per_chunk * out_channels * 2;

    let tx_err_flag = Arc::clone(err_flag);
    let tx_wakeup = Arc::clone(wakeup);
    let err_cb = move |_err: cpal::StreamError| {
        tx_err_flag.store(true, Ordering::SeqCst);
        tx_wakeup.1.notify_all();
    };

    let tx = pcm_tx.clone();
    let mut pcm_acc = Vec::<u8>::with_capacity(bytes_per_chunk * 2);

    let stream = match sample_format {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _| {
                encode_frames_to_pcm_s16le(
                    data,
                    src_channels,
                    out_channels,
                    bytes_per_chunk,
                    &mut pcm_acc,
                    &tx,
                    |s| s,
                );
            },
            err_cb,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _| {
                encode_frames_to_pcm_s16le(
                    data,
                    src_channels,
                    out_channels,
                    bytes_per_chunk,
                    &mut pcm_acc,
                    &tx,
                    |s| (s as f32) / 32768.0,
                );
            },
            err_cb,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_input_stream(
            &stream_config,
            move |data: &[u16], _| {
                encode_frames_to_pcm_s16le(
                    data,
                    src_channels,
                    out_channels,
                    bytes_per_chunk,
                    &mut pcm_acc,
                    &tx,
                    |s| ((s as f32) - 32768.0) / 32768.0,
                );
            },
            err_cb,
            None,
        ),
        other => {
            return Err(format!("Unsupported WASAPI sample format: {other:?}"));
        }
    }
    .map_err(|e| format!("build_input_stream failed: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("WASAPI loopback stream.play() failed: {e}"))?;

    Ok((
        stream,
        AudioStreamMeta {
            sample_rate,
            channels: out_channels as u16,
            format: "pcm_s16le",
            frame_ms: 20,
        },
    ))
}

fn encode_frames_to_pcm_s16le<T: Copy>(
    samples: &[T],
    src_channels: usize,
    out_channels: usize,
    bytes_per_chunk: usize,
    acc: &mut Vec<u8>,
    tx: &broadcast::Sender<Bytes>,
    to_f32: impl Fn(T) -> f32,
) {
    for frame in samples.chunks_exact(src_channels) {
        if out_channels == 1 {
            let s = to_f32(frame[0]).clamp(-1.0, 1.0);
            let i = (s * 32767.0) as i16;
            acc.extend_from_slice(&i.to_le_bytes());
        } else if src_channels == 2 {
            let l = to_f32(frame[0]).clamp(-1.0, 1.0);
            let r = to_f32(frame[1]).clamp(-1.0, 1.0);
            acc.extend_from_slice(&((l * 32767.0) as i16).to_le_bytes());
            acc.extend_from_slice(&((r * 32767.0) as i16).to_le_bytes());
        } else {
            // Downmix >2ch surround to stereo (FL, FR, 0.707*FC, surround)
            let mut l = to_f32(frame[0]);
            let mut r = to_f32(frame[1]);
            if src_channels == 3 || src_channels >= 5 {
                let c = to_f32(frame[2]) * 0.7071;
                l += c;
                r += c;
            }
            for (idx, &sample) in frame.iter().enumerate().skip(3) {
                if src_channels >= 6 && idx == 3 {
                    // LFE channel lightly mixed
                    let lfe = to_f32(sample) * 0.25;
                    l += lfe;
                    r += lfe;
                } else if idx % 2 == 0 {
                    l += to_f32(sample) * 0.5;
                } else {
                    r += to_f32(sample) * 0.5;
                }
            }
            let l_i = (l.clamp(-1.0, 1.0) * 32767.0) as i16;
            let r_i = (r.clamp(-1.0, 1.0) * 32767.0) as i16;
            acc.extend_from_slice(&l_i.to_le_bytes());
            acc.extend_from_slice(&r_i.to_le_bytes());
        }

        if acc.len() >= bytes_per_chunk {
            let chunk = Bytes::copy_from_slice(&acc[..bytes_per_chunk]);
            acc.drain(..bytes_per_chunk);
            let _ = tx.send(chunk);
        }
    }
}
