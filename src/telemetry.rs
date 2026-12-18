//! Live sysinfo 0.33 telemetry, 60-sample ring buffer, Min/Avg/Peak stats,
//! safe process killer with Critical Process Blacklist, and Pomodoro + 14-day heatmap (`pomodoro.json`).

use crate::continuity::get_user_idle_seconds;
use crate::security::atomic_write_file;
use chrono::{Duration as ChronoDuration, Local, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{Disks, Networks, Pid, ProcessesToUpdate, System};
use tokio::sync::broadcast;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

pub const PERFORMANCE_RING_CAPACITY: usize = 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PerformanceSample {
    pub timestamp_utc: String,
    pub cpu_percent: u32,
    pub ram_percent: u32,
    pub ram_used_mb: f64,
    pub ram_total_mb: f64,
    pub power_state: String,
}

/// RAM-only bounded history for one-second machine performance samples.
#[derive(Debug, Default)]
pub struct TelemetryRingBuffer {
    samples: Mutex<VecDeque<PerformanceSample>>,
}

impl TelemetryRingBuffer {
    pub fn push(&self, sample: PerformanceSample) {
        let Ok(mut samples) = self.samples.lock() else {
            return;
        };
        if samples.len() == PERFORMANCE_RING_CAPACITY {
            samples.pop_front();
        }
        samples.push_back(sample);
    }

    pub fn snapshot(&self) -> Vec<PerformanceSample> {
        self.samples
            .lock()
            .map(|samples| samples.iter().cloned().collect())
            .unwrap_or_default()
    }
}

/// RFC 4180 cell encoding with spreadsheet formula injection protection.
pub fn csv_escape_text_cell(value: &str) -> String {
    let trimmed = value.trim_start_matches(' ');
    let protected = matches!(trimmed.chars().next(), Some('=' | '+' | '-' | '@' | '\t' | '\r'));
    let value = if protected {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if value.chars().any(|ch| matches!(ch, ',' | '"' | '\r' | '\n')) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

pub fn performance_samples_csv(samples: &[PerformanceSample]) -> String {
    use std::fmt::Write as _;

    let mut csv = String::from(
        "timestamp_utc,cpu_percent,ram_percent,ram_used_mb,ram_total_mb,power_state\r\n",
    );
    for sample in samples {
        let _ = write!(
            csv,
            "{},{},{},{:.2},{:.2},{}\r\n",
            csv_escape_text_cell(&sample.timestamp_utc),
            sample.cpu_percent,
            sample.ram_percent,
            sample.ram_used_mb,
            sample.ram_total_mb,
            csv_escape_text_cell(&sample.power_state),
        );
    }
    csv
}

pub fn new_performance_sample(
    cpu_percent: u32,
    ram_percent: u32,
    ram_used_mb: f64,
    ram_total_mb: f64,
    power_state: String,
) -> PerformanceSample {
    PerformanceSample {
        timestamp_utc: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        cpu_percent,
        ram_percent,
        ram_used_mb,
        ram_total_mb,
        power_state,
    }
}

#[cfg(test)]
mod performance_export_tests {
    use super::{
        csv_escape_text_cell, new_performance_sample, performance_samples_csv,
        TelemetryRingBuffer, PERFORMANCE_RING_CAPACITY,
    };

    #[test]
    fn csv_text_cells_prevent_formula_injection_and_preserve_plain_values() {
        assert_eq!(csv_escape_text_cell("=cmd|'/C calc'!A0"), "'=cmd|'/C calc'!A0");
        assert_eq!(csv_escape_text_cell(" +SUM(1,1)"), "\"' +SUM(1,1)\"");
        assert_eq!(csv_escape_text_cell("@SUM(1,1)"), "\"'@SUM(1,1)\"");
        assert_eq!(csv_escape_text_cell("-1+1"), "'-1+1");
        assert_eq!(csv_escape_text_cell("ordinary text"), "ordinary text");
        assert_eq!(csv_escape_text_cell("plain, text"), "\"plain, text\"");
        assert_eq!(csv_escape_text_cell("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_escape_text_cell("\tcommand"), "'\tcommand");
        assert_eq!(csv_escape_text_cell("\rcommand"), "\"'\rcommand\"");
    }

    #[test]
    fn csv_keeps_numeric_columns_unquoted_and_ring_is_bounded() {
        let sample = new_performance_sample(12, 34, 123.0, 456.0, "normal".to_string());
        let csv = performance_samples_csv(&[sample]);
        assert!(csv.contains(",12,34,123.00,456.00,normal\r\n"));
        let ring = TelemetryRingBuffer::default();
        for value in 0..=PERFORMANCE_RING_CAPACITY {
            ring.push(new_performance_sample(value as u32, 0, 0.0, 1.0, "normal".to_string()));
        }
        let samples = ring.snapshot();
        assert_eq!(samples.len(), PERFORMANCE_RING_CAPACITY);
        assert_eq!(samples[0].cpu_percent, 1);
    }
}

pub const CRITICAL_PROCESS_BLACKLIST: &[&str] = &[
    "system",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
];

#[derive(Debug, Clone)]
pub enum KillError {
    ForbiddenCritical(String),
    NotFound(u32),
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskTelemetry {
    pub name: String,
    pub mount: String,
    pub total_gb: f64,
    pub free_gb: f64,
    pub used_percent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_mb: f64,
    pub critical: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionTelemetryStats {
    pub cpu_min: u32,
    pub cpu_avg: u32,
    pub cpu_peak: u32,
    pub ram_min: u32,
    pub ram_avg: u32,
    pub ram_peak: u32,
    pub samples: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub hostname: String,
    pub lan_ip: String,
    pub cpu_percent: u32,
    pub ram_percent: u32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub uptime_seconds: u64,
    pub idle_seconds: u64,
    pub battery_percent: Option<u8>,
    pub on_ac: Option<bool>,
    pub cpu_history: Vec<u32>,
    pub ram_history: Vec<u32>,
    pub now_iso: String,
    pub disks: Vec<DiskTelemetry>,
    pub net_rx_kbps: f64,
    pub net_tx_kbps: f64,
    pub top_processes: Vec<ProcessInfo>,
    pub stats: SessionTelemetryStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeatmapDay {
    pub date: String,
    pub sessions: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PomodoroState {
    pub active: bool,
    pub phase: String, // "focus" | "break"
    pub remaining_seconds: u64,
    pub focus_minutes: u32,
    pub break_minutes: u32,
    pub completed_sessions_today: u32,
    pub heatmap: Vec<HeatmapDay>,
}

impl Default for PomodoroState {
    fn default() -> Self {
        let mut st = Self {
            active: false,
            phase: "focus".to_string(),
            remaining_seconds: 25 * 60,
            focus_minutes: 25,
            break_minutes: 5,
            completed_sessions_today: 0,
            heatmap: Vec::new(),
        };
        normalize_heatmap(&mut st);
        st
    }
}

fn normalize_heatmap(state: &mut PomodoroState) {
    let today = Local::now().date_naive();
    let mut existing = std::collections::HashMap::new();
    for day in &state.heatmap {
        existing.insert(day.date.clone(), day.sessions);
    }
    let mut days = Vec::with_capacity(14);
    for offset in (0..14).rev() {
        let d = (today - ChronoDuration::days(offset))
            .format("%Y-%m-%d")
            .to_string();
        let sessions = *existing.get(&d).unwrap_or(&0);
        days.push(HeatmapDay { date: d, sessions });
    }
    let today_str = today.format("%Y-%m-%d").to_string();
    state.completed_sessions_today = *existing.get(&today_str).unwrap_or(&0);
    state.heatmap = days;
}

pub fn is_critical_process(pid: u32, name: &str) -> bool {
    if pid == 0 || pid == 4 || pid == std::process::id() {
        return true;
    }
    let lower = name.trim().to_ascii_lowercase();
    CRITICAL_PROCESS_BLACKLIST
        .iter()
        .any(|&p| lower == p || format!("{lower}.exe") == p)
}

struct TelemetryInner {
    system: System,
    disks: Disks,
    networks: Networks,
    last_net_sample: Instant,
    last_history_push: Instant,
    cpu_history: VecDeque<u32>,
    ram_history: VecDeque<u32>,
    cpu_sum: u64,
    ram_sum: u64,
    stats: SessionTelemetryStats,
    last_snapshot: Option<Arc<TelemetrySnapshot>>,
}

pub struct TelemetryHub {
    inner: Mutex<TelemetryInner>,
    broadcast_tx: broadcast::Sender<Arc<TelemetrySnapshot>>,
    performance_history: TelemetryRingBuffer,
    pomodoro_path: PathBuf,
    pomodoro: Mutex<PomodoroState>,
}

impl TelemetryHub {
    pub fn new(data_dir: &Path) -> Arc<Self> {
        let pomodoro_path = data_dir.join("pomodoro.json");
        let mut pomo = fs::read_to_string(&pomodoro_path)
            .ok()
            .and_then(|s| serde_json::from_str::<PomodoroState>(&s).ok())
            .unwrap_or_default();
        pomo.active = false;
        normalize_heatmap(&mut pomo);

        let mut system = System::new();
        system.refresh_cpu_usage();
        system.refresh_memory();

        let (broadcast_tx, _) = broadcast::channel(16);

        Arc::new(Self {
            inner: Mutex::new(TelemetryInner {
                system,
                disks: Disks::new_with_refreshed_list(),
                networks: Networks::new_with_refreshed_list(),
                last_net_sample: Instant::now(),
                last_history_push: Instant::now(),
                cpu_history: VecDeque::with_capacity(60),
                ram_history: VecDeque::with_capacity(60),
                cpu_sum: 0,
                ram_sum: 0,
                stats: SessionTelemetryStats::default(),
                last_snapshot: None,
            }),
            broadcast_tx,
            performance_history: TelemetryRingBuffer::default(),
            pomodoro_path,
            pomodoro: Mutex::new(pomo),
        })
    }

    pub fn ws_receiver_count(&self) -> usize {
        self.broadcast_tx.receiver_count()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<TelemetrySnapshot>> {
        self.broadcast_tx.subscribe()
    }

    pub fn sample_cpu_only(&self) -> u32 {
        let Ok(mut inner) = self.inner.lock() else {
            return 0;
        };
        inner.system.refresh_cpu_usage();
        inner.system.global_cpu_usage().round().clamp(0.0, 100.0) as u32
    }

    pub fn latest_cpu_percent(&self) -> u32 {
        if let Ok(inner) = self.inner.lock() {
            if let Some(snap) = &inner.last_snapshot {
                return snap.cpu_percent;
            }
        }
        0
    }

    pub fn snapshot(&self, lan_ip: String) -> Arc<TelemetrySnapshot> {
        self.sample_snapshot(lan_ip, false)
    }

    pub fn broadcast_tick(&self, lan_ip: String) {
        self.broadcast_tick_with_power_state(lan_ip, "normal");
    }

    pub fn broadcast_tick_with_power_state(&self, lan_ip: String, power_state: &str) {
        let snap = self.sample_snapshot(lan_ip, true);
        self.performance_history.push(new_performance_sample(
            snap.cpu_percent,
            snap.ram_percent,
            snap.ram_used_gb * 1024.0,
            snap.ram_total_gb * 1024.0,
            power_state.to_string(),
        ));
        let _ = self.broadcast_tx.send(snap);
    }

    /// Low-cost one-second sample used when no websocket needs the full telemetry refresh.
    pub fn record_performance_sample(&self, power_state: &str) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        inner.system.refresh_cpu_usage();
        inner.system.refresh_memory();
        let total_mem = inner.system.total_memory();
        let used_mem = inner.system.used_memory();
        let ram_percent = if total_mem > 0 {
            ((used_mem as f64 / total_mem as f64) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u32
        } else {
            0
        };
        self.performance_history.push(new_performance_sample(
            inner.system.global_cpu_usage().round().clamp(0.0, 100.0) as u32,
            ram_percent,
            used_mem as f64 / 1_048_576.0,
            total_mem as f64 / 1_048_576.0,
            power_state.to_string(),
        ));
    }

    pub fn performance_history(&self) -> Vec<PerformanceSample> {
        self.performance_history.snapshot()
    }

    fn sample_snapshot(&self, lan_ip: String, push_history: bool) -> Arc<TelemetrySnapshot> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.system.refresh_cpu_usage();
        inner.system.refresh_memory();
        inner.system.refresh_processes(ProcessesToUpdate::All, true);
        inner.disks.refresh(true);
        inner.networks.refresh(true);

        let now_inst = Instant::now();
        let elapsed_secs = now_inst
            .saturating_duration_since(inner.last_net_sample)
            .as_secs_f64()
            .max(0.25);
        inner.last_net_sample = now_inst;

        let cpu_percent = inner.system.global_cpu_usage().round().clamp(0.0, 100.0) as u32;
        let total_mem = inner.system.total_memory();
        let used_mem = inner.system.used_memory();
        let ram_total_gb = ((total_mem as f64 / 1_073_741_824.0) * 10.0).round() / 10.0;
        let ram_used_gb = ((used_mem as f64 / 1_073_741_824.0) * 10.0).round() / 10.0;
        let ram_percent = if total_mem > 0 {
            ((used_mem as f64 / total_mem as f64) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u32
        } else {
            0
        };

        let should_push = push_history
            || inner.cpu_history.is_empty()
            || inner.last_history_push.elapsed() >= Duration::from_secs(2);
        if should_push {
            inner.last_history_push = now_inst;
            if inner.cpu_history.len() >= 60 {
                inner.cpu_history.pop_front();
            }
            inner.cpu_history.push_back(cpu_percent);
            if inner.ram_history.len() >= 60 {
                inner.ram_history.pop_front();
            }
            inner.ram_history.push_back(ram_percent);

            if inner.stats.samples == 0 {
                inner.stats.cpu_min = cpu_percent;
                inner.stats.cpu_peak = cpu_percent;
                inner.stats.ram_min = ram_percent;
                inner.stats.ram_peak = ram_percent;
            } else {
                inner.stats.cpu_min = inner.stats.cpu_min.min(cpu_percent);
                inner.stats.cpu_peak = inner.stats.cpu_peak.max(cpu_percent);
                inner.stats.ram_min = inner.stats.ram_min.min(ram_percent);
                inner.stats.ram_peak = inner.stats.ram_peak.max(ram_percent);
            }
            inner.stats.samples = inner.stats.samples.saturating_add(1);
            inner.cpu_sum = inner.cpu_sum.saturating_add(cpu_percent as u64);
            inner.ram_sum = inner.ram_sum.saturating_add(ram_percent as u64);
            inner.stats.cpu_avg = (inner.cpu_sum / inner.stats.samples) as u32;
            inner.stats.ram_avg = (inner.ram_sum / inner.stats.samples) as u32;
        }

        let disks: Vec<DiskTelemetry> = inner
            .disks
            .list()
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| {
                let total = d.total_space();
                let free = d.available_space();
                let used = total.saturating_sub(free);
                let used_percent = ((used as f64 / total as f64) * 100.0).round() as u32;
                DiskTelemetry {
                    name: d.name().to_string_lossy().into_owned(),
                    mount: d.mount_point().to_string_lossy().into_owned(),
                    total_gb: ((total as f64 / 1_073_741_824.0) * 10.0).round() / 10.0,
                    free_gb: ((free as f64 / 1_073_741_824.0) * 10.0).round() / 10.0,
                    used_percent,
                }
            })
            .collect();

        let mut rx_bytes: u64 = 0;
        let mut tx_bytes: u64 = 0;
        for (_name, net) in inner.networks.iter() {
            rx_bytes = rx_bytes.saturating_add(net.received());
            tx_bytes = tx_bytes.saturating_add(net.transmitted());
        }
        let net_rx_kbps = (((rx_bytes as f64 * 8.0 / 1000.0) / elapsed_secs) * 10.0).round() / 10.0;
        let net_tx_kbps = (((tx_bytes as f64 * 8.0 / 1000.0) / elapsed_secs) * 10.0).round() / 10.0;

        let mut procs: Vec<ProcessInfo> = inner
            .system
            .processes()
            .iter()
            .map(|(pid, p)| {
                let pid_u32 = pid.as_u32();
                let name = p.name().to_string_lossy().into_owned();
                let critical = is_critical_process(pid_u32, &name);
                ProcessInfo {
                    pid: pid_u32,
                    name,
                    cpu_percent: (p.cpu_usage() * 10.0).round() / 10.0,
                    memory_mb: ((p.memory() as f64 / 1_048_576.0) * 10.0).round() / 10.0,
                    critical,
                }
            })
            .collect();
        procs.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    b.memory_mb
                        .partial_cmp(&a.memory_mb)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        procs.truncate(6);

        let (battery_percent, on_ac) = read_battery_status();
        let hostname = System::host_name()
            .or_else(|| std::env::var("COMPUTERNAME").ok())
            .unwrap_or_else(|| "DESKTOP".to_string());

        let snap = Arc::new(TelemetrySnapshot {
            hostname,
            lan_ip,
            cpu_percent,
            ram_percent,
            ram_used_gb,
            ram_total_gb,
            uptime_seconds: System::uptime(),
            idle_seconds: get_user_idle_seconds(),
            battery_percent,
            on_ac,
            cpu_history: inner.cpu_history.iter().copied().collect(),
            ram_history: inner.ram_history.iter().copied().collect(),
            now_iso: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            disks,
            net_rx_kbps,
            net_tx_kbps,
            top_processes: procs,
            stats: inner.stats.clone(),
        });

        inner.last_snapshot = Some(Arc::clone(&snap));
        snap
    }

    pub fn kill_process(&self, pid: u32) -> Result<String, KillError> {
        if pid == 0 || pid == 4 || pid == std::process::id() {
            return Err(KillError::ForbiddenCritical(
                "System / Self PID".to_string(),
            ));
        }
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| KillError::Failed("Telemetry mutex poisoned".to_string()))?;
        inner
            .system
            .refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
        let Some(proc_ref) = inner.system.process(Pid::from_u32(pid)) else {
            return Err(KillError::NotFound(pid));
        };
        let name = proc_ref.name().to_string_lossy().into_owned();
        if is_critical_process(pid, &name) {
            return Err(KillError::ForbiddenCritical(name));
        }
        if proc_ref.kill() {
            Ok(name)
        } else {
            Err(KillError::Failed(format!(
                "تعذر إنهاء العملية {name} (PID {pid}) — قد تتطلب صلاحيات مسؤول."
            )))
        }
    }

    pub fn get_pomodoro(&self) -> PomodoroState {
        let mut guard = self.pomodoro.lock().unwrap_or_else(|e| e.into_inner());
        normalize_heatmap(&mut guard);
        guard.clone()
    }

    pub fn control_pomodoro(
        &self,
        action: &str,
        focus_minutes: Option<u32>,
        break_minutes: Option<u32>,
    ) -> Result<PomodoroState, String> {
        let mut guard = self.pomodoro.lock().unwrap_or_else(|e| e.into_inner());
        normalize_heatmap(&mut guard);

        if let Some(fm) = focus_minutes {
            guard.focus_minutes = fm.clamp(5, 90);
        }
        if let Some(bm) = break_minutes {
            guard.break_minutes = bm.clamp(1, 30);
        }

        match action {
            "start" => {
                if guard.remaining_seconds == 0 {
                    guard.remaining_seconds = if guard.phase == "break" {
                        (guard.break_minutes as u64) * 60
                    } else {
                        (guard.focus_minutes as u64) * 60
                    };
                }
                guard.active = true;
            }
            "pause" => {
                guard.active = false;
            }
            "reset" => {
                guard.active = false;
                guard.phase = "focus".to_string();
                guard.remaining_seconds = (guard.focus_minutes as u64) * 60;
            }
            "skip" => {
                if guard.phase == "focus" {
                    guard.phase = "break".to_string();
                    guard.remaining_seconds = (guard.break_minutes as u64) * 60;
                } else {
                    guard.phase = "focus".to_string();
                    guard.remaining_seconds = (guard.focus_minutes as u64) * 60;
                }
            }
            _ => return Err(format!("Unsupported pomodoro action: {action}")),
        }

        Self::persist_pomodoro(&self.pomodoro_path, &guard);
        Ok(guard.clone())
    }

    pub fn tick_pomodoro(&self) {
        let mut guard = match self.pomodoro.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !guard.active {
            return;
        }
        if guard.remaining_seconds > 1 {
            guard.remaining_seconds -= 1;
            return;
        }

        if guard.phase == "focus" {
            let today = Local::now().date_naive().format("%Y-%m-%d").to_string();
            normalize_heatmap(&mut guard);
            if let Some(day) = guard.heatmap.iter_mut().find(|d| d.date == today) {
                day.sessions = day.sessions.saturating_add(1);
            }
            guard.completed_sessions_today = guard.completed_sessions_today.saturating_add(1);
            guard.phase = "break".to_string();
            guard.remaining_seconds = (guard.break_minutes as u64) * 60;
        } else {
            guard.phase = "focus".to_string();
            guard.remaining_seconds = (guard.focus_minutes as u64) * 60;
        }
        Self::persist_pomodoro(&self.pomodoro_path, &guard);
    }

    fn persist_pomodoro(path: &Path, state: &PomodoroState) {
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let _ = atomic_write_file(path, json.as_bytes());
        }
    }
}

fn read_battery_status() -> (Option<u8>, Option<bool>) {
    let mut battery_percent: Option<u8> = None;
    let mut on_ac: Option<bool> = None;
    unsafe {
        let mut pwr: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut pwr) != 0 {
            on_ac = Some(pwr.ACLineStatus == 1);
            if pwr.BatteryLifePercent <= 100 && (pwr.BatteryFlag & 128) == 0 {
                battery_percent = Some(pwr.BatteryLifePercent);
            }
        }
    }
    (battery_percent, on_ac)
}
