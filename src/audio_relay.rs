//! Real-Time WASAPI Loopback Audio Hub (`src/audio_relay.rs`):
//! - Dedicated `std::thread` (`jisr-audio-relay`) owning `!Send`/`!Sync` `cpal::Stream` (never on Tokio)
//! - Zero-idle short-circuit via `Condvar` when `!enabled || active_clients == 0 || panic_locked`
//! - Pure-Rust IMA-ADPCM (4:1) & raw `pcm_s16le` codec switching + linear mono resampler
//! - Latency presets (`low`, `balanced`, `stable`), live VU meter & bitrate stats
//! - PC speaker modes (`keep`, `dim_1_percent`, `mute`) via Win32 COM (`IAudioEndpointVolume`)
//!   with deterministic `(original_scalar_vol, original_mute)` restore on disconnect/Panic Lock/exit

use crate::api::TrayRuntimeFlags;
use crate::security::SecurityManager;
use bytes::Bytes;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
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

pub const AUDIO_FRAME_MAGIC_0: u8 = 0x4A; // 'J'
pub const AUDIO_FRAME_MAGIC_1: u8 = 0x41; // 'A'
pub const AUDIO_CODEC_PCM: u8 = 0;
pub const AUDIO_CODEC_ADPCM: u8 = 1;

pub const SPEAKER_MODE_KEEP: u8 = 0;
pub const SPEAKER_MODE_DIM_1PCT: u8 = 1;
pub const SPEAKER_MODE_MUTE: u8 = 2;

const IMA_INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];
const IMA_STEP_TABLE: [u16; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

#[derive(Clone, Copy, Default)]
struct AdpcmState {
    predictor: i16,
    index: u8,
}

#[inline]
fn encode_ima_nibble(sample: i16, state: &mut AdpcmState) -> u8 {
    let step = IMA_STEP_TABLE[state.index as usize] as i32;
    let mut diff = sample as i32 - state.predictor as i32;
    let mut nibble: u8 = 0;
    if diff < 0 {
        nibble = 8;
        diff = -diff;
    }
    let mut delta = step >> 3;
    if diff >= step {
        nibble |= 4;
        diff -= step;
        delta += step;
    }
    if diff >= (step >> 1) {
        nibble |= 2;
        diff -= step >> 1;
        delta += step >> 1;
    }
    if diff >= (step >> 2) {
        nibble |= 1;
        delta += step >> 2;
    }
    let mut pred = state.predictor as i32 + if (nibble & 8) != 0 { -delta } else { delta };
    pred = pred.clamp(-32768, 32767);
    state.predictor = pred as i16;
    state.index = (state.index as i32 + IMA_INDEX_TABLE[(nibble & 0x0f) as usize]).clamp(0, 88) as u8;
    nibble
}

#[inline]
fn decode_ima_nibble(nibble: u8, state: &mut AdpcmState) -> i16 {
    let step = IMA_STEP_TABLE[state.index as usize] as i32;
    let mut delta = step >> 3;
    if (nibble & 4) != 0 {
        delta += step;
    }
    if (nibble & 2) != 0 {
        delta += step >> 1;
    }
    if (nibble & 1) != 0 {
        delta += step >> 2;
    }
    let pred = state.predictor as i32 + if (nibble & 8) != 0 { -delta } else { delta };
    state.predictor = pred.clamp(-32768, 32767) as i16;
    state.index = (state.index as i32 + IMA_INDEX_TABLE[(nibble & 0x0f) as usize]).clamp(0, 88) as u8;
    state.predictor
}

fn estimate_initial_step_index(s0: i16, s1: i16) -> u8 {
    let diff = (s1 as i32 - s0 as i32).abs();
    for (idx, &step) in IMA_STEP_TABLE.iter().enumerate() {
        if (step as i32) >= diff {
            return idx as u8;
        }
    }
    88
}

/// Pure-Rust IMA-ADPCM (4:1) encoder for mono or interleaved stereo `pcm_s16le` frames.
pub fn encode_ima_adpcm(pcm_s16le: &[u8], channels: u16) -> Vec<u8> {
    let ch = if channels == 1 { 1usize } else { 2usize };
    let sample_bytes = ch * 2;
    let frames = pcm_s16le.len() / sample_bytes;
    if frames == 0 {
        return Vec::new();
    }
    let capped_frames = frames.min(u16::MAX as usize);
    let read_i16 = |frame_idx: usize, c: usize| -> i16 {
        let off = (frame_idx * ch + c) * 2;
        i16::from_le_bytes([pcm_s16le[off], pcm_s16le[off + 1]])
    };

    let payload_cap = if ch == 2 {
        capped_frames.saturating_sub(1)
    } else {
        capped_frames.saturating_sub(1).div_ceil(2)
    };
    let mut out = Vec::with_capacity(4 + ch * 4 + payload_cap);
    out.push(ch as u8);
    out.push(0);
    out.extend_from_slice(&(capped_frames as u16).to_le_bytes());

    let mut states = [AdpcmState::default(); 2];
    for c in 0..ch {
        let s0 = read_i16(0, c);
        let idx = if capped_frames > 1 {
            estimate_initial_step_index(s0, read_i16(1, c))
        } else {
            0
        };
        states[c] = AdpcmState {
            predictor: s0,
            index: idx,
        };
        out.extend_from_slice(&s0.to_le_bytes());
        out.push(idx);
        out.push(0);
    }

    if ch == 2 {
        for f in 1..capped_frames {
            let n0 = encode_ima_nibble(read_i16(f, 0), &mut states[0]);
            let n1 = encode_ima_nibble(read_i16(f, 1), &mut states[1]);
            out.push((n0 & 0x0f) | ((n1 & 0x0f) << 4));
        }
    } else {
        let mut f = 1;
        while f < capped_frames {
            let n0 = encode_ima_nibble(read_i16(f, 0), &mut states[0]);
            let n1 = if f + 1 < capped_frames {
                encode_ima_nibble(read_i16(f + 1, 0), &mut states[0])
            } else {
                0
            };
            out.push((n0 & 0x0f) | ((n1 & 0x0f) << 4));
            f += 2;
        }
    }

    out
}

/// Pure-Rust IMA-ADPCM decoder returning interleaved `pcm_s16le` bytes and channel count.
pub fn decode_ima_adpcm(packet: &[u8]) -> Result<(Vec<u8>, u16), String> {
    if packet.is_empty() {
        return Ok((Vec::new(), 2));
    }
    if packet.len() < 4 {
        return Err("ADPCM packet header truncated".to_string());
    }
    let ch = match packet[0] {
        1 => 1usize,
        2 => 2usize,
        other => return Err(format!("Unsupported ADPCM channels: {other}")),
    };
    let frames = u16::from_le_bytes([packet[2], packet[3]]) as usize;
    if frames == 0 {
        return Ok((Vec::new(), ch as u16));
    }
    let header_end = 4 + ch * 4;
    if packet.len() < header_end {
        return Err("ADPCM state header truncated".to_string());
    }

    let mut states = [AdpcmState::default(); 2];
    for c in 0..ch {
        let off = 4 + c * 4;
        states[c].predictor = i16::from_le_bytes([packet[off], packet[off + 1]]);
        states[c].index = packet[off + 2].min(88);
    }

    let mut pcm = Vec::with_capacity(frames * ch * 2);
    for c in 0..ch {
        pcm.extend_from_slice(&states[c].predictor.to_le_bytes());
    }

    let payload = &packet[header_end..];
    if ch == 2 {
        let need = frames.saturating_sub(1);
        if payload.len() < need {
            return Err("ADPCM stereo payload truncated".to_string());
        }
        for &byte in &payload[..need] {
            let l = decode_ima_nibble(byte & 0x0f, &mut states[0]);
            let r = decode_ima_nibble((byte >> 4) & 0x0f, &mut states[1]);
            pcm.extend_from_slice(&l.to_le_bytes());
            pcm.extend_from_slice(&r.to_le_bytes());
        }
    } else {
        let rem = frames.saturating_sub(1);
        let need_bytes = rem.div_ceil(2);
        if payload.len() < need_bytes {
            return Err("ADPCM mono payload truncated".to_string());
        }
        let mut decoded = 0usize;
        for &byte in &payload[..need_bytes] {
            let s0 = decode_ima_nibble(byte & 0x0f, &mut states[0]);
            pcm.extend_from_slice(&s0.to_le_bytes());
            decoded += 1;
            if decoded < rem {
                let s1 = decode_ima_nibble((byte >> 4) & 0x0f, &mut states[0]);
                pcm.extend_from_slice(&s1.to_le_bytes());
                decoded += 1;
            }
        }
    }

    Ok((pcm, ch as u16))
}

/// Pure-Rust linear sample-rate resampler for mono `i16` buffers (safe on empty/short/zero-rate inputs).
pub fn resample_mono_i16(input: &[i16], src_rate: u32, dst_rate: u32) -> Vec<i16> {
    if input.is_empty() || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    if src_rate == dst_rate {
        return input.to_vec();
    }
    let out_len = (((input.len() as u64 * dst_rate as u64) + (src_rate as u64 / 2))
        / src_rate as u64)
        .max(1) as usize;
    if input.len() == 1 {
        return vec![input[0]; out_len];
    }
    let mut out = Vec::with_capacity(out_len);
    let ratio = (src_rate as f64) / (dst_rate as f64);
    let max_idx = input.len() - 1;
    for i in 0..out_len {
        let pos = (i as f64) * ratio;
        let idx0 = (pos.floor() as usize).min(max_idx);
        let idx1 = (idx0 + 1).min(max_idx);
        let frac = pos - (idx0 as f64);
        let s0 = input[idx0] as f64;
        let s1 = input[idx1] as f64;
        let interp = (s0 + (s1 - s0) * frac).round().clamp(-32768.0, 32767.0) as i16;
        out.push(interp);
    }
    out
}

pub fn is_virtual_audio_device_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("cable input")
        || lower.contains("cable output")
        || lower.contains("vb-audio")
        || lower.contains("vbcable")
        || lower.contains("voicemeeter")
        || lower.contains("virtual")
}

fn virtual_cable_family_key(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("vb-audio")
        || lower.contains("vbcable")
        || lower.contains("cable input")
        || lower.contains("cable output")
    {
        return Some("vb-audio-cable");
    }
    if lower.contains("voicemeeter aux") {
        return Some("voicemeeter-aux");
    }
    if lower.contains("voicemeeter vaio3") {
        return Some("voicemeeter-vaio3");
    }
    if lower.contains("voicemeeter") {
        return Some("voicemeeter-vaio");
    }
    None
}

/// Checks if enabling/pairing `capture_dev` (loopback) and `uplink_dev` (mic playback) creates an audio feedback loop.
pub fn would_create_feedback_loop(
    capture_dev: Option<&str>,
    uplink_dev: Option<&str>,
) -> Option<String> {
    let cap_clean = capture_dev
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"));
    let up_clean = uplink_dev
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"));

    match (cap_clean, up_clean) {
        (Some(c), Some(u)) => {
            if c.eq_ignore_ascii_case(u) {
                return Some(
                    "تم حظر التشغيل: اختيار نفس الجهاز للالتقاط والمايك يسبب حلقة صدى (Feedback Loop)."
                        .to_string(),
                );
            }
            if let (Some(k1), Some(k2)) =
                (virtual_cable_family_key(c), virtual_cable_family_key(u))
            {
                if k1 == k2 {
                    return Some(
                        "تم حظر التشغيل: جهاز الالتقاط وجهاز المايك الافتراضي على نفس الكابل الافتراضي (Feedback Loop)."
                            .to_string(),
                    );
                }
            }
            None
        }
        (None, None) => Some(
            "لا يمكن تشغيل بث السماعة ومايك التابلت معاً على نفس الجهاز الافتراضي بدون فصل كابل افتراضي (VB-Cable)."
                .to_string(),
        ),
        _ => None,
    }
}

#[derive(Default)]
struct LoopGuardState {
    capture_active: bool,
    capture_device: Option<String>,
    uplink_active: bool,
    uplink_device: Option<String>,
}

#[derive(Default)]
pub struct AudioLoopGuard {
    state: Mutex<LoopGuardState>,
}

impl AudioLoopGuard {
    pub fn check_and_set_capture(&self, active: bool, device: Option<&str>) -> Result<(), String> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let dev_clean = device
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"))
            .map(str::to_string);
        if active && guard.uplink_active {
            if let Some(msg) =
                would_create_feedback_loop(dev_clean.as_deref(), guard.uplink_device.as_deref())
            {
                return Err(msg);
            }
        }
        guard.capture_active = active;
        guard.capture_device = dev_clean;
        Ok(())
    }

    pub fn check_and_set_uplink(&self, active: bool, device: Option<&str>) -> Result<(), String> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let dev_clean = device
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"))
            .map(str::to_string);
        if active && guard.capture_active {
            if let Some(msg) =
                would_create_feedback_loop(guard.capture_device.as_deref(), dev_clean.as_deref())
            {
                return Err(msg);
            }
        }
        guard.uplink_active = active;
        guard.uplink_device = dev_clean;
        Ok(())
    }

    pub fn clear_all(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.capture_active = false;
            guard.uplink_active = false;
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_virtual: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

pub fn list_audio_output_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host.default_output_device().and_then(|d| d.name().ok());
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dev in devices {
        let Ok(name) = dev.name() else {
            continue;
        };
        let (sample_rate, channels) = dev
            .default_output_config()
            .map(|c| (c.sample_rate().0, c.channels()))
            .unwrap_or((48_000, 2));
        let is_default = default_name.as_deref() == Some(name.as_str());
        let is_virtual = is_virtual_audio_device_name(&name);
        out.push(AudioDeviceInfo {
            id: name.clone(),
            name,
            is_default,
            is_virtual,
            sample_rate,
            channels,
        });
    }
    out
}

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

fn capture_endpoint_volume() -> Option<SavedEndpointVolume> {
    unsafe {
        with_endpoint_volume(|vol, vtbl| {
            let mut orig_scalar: f32 = 0.5;
            let mut orig_mute: BOOL = 0;
            let hr_gvol =
                (vtbl.get_master_volume_level_scalar)(vol as *mut c_void, &mut orig_scalar);
            let hr_gmute = (vtbl.get_mute)(vol as *mut c_void, &mut orig_mute);
            if hr_gvol < 0 || hr_gmute < 0 {
                return None;
            }
            Some(SavedEndpointVolume {
                scalar: orig_scalar.clamp(0.0, 1.0),
                muted: orig_mute != 0,
            })
        })
    }
}

fn apply_speaker_mode_to_endpoint(mode: u8) {
    unsafe {
        let _ = with_endpoint_volume(|vol, vtbl| {
            if mode == SPEAKER_MODE_DIM_1PCT {
                let _ = (vtbl.set_mute)(vol as *mut c_void, 0, std::ptr::null());
                let _ = (vtbl.set_master_volume_level_scalar)(
                    vol as *mut c_void,
                    0.01,
                    std::ptr::null(),
                );
            } else if mode == SPEAKER_MODE_MUTE {
                let _ = (vtbl.set_mute)(vol as *mut c_void, 1, std::ptr::null());
            }
            Some(())
        });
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
    pub codec: &'static str,
    pub frame_ms: u16,
    pub latency_preset: String,
    pub target_lead_ms: u16,
    pub max_lead_ms: u16,
    pub speaker_mode: &'static str,
    pub auto_dim: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioStatus {
    pub enabled: bool,
    pub auto_dim: bool,
    pub speaker_mode: &'static str,
    pub codec: &'static str,
    pub latency_preset: String,
    pub selected_device: Option<String>,
    pub active_clients: usize,
    pub streaming: bool,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub format: &'static str,
    pub frame_ms: u16,
    pub vu_level: u32,
    pub bitrate_kbps: f64,
    pub dropped_frames: u64,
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
    speaker_mode: AtomicU8,
    codec: Arc<AtomicU8>,
    latency_preset: Mutex<String>,
    selected_device: Mutex<Option<String>>,
    stream_generation: AtomicU64,
    shutdown: AtomicBool,
    active_clients: Arc<AtomicUsize>,
    wakeup: Arc<(Mutex<()>, Condvar)>,
    pcm_tx: broadcast::Sender<Bytes>,
    meta_tx: watch::Sender<Option<AudioStreamMeta>>,
    vu_level: Arc<AtomicU32>,
    bytes_in_window: Arc<AtomicU64>,
    bitrate_bps: AtomicU64,
    dropped_frames: AtomicU64,
    stats_last_tick: Mutex<Instant>,
}

pub struct AudioRelayHub {
    shared: Arc<AudioWorkerShared>,
    tray_flags: Arc<TrayRuntimeFlags>,
    loop_guard: Arc<AudioLoopGuard>,
    worker_handle: Mutex<Option<JoinHandle<()>>>,
}

fn preset_params(preset: &str) -> (&'static str, u16, u16, u16) {
    match preset.trim().to_ascii_lowercase().as_str() {
        "low" => ("low", 10, 15, 45),
        "stable" => ("stable", 20, 55, 140),
        _ => ("balanced", 20, 25, 75),
    }
}

fn speaker_mode_str(code: u8) -> &'static str {
    match code {
        SPEAKER_MODE_DIM_1PCT => "dim_1_percent",
        SPEAKER_MODE_MUTE => "mute",
        _ => "keep",
    }
}

fn codec_meta_strs(code: u8) -> (&'static str, &'static str) {
    if code == AUDIO_CODEC_ADPCM {
        ("ima_adpcm", "adpcm")
    } else {
        ("pcm_s16le", "pcm")
    }
}

impl AudioRelayHub {
    pub fn new(security: Arc<SecurityManager>, tray_flags: Arc<TrayRuntimeFlags>) -> Arc<Self> {
        let loop_guard = Arc::new(AudioLoopGuard::default());
        let initial_enabled = tray_flags.audio_relay_enabled.load(Ordering::SeqCst);
        let (pcm_tx, _) = broadcast::channel(64);
        let (meta_tx, _) = watch::channel(None);

        let shared = Arc::new(AudioWorkerShared {
            security,
            enabled: AtomicBool::new(initial_enabled),
            speaker_mode: AtomicU8::new(SPEAKER_MODE_KEEP),
            codec: Arc::new(AtomicU8::new(AUDIO_CODEC_PCM)),
            latency_preset: Mutex::new("balanced".to_string()),
            selected_device: Mutex::new(None),
            stream_generation: AtomicU64::new(1),
            shutdown: AtomicBool::new(false),
            active_clients: Arc::new(AtomicUsize::new(0)),
            wakeup: Arc::new((Mutex::new(()), Condvar::new())),
            pcm_tx,
            meta_tx,
            vu_level: Arc::new(AtomicU32::new(0)),
            bytes_in_window: Arc::new(AtomicU64::new(0)),
            bitrate_bps: AtomicU64::new(0),
            dropped_frames: AtomicU64::new(0),
            stats_last_tick: Mutex::new(Instant::now()),
        });

        let thread_shared = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("jisr-audio-relay".to_string())
            .spawn(move || audio_worker_loop(thread_shared))
            .ok();

        Arc::new(Self {
            shared,
            tray_flags,
            loop_guard,
            worker_handle: Mutex::new(handle),
        })
    }

    pub fn loop_guard(&self) -> Arc<AudioLoopGuard> {
        Arc::clone(&self.loop_guard)
    }

    pub fn is_enabled(&self) -> bool {
        self.shared.enabled.load(Ordering::SeqCst)
    }

    pub fn is_auto_dim(&self) -> bool {
        self.shared.speaker_mode.load(Ordering::SeqCst) == SPEAKER_MODE_DIM_1PCT
    }

    pub fn current_device(&self) -> Option<String> {
        self.shared
            .selected_device
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    pub fn set_enabled(&self, enabled: bool, actor: &str) -> Result<AudioStatus, String> {
        if enabled && self.shared.security.is_panic_locked() {
            return Err("لا يمكن تفعيل بث الصوت أثناء القفل الطارئ.".to_string());
        }
        let cur_dev = self.current_device();
        self.loop_guard
            .check_and_set_capture(enabled, cur_dev.as_deref())?;

        self.shared.enabled.store(enabled, Ordering::SeqCst);
        self.tray_flags
            .audio_relay_enabled
            .store(enabled, Ordering::SeqCst);
        if !enabled {
            self.shared.vu_level.store(0, Ordering::Relaxed);
            self.shared.bitrate_bps.store(0, Ordering::Relaxed);
        }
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
        let mode = if auto_dim {
            SPEAKER_MODE_DIM_1PCT
        } else {
            SPEAKER_MODE_KEEP
        };
        self.shared.speaker_mode.store(mode, Ordering::SeqCst);
        self.refresh_meta_if_streaming();
        self.shared.wakeup.1.notify_all();
        self.shared.security.audit(
            "AUDIO_SPEAKER_MODE_UPDATED",
            None,
            None,
            &format!("actor={actor} mode={}", speaker_mode_str(mode)),
        );
        self.status()
    }

    pub fn configure(
        &self,
        device_name: Option<Option<&str>>,
        codec: Option<&str>,
        latency_preset: Option<&str>,
        speaker_mode: Option<&str>,
        actor: &str,
    ) -> Result<AudioStatus, String> {
        let mut need_reopen = false;

        if let Some(dev_opt) = device_name {
            let cleaned = dev_opt
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"))
                .map(str::to_string);
            if self.is_enabled() {
                self.loop_guard
                    .check_and_set_capture(true, cleaned.as_deref())?;
            }
            if let Ok(mut guard) = self.shared.selected_device.lock() {
                if *guard != cleaned {
                    *guard = cleaned;
                    need_reopen = true;
                }
            }
        }

        if let Some(raw_codec) = codec {
            let code = match raw_codec.trim().to_ascii_lowercase().as_str() {
                "adpcm" | "ima_adpcm" => AUDIO_CODEC_ADPCM,
                "pcm" | "pcm_s16le" => AUDIO_CODEC_PCM,
                other => return Err(format!("ترميز الصوت غير مدعوم: {other}")),
            };
            self.shared.codec.store(code, Ordering::SeqCst);
        }

        if let Some(raw_preset) = latency_preset {
            let (norm_preset, new_frame_ms, _, _) = preset_params(raw_preset);
            if let Ok(mut guard) = self.shared.latency_preset.lock() {
                let (_, old_frame_ms, _, _) = preset_params(&guard);
                if old_frame_ms != new_frame_ms {
                    need_reopen = true;
                }
                *guard = norm_preset.to_string();
            }
        }

        if let Some(raw_spk) = speaker_mode {
            let mode = match raw_spk.trim().to_ascii_lowercase().as_str() {
                "dim_1_percent" | "dim" | "auto_dim" => SPEAKER_MODE_DIM_1PCT,
                "mute" => SPEAKER_MODE_MUTE,
                "keep" | "normal" => SPEAKER_MODE_KEEP,
                other => return Err(format!("وضع سماعة الكمبيوتر غير مدعوم: {other}")),
            };
            self.shared.speaker_mode.store(mode, Ordering::SeqCst);
        }

        if need_reopen {
            self.shared.stream_generation.fetch_add(1, Ordering::SeqCst);
        }
        self.refresh_meta_if_streaming();
        self.shared.wakeup.1.notify_all();
        self.shared.security.audit(
            "AUDIO_HUB_CONFIGURED",
            None,
            None,
            &format!("actor={actor} reopen={need_reopen}"),
        );
        Ok(self.status())
    }

    fn refresh_meta_if_streaming(&self) {
        let current = self.shared.meta_tx.borrow().clone();
        if let Some(mut meta) = current {
            let codec_code = self.shared.codec.load(Ordering::SeqCst);
            let (fmt, codec) = codec_meta_strs(codec_code);
            let preset_str = self
                .shared
                .latency_preset
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "balanced".to_string());
            let (norm_preset, frame_ms, target_lead_ms, max_lead_ms) = preset_params(&preset_str);
            let spk_code = self.shared.speaker_mode.load(Ordering::SeqCst);
            meta.format = fmt;
            meta.codec = codec;
            meta.frame_ms = frame_ms;
            meta.latency_preset = norm_preset.to_string();
            meta.target_lead_ms = target_lead_ms;
            meta.max_lead_ms = max_lead_ms;
            meta.speaker_mode = speaker_mode_str(spk_code);
            meta.auto_dim = spk_code == SPEAKER_MODE_DIM_1PCT;
            let _ = self.shared.meta_tx.send(Some(meta));
        }
    }

    pub fn record_dropped_frames(&self, count: u64) {
        self.shared.dropped_frames.fetch_add(count, Ordering::Relaxed);
    }

    pub fn sample_bitrate_kbps(&self) -> f64 {
        if let Ok(mut last) = self.shared.stats_last_tick.lock() {
            let elapsed = last.elapsed().as_secs_f64();
            if elapsed >= 0.45 {
                let bytes = self.shared.bytes_in_window.swap(0, Ordering::Relaxed);
                let bps = ((bytes as f64) / elapsed).round() as u64;
                self.shared.bitrate_bps.store(bps, Ordering::Relaxed);
                *last = Instant::now();
            }
        }
        (self.shared.bitrate_bps.load(Ordering::Relaxed) as f64) / 1024.0
    }

    pub fn handle_panic_lock(&self) {
        self.shared.enabled.store(false, Ordering::SeqCst);
        self.tray_flags
            .audio_relay_enabled
            .store(false, Ordering::SeqCst);
        self.shared.vu_level.store(0, Ordering::Relaxed);
        self.shared.bitrate_bps.store(0, Ordering::Relaxed);
        let _ = self
            .loop_guard
            .check_and_set_capture(false, self.current_device().as_deref());
        self.shared.wakeup.1.notify_all();
    }

    pub fn status(&self) -> AudioStatus {
        let meta = self.shared.meta_tx.borrow().clone();
        let spk = self.shared.speaker_mode.load(Ordering::SeqCst);
        let codec_code = self.shared.codec.load(Ordering::SeqCst);
        let (fmt, codec) = codec_meta_strs(codec_code);
        let preset_str = self
            .shared
            .latency_preset
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "balanced".to_string());
        let (norm_preset, frame_ms, _, _) = preset_params(&preset_str);

        AudioStatus {
            enabled: self.is_enabled(),
            auto_dim: spk == SPEAKER_MODE_DIM_1PCT,
            speaker_mode: speaker_mode_str(spk),
            codec,
            latency_preset: norm_preset.to_string(),
            selected_device: self.current_device(),
            active_clients: self.shared.active_clients.load(Ordering::SeqCst),
            streaming: meta.is_some(),
            sample_rate: meta.as_ref().map(|m| m.sample_rate),
            channels: meta.as_ref().map(|m| m.channels),
            format: fmt,
            frame_ms,
            vu_level: self.shared.vu_level.load(Ordering::Relaxed),
            bitrate_kbps: (self.sample_bitrate_kbps() * 10.0).round() / 10.0,
            dropped_frames: self.shared.dropped_frames.load(Ordering::Relaxed),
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
        self.loop_guard.clear_all();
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

    let mut active_stream: Option<(cpal::Stream, Arc<AtomicBool>, u64)> = None;
    let mut dim_state: Option<SavedEndpointVolume> = None;
    let mut applied_spk_mode: u8 = SPEAKER_MODE_KEEP;

    loop {
        let want_stream = !shared.shutdown.load(Ordering::SeqCst)
            && shared.enabled.load(Ordering::SeqCst)
            && !shared.security.is_panic_locked()
            && shared.active_clients.load(Ordering::SeqCst) > 0;

        if !want_stream {
            if active_stream.take().is_some() {
                let _ = shared.meta_tx.send(None);
                shared.vu_level.store(0, Ordering::Relaxed);
                shared.bitrate_bps.store(0, Ordering::Relaxed);
            }
            if let Some(saved) = dim_state.take() {
                restore_endpoint_volume(saved);
            }
            applied_spk_mode = SPEAKER_MODE_KEEP;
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
                let _ = shared.meta_tx.send(None);
            }
        }

        if active_stream.is_none() {
            let err_flag = Arc::new(AtomicBool::new(false));
            let target_device = shared
                .selected_device
                .lock()
                .ok()
                .and_then(|g| g.clone());
            let preset_str = shared
                .latency_preset
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "balanced".to_string());
            let (norm_preset, frame_ms, target_lead_ms, max_lead_ms) = preset_params(&preset_str);

            match open_wasapi_loopback_stream(
                target_device.as_deref(),
                frame_ms,
                &shared.codec,
                &shared.pcm_tx,
                &shared.wakeup,
                &err_flag,
                &shared.vu_level,
                &shared.bytes_in_window,
            ) {
                Ok((stream, mut meta)) => {
                    let spk = shared.speaker_mode.load(Ordering::SeqCst);
                    meta.latency_preset = norm_preset.to_string();
                    meta.target_lead_ms = target_lead_ms;
                    meta.max_lead_ms = max_lead_ms;
                    meta.speaker_mode = speaker_mode_str(spk);
                    meta.auto_dim = spk == SPEAKER_MODE_DIM_1PCT;
                    let _ = shared.meta_tx.send(Some(meta));
                    active_stream = Some((stream, err_flag, cur_gen));
                }
                Err(err) => {
                    let _ = shared.meta_tx.send(None);
                    if let Some(saved) = dim_state.take() {
                        restore_endpoint_volume(saved);
                    }
                    applied_spk_mode = SPEAKER_MODE_KEEP;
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

        let want_mode = shared.speaker_mode.load(Ordering::SeqCst);
        if want_mode == SPEAKER_MODE_KEEP {
            if let Some(saved) = dim_state.take() {
                restore_endpoint_volume(saved);
            }
            applied_spk_mode = SPEAKER_MODE_KEEP;
        } else if applied_spk_mode != want_mode {
            let orig = match dim_state {
                Some(existing) => Some(existing),
                None => capture_endpoint_volume(),
            };
            if let Some(saved) = orig {
                dim_state = Some(saved);
                apply_speaker_mode_to_endpoint(want_mode);
                applied_spk_mode = want_mode;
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

fn find_cpal_output_device(target_name: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    if let Some(wanted) = target_name.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if let Ok(name) = dev.name() {
                    if name.eq_ignore_ascii_case(wanted) {
                        return Ok(dev);
                    }
                }
            }
        }
        return Err(format!("جهاز الصوت غير موجود: {wanted}"));
    }
    host.default_output_device()
        .ok_or_else(|| "No default WASAPI output device found".to_string())
}

#[allow(clippy::too_many_arguments)]
fn open_wasapi_loopback_stream(
    target_device: Option<&str>,
    frame_ms: u16,
    codec_flag: &Arc<AtomicU8>,
    pcm_tx: &broadcast::Sender<Bytes>,
    wakeup: &Arc<(Mutex<()>, Condvar)>,
    err_flag: &Arc<AtomicBool>,
    vu_level: &Arc<AtomicU32>,
    bytes_in_window: &Arc<AtomicU64>,
) -> Result<(cpal::Stream, AudioStreamMeta), String> {
    let device = find_cpal_output_device(target_device)?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("default_output_config failed: {e}"))?;

    let sample_rate = supported.sample_rate().0.max(1);
    let src_channels = (supported.channels() as usize).max(1);
    let out_channels = if src_channels > 2 { 2 } else { src_channels };
    let sample_format = supported.sample_format();
    let stream_config: cpal::StreamConfig = supported.into();

    let frames_per_chunk = ((sample_rate as usize * frame_ms as usize) / 1000).max(1);
    let bytes_per_chunk = frames_per_chunk * out_channels * 2;

    let tx_err_flag = Arc::clone(err_flag);
    let tx_wakeup = Arc::clone(wakeup);
    let err_cb = move |_err: cpal::StreamError| {
        tx_err_flag.store(true, Ordering::SeqCst);
        tx_wakeup.1.notify_all();
    };

    let tx = pcm_tx.clone();
    let codec_ref = Arc::clone(codec_flag);
    let vu_ref = Arc::clone(vu_level);
    let bytes_ref = Arc::clone(bytes_in_window);
    let mut pcm_acc = Vec::<u8>::with_capacity(bytes_per_chunk * 2);

    let stream = match sample_format {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _| {
                encode_frames_and_send(
                    data,
                    src_channels,
                    out_channels,
                    bytes_per_chunk,
                    &mut pcm_acc,
                    &codec_ref,
                    &tx,
                    &vu_ref,
                    &bytes_ref,
                    |s| s,
                );
            },
            err_cb,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _| {
                encode_frames_and_send(
                    data,
                    src_channels,
                    out_channels,
                    bytes_per_chunk,
                    &mut pcm_acc,
                    &codec_ref,
                    &tx,
                    &vu_ref,
                    &bytes_ref,
                    |s| (s as f32) / 32768.0,
                );
            },
            err_cb,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_input_stream(
            &stream_config,
            move |data: &[u16], _| {
                encode_frames_and_send(
                    data,
                    src_channels,
                    out_channels,
                    bytes_per_chunk,
                    &mut pcm_acc,
                    &codec_ref,
                    &tx,
                    &vu_ref,
                    &bytes_ref,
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

    let codec_code = codec_flag.load(Ordering::SeqCst);
    let (fmt, codec) = codec_meta_strs(codec_code);
    Ok((
        stream,
        AudioStreamMeta {
            sample_rate,
            channels: out_channels as u16,
            format: fmt,
            codec,
            frame_ms,
            latency_preset: "balanced".to_string(),
            target_lead_ms: 25,
            max_lead_ms: 75,
            speaker_mode: "keep",
            auto_dim: false,
        },
    ))
}

#[allow(clippy::too_many_arguments)]
fn encode_frames_and_send<T: Copy>(
    samples: &[T],
    src_channels: usize,
    out_channels: usize,
    bytes_per_chunk: usize,
    acc: &mut Vec<u8>,
    codec_flag: &AtomicU8,
    tx: &broadcast::Sender<Bytes>,
    vu_level: &AtomicU32,
    bytes_in_window: &AtomicU64,
    to_f32: impl Fn(T) -> f32,
) {
    let mut peak: f32 = 0.0;
    for frame in samples.chunks_exact(src_channels) {
        if out_channels == 1 {
            let s = to_f32(frame[0]).clamp(-1.0, 1.0);
            peak = peak.max(s.abs());
            acc.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
        } else if src_channels == 2 {
            let l = to_f32(frame[0]).clamp(-1.0, 1.0);
            let r = to_f32(frame[1]).clamp(-1.0, 1.0);
            peak = peak.max(l.abs()).max(r.abs());
            acc.extend_from_slice(&((l * 32767.0) as i16).to_le_bytes());
            acc.extend_from_slice(&((r * 32767.0) as i16).to_le_bytes());
        } else {
            let mut l = to_f32(frame[0]);
            let mut r = to_f32(frame[1]);
            if src_channels == 3 || src_channels >= 5 {
                let c = to_f32(frame[2]) * 0.7071;
                l += c;
                r += c;
            }
            for (idx, &sample) in frame.iter().enumerate().skip(3) {
                if src_channels >= 6 && idx == 3 {
                    let lfe = to_f32(sample) * 0.25;
                    l += lfe;
                    r += lfe;
                } else if idx % 2 == 0 {
                    l += to_f32(sample) * 0.5;
                } else {
                    r += to_f32(sample) * 0.5;
                }
            }
            let lc = l.clamp(-1.0, 1.0);
            let rc = r.clamp(-1.0, 1.0);
            peak = peak.max(lc.abs()).max(rc.abs());
            acc.extend_from_slice(&((lc * 32767.0) as i16).to_le_bytes());
            acc.extend_from_slice(&((rc * 32767.0) as i16).to_le_bytes());
        }

        if acc.len() >= bytes_per_chunk {
            let codec_id = codec_flag.load(Ordering::Relaxed);
            let frame_bytes = if codec_id == AUDIO_CODEC_ADPCM {
                let encoded = encode_ima_adpcm(&acc[..bytes_per_chunk], out_channels as u16);
                let mut pkt = Vec::with_capacity(4 + encoded.len());
                pkt.extend_from_slice(&[
                    AUDIO_FRAME_MAGIC_0,
                    AUDIO_FRAME_MAGIC_1,
                    AUDIO_CODEC_ADPCM,
                    0,
                ]);
                pkt.extend_from_slice(&encoded);
                Bytes::from(pkt)
            } else {
                let mut pkt = Vec::with_capacity(4 + bytes_per_chunk);
                pkt.extend_from_slice(&[
                    AUDIO_FRAME_MAGIC_0,
                    AUDIO_FRAME_MAGIC_1,
                    AUDIO_CODEC_PCM,
                    0,
                ]);
                pkt.extend_from_slice(&acc[..bytes_per_chunk]);
                Bytes::from(pkt)
            };
            acc.drain(..bytes_per_chunk);
            bytes_in_window.fetch_add(frame_bytes.len() as u64, Ordering::Relaxed);
            let _ = tx.send(frame_bytes);
        }
    }
    let vu = ((peak * 100.0).round() as u32).min(100);
    vu_level.store(vu, Ordering::Relaxed);
}
