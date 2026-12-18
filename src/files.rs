//! Zero-Trust Streaming File Cage (`src/files.rs`):
//! - Canonical root enforcement on Desktop (`Jisr_Drops` + `Jisr_Send`, fallback to `data_dir`)
//! - Pure-Rust UTF-8 percent-decoder (rejects malformed `%` and `%00`)
//! - Strict filename & Windows attribute validation (rejects symlinks, junctions/reparse points,
//!   hidden/system files, NTFS ADS `:`, separators, control chars, trailing dots/spaces, reserved device names)
//! - Constant-memory 64 KiB `tokio::io` streaming uploads & downloads
//! - 5 GB minimum free HDD guard (`GetDiskFreeSpaceExW`) before upload & every 1 MiB written
//! - `.jisr_tmp_*` staging with atomic rename & per-chunk Panic Lock abort + cleanup
//! - Real-time `/ws/files` `FileWsEvent` broadcast

use crate::security::{random_hex_128, SecurityManager};
use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use chrono::{DateTime, SecondsFormat, Utc};
use futures_util::stream;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x0002;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x0004;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const DISK_CHECK_INTERVAL_BYTES: u64 = 1024 * 1024;
const PROGRESS_NOTIFY_INTERVAL_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileEntryInfo {
    pub name: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilesSnapshot {
    pub drops: Vec<FileEntryInfo>,
    pub send: Vec<FileEntryInfo>,
    pub min_free_disk_gb: u64,
    pub max_upload_mb: u64,
    pub free_disk_gb: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileWsEvent {
    Snapshot {
        drops: Vec<FileEntryInfo>,
        send: Vec<FileEntryInfo>,
    },
    DownloadProgress {
        #[serde(skip)]
        device_id: String,
        transfer_id: String,
        bytes_sent: u64,
        total_bytes: u64,
        aborted: bool,
    },
    UploadProgress {
        filename: String,
        bytes_written: u64,
        total_bytes: Option<u64>,
    },
    UploadComplete {
        filename: String,
        size_bytes: u64,
    },
    UploadAborted {
        filename: String,
        reason: String,
    },
    Refresh,
}

// Only JSON strings are accepted, including when serde would otherwise accept
// externally tagged objects for unit variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum FolderKind {
    Drops,
    Send,
}

impl TryFrom<String> for FolderKind {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "drops" => Ok(Self::Drops),
            "send" => Ok(Self::Send),
            _ => Err("invalid folder kind"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum OpenFolderError {
    PanicLocked,
    Unavailable,
    LaunchFailed,
}

type FolderLauncher = dyn Fn(&Path) -> std::io::Result<()> + Send + Sync;

fn explorer_path(canonical_dir: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let wide: Vec<u16> = canonical_dir.as_os_str().encode_wide().collect();
    let verbatim_prefix = [
        b'\\' as u16,
        b'\\' as u16,
        b'?' as u16,
        b'\\' as u16,
    ];
    if let Some(rest) = wide.strip_prefix(&verbatim_prefix) {
        let is_unc = rest.len() >= 4
            && (rest[0] == b'U' as u16 || rest[0] == b'u' as u16)
            && (rest[1] == b'N' as u16 || rest[1] == b'n' as u16)
            && (rest[2] == b'C' as u16 || rest[2] == b'c' as u16)
            && rest[3] == b'\\' as u16;
        if is_unc {
            let mut normalized = Vec::with_capacity(rest.len());
            normalized.extend_from_slice(&[b'\\' as u16, b'\\' as u16]);
            normalized.extend_from_slice(&rest[4..]);
            return PathBuf::from(OsString::from_wide(&normalized));
        }
        return PathBuf::from(OsString::from_wide(rest));
    }
    canonical_dir.to_path_buf()
}

fn launch_explorer(canonical_dir: &Path) -> std::io::Result<()> {
    Command::new("explorer.exe")
        .arg(explorer_path(canonical_dir))
        .spawn()
        .map(|_| ())
}

pub enum UploadError {
    BadFilename(String),
    PayloadTooLarge(String),
    InsufficientStorage(String),
    PanicLocked,
    IoError(String),
}

pub enum DownloadError {
    BadFilename(String),
    NotFound(String),
    IoError(String),
}

// Chrome saves directly to disk. Report server-side bytes only to the initiating
// device, without broadcasting names or keeping a registry of active transfers.
struct DownloadTracker {
    tx: broadcast::Sender<FileWsEvent>,
    device_id: String,
    transfer_id: String,
    sent: u64,
    total: u64,
    last_update: std::time::Instant,
}

impl DownloadTracker {
    fn notify(&self, aborted: bool) {
        let _ = self.tx.send(FileWsEvent::DownloadProgress {
            device_id: self.device_id.clone(),
            transfer_id: self.transfer_id.clone(),
            bytes_sent: self.sent,
            total_bytes: self.total,
            aborted,
        });
    }

    fn advance(&mut self, bytes: usize) {
        self.sent += bytes as u64;
        if self.sent == self.total || self.last_update.elapsed().as_millis() >= 150 {
            self.notify(false);
            self.last_update = std::time::Instant::now();
        }
    }
}

impl Drop for DownloadTracker {
    fn drop(&mut self) {
        if self.sent < self.total {
            self.notify(true);
        }
    }
}

struct TempFileGuard {
    path: PathBuf,
    defused: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            defused: false,
        }
    }

    fn defuse(&mut self) {
        self.defused = true;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if !self.defused {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub struct FileCageManager {
    security: Arc<SecurityManager>,
    folder_launcher: Box<FolderLauncher>,
    drops_dir: PathBuf,
    send_dir: PathBuf,
    events_tx: broadcast::Sender<FileWsEvent>,
    last_polled_snapshot: Mutex<Option<(Vec<FileEntryInfo>, Vec<FileEntryInfo>)>>,
}

impl FileCageManager {
    pub fn new(security: Arc<SecurityManager>) -> Arc<Self> {
        let base_dir = std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(|v| PathBuf::from(v).join("Desktop"))
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| security.data_dir().to_path_buf());

        Self::new_in_dir(security, &base_dir)
    }

    pub fn new_in_dir(security: Arc<SecurityManager>, base_dir: &Path) -> Arc<Self> {
        Self::with_folder_launcher(security, base_dir, launch_explorer)
    }

    pub fn with_folder_launcher(
        security: Arc<SecurityManager>,
        base_dir: &Path,
        launcher: impl Fn(&Path) -> std::io::Result<()> + Send + Sync + 'static,
    ) -> Arc<Self> {
        let drops_dir = ensure_canonical_folder(base_dir, "Jisr_Drops", security.data_dir());
        let send_dir = ensure_canonical_folder(base_dir, "Jisr_Send", security.data_dir());
        let (events_tx, _) = broadcast::channel(64);

        Arc::new(Self {
            security,
            folder_launcher: Box::new(launcher),
            drops_dir,
            send_dir,
            events_tx,
            last_polled_snapshot: Mutex::new(None),
        })
    }

    pub fn open_folder(&self, kind: FolderKind) -> Result<(), OpenFolderError> {
        if self.security.is_panic_locked() {
            return Err(OpenFolderError::PanicLocked);
        }
        let (root, expected) = match kind {
            FolderKind::Drops => (&self.drops_dir, "Jisr_Drops"),
            FolderKind::Send => (&self.send_dir, "Jisr_Send"),
        };
        if root.file_name() != Some(expected.as_ref()) || !is_safe_root_dir(root) {
            return Err(OpenFolderError::Unavailable);
        }
        let canonical_dir = fs::canonicalize(root).map_err(|_| OpenFolderError::Unavailable)?;
        if &canonical_dir != root || !is_safe_root_dir(&canonical_dir) {
            return Err(OpenFolderError::Unavailable);
        }
        self.security
            .launch_folder_if_unlocked(|| (self.folder_launcher)(&canonical_dir))
            .ok_or(OpenFolderError::PanicLocked)?
            .map_err(|_| OpenFolderError::LaunchFailed)
    }

    pub fn drops_dir(&self) -> &Path {
        &self.drops_dir
    }

    pub fn send_dir(&self) -> &Path {
        &self.send_dir
    }

    pub fn subscribe(&self) -> broadcast::Receiver<FileWsEvent> {
        self.events_tx.subscribe()
    }

    pub fn ws_receiver_count(&self) -> usize {
        self.events_tx.receiver_count()
    }

    pub fn snapshot(&self) -> FilesSnapshot {
        let drops = list_safe_entries(&self.drops_dir);
        let send = self.list_send_files();
        let free_bytes = query_free_disk_bytes(&self.drops_dir).unwrap_or(0);
        let free_disk_gb = ((free_bytes as f64 / (1024.0 * 1024.0 * 1024.0)) * 100.0).round() / 100.0;

        FilesSnapshot {
            drops,
            send,
            min_free_disk_gb: self.security.policy().files.min_free_disk_gb,
            max_upload_mb: self.security.policy().files.max_upload_mb,
            free_disk_gb,
        }
    }

    pub fn list_send_files(&self) -> Vec<FileEntryInfo> {
        list_safe_entries(&self.send_dir)
    }

    pub fn poll_and_broadcast_if_changed(&self) {
        if self.events_tx.receiver_count() == 0 {
            return;
        }
        let drops = list_safe_entries(&self.drops_dir);
        let send = list_safe_entries(&self.send_dir);

        let changed = if let Ok(mut guard) = self.last_polled_snapshot.lock() {
            let is_diff = match guard.as_ref() {
                Some((prev_d, prev_s)) => prev_d != &drops || prev_s != &send,
                None => true,
            };
            if is_diff {
                *guard = Some((drops.clone(), send.clone()));
            }
            is_diff
        } else {
            false
        };

        if changed {
            let _ = self.events_tx.send(FileWsEvent::Snapshot { drops, send });
        }
    }

    /// Writes a uniquely-named file (e.g. MCP-generated PDF report) into `Jisr_Send`
    /// without overwriting existing files, enforcing the 5 GB free HDD guard and canonical root cage.
    pub fn save_unique_send_file(
        &self,
        stem: &str,
        ext: &str,
        contents: &[u8],
    ) -> Result<FileEntryInfo, String> {
        let min_free_gb = self.security.policy().files.min_free_disk_gb;
        let free_bytes = query_free_disk_bytes(&self.send_dir)?;
        let min_bytes = min_free_gb.saturating_mul(1024 * 1024 * 1024);
        if free_bytes < min_bytes || free_bytes.saturating_sub(contents.len() as u64) < min_bytes {
            return Err(format!(
                "Insufficient disk space: minimum {min_free_gb} GB free space required."
            ));
        }

        let canon_root = fs::canonicalize(&self.send_dir)
            .map_err(|e| format!("Send root unavailable: {e}"))?;
        if canon_root != self.send_dir || !is_safe_root_dir(&canon_root) {
            return Err("Send root failed safety validation".to_string());
        }

        let clean_stem = validate_safe_filename(stem)?;
        let clean_ext = ext.trim_start_matches('.');
        if clean_ext.is_empty() || !clean_ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("Invalid file extension".to_string());
        }

        for attempt in 0..1000u32 {
            let candidate_name = if attempt == 0 {
                format!("{clean_stem}.{clean_ext}")
            } else {
                format!("{clean_stem}-{attempt}.{clean_ext}")
            };
            let safe_name = validate_safe_filename(&candidate_name)?;
            let final_path = canon_root.join(&safe_name);
            if !final_path.starts_with(&canon_root) {
                return Err("Canonical path escape rejected".to_string());
            }
            if final_path.exists() {
                continue;
            }

            let tmp_name = format!(".jisr_tmp_{}", random_hex_128());
            let tmp_path = canon_root.join(&tmp_name);
            let mut guard = TempFileGuard::new(tmp_path.clone());
            {
                let mut f = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&tmp_path)
                    .map_err(|e| format!("Failed to create staging file: {e}"))?;
                use std::io::Write;
                f.write_all(contents)
                    .map_err(|e| format!("Failed to write staging file: {e}"))?;
                f.sync_all()
                    .map_err(|e| format!("Failed to flush staging file: {e}"))?;
            }
            if final_path.exists() {
                continue;
            }
            fs::rename(&tmp_path, &final_path)
                .map_err(|e| format!("Failed to commit send file: {e}"))?;
            guard.defuse();

            let meta = fs::symlink_metadata(&final_path)
                .map_err(|e| format!("Failed to stat send file: {e}"))?;
            let modified_at = metadata_modified_iso(&meta);
            let entry = FileEntryInfo {
                name: safe_name,
                size_bytes: meta.len(),
                modified_at,
            };
            let _ = self.events_tx.send(FileWsEvent::Refresh);
            return Ok(entry);
        }

        Err("Could not allocate unique filename in Jisr_Send".to_string())
    }

    pub async fn handle_stream_upload(
        &self,
        raw_encoded_name: &str,
        content_length: Option<u64>,
        body: Body,
        peer_ip: Option<std::net::IpAddr>,
    ) -> Result<FileEntryInfo, UploadError> {
        if self.security.is_panic_locked() {
            return Err(UploadError::PanicLocked);
        }

        let decoded_name = decode_percent_utf8(raw_encoded_name)
            .map_err(UploadError::BadFilename)?;
        let safe_name = validate_safe_filename(&decoded_name)
            .map_err(UploadError::BadFilename)?;

        let max_upload_bytes = self
            .security
            .policy()
            .files
            .max_upload_mb
            .saturating_mul(1024 * 1024);
        if let Some(len) = content_length {
            if len > max_upload_bytes {
                return Err(UploadError::PayloadTooLarge(format!(
                    "حجم الملف يتجاوز الحد الأقصى المسموح ({} MB).",
                    self.security.policy().files.max_upload_mb
                )));
            }
        }

        let min_free_gb = self.security.policy().files.min_free_disk_gb;
        let min_free_bytes = min_free_gb.saturating_mul(1024 * 1024 * 1024);
        let initial_free = query_free_disk_bytes(&self.drops_dir)
            .map_err(UploadError::IoError)?;
        if initial_free < min_free_bytes {
            return Err(UploadError::InsufficientStorage(format!(
                "المساحة الفارغة على القرص أقل من الحد الآمن ({min_free_gb} GB)."
            )));
        }

        let canon_root = fs::canonicalize(&self.drops_dir)
            .map_err(|e| UploadError::IoError(format!("Drops root unavailable: {e}")))?;
        if canon_root != self.drops_dir || !is_safe_root_dir(&canon_root) {
            return Err(UploadError::BadFilename(
                "مجلد الاستقبال غير صالح أمنيًا.".to_string(),
            ));
        }

        let target_path = canon_root.join(&safe_name);
        if target_path.parent() != Some(canon_root.as_path()) || !target_path.starts_with(&canon_root) {
            return Err(UploadError::BadFilename(
                "مسار الملف خارج النطاق المسموح.".to_string(),
            ));
        }
        if let Ok(meta) = fs::symlink_metadata(&target_path) {
            if meta.is_dir() || !is_safe_entry_metadata(&meta, self.security.policy().files.allow_symlinks) {
                return Err(UploadError::BadFilename(
                    "الهدف الموجود محظور (مجلد أو رابط رمزي أو ملف نظام/مخفي).".to_string(),
                ));
            }
            let canon_existing = fs::canonicalize(&target_path)
                .map_err(|e| UploadError::BadFilename(format!("فشل التحقق من المسار: {e}")))?;
            if !canon_existing.starts_with(&canon_root) {
                return Err(UploadError::BadFilename(
                    "مسار الهدف خارج القفص المعتمد.".to_string(),
                ));
            }
        }

        let tmp_name = format!(".jisr_tmp_{}", random_hex_128());
        let tmp_path = canon_root.join(&tmp_name);
        let mut tmp_guard = TempFileGuard::new(tmp_path.clone());

        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .await
            .map_err(|e| UploadError::IoError(format!("فشل إنشاء الملف المؤقت: {e}")))?;

        let mut data_stream = body.into_data_stream();
        let mut total_written: u64 = 0;
        let mut bytes_since_disk_check: u64 = 0;
        let mut bytes_since_progress: u64 = 0;

        while let Some(chunk_res) = data_stream.next().await {
            if self.security.is_panic_locked() {
                drop(file);
                let _ = self.events_tx.send(FileWsEvent::UploadAborted {
                    filename: safe_name,
                    reason: "PANIC_LOCKED".to_string(),
                });
                return Err(UploadError::PanicLocked);
            }

            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    drop(file);
                    let _ = self.events_tx.send(FileWsEvent::UploadAborted {
                        filename: safe_name,
                        reason: format!("Stream interrupted: {e}"),
                    });
                    return Err(UploadError::IoError(format!("انقطع تدفق الرفع: {e}")));
                }
            };

            let chunk_len = chunk.len() as u64;
            let next_total = total_written.saturating_add(chunk_len);
            if next_total > max_upload_bytes {
                drop(file);
                let _ = self.events_tx.send(FileWsEvent::UploadAborted {
                    filename: safe_name,
                    reason: "FILE_TOO_LARGE".to_string(),
                });
                return Err(UploadError::PayloadTooLarge(format!(
                    "حجم الملف يتجاوز الحد الأقصى ({} MB).",
                    self.security.policy().files.max_upload_mb
                )));
            }

            if let Err(e) = file.write_all(&chunk).await {
                drop(file);
                let _ = self.events_tx.send(FileWsEvent::UploadAborted {
                    filename: safe_name,
                    reason: format!("Write error: {e}"),
                });
                return Err(UploadError::IoError(format!("فشل الكتابة على القرص: {e}")));
            }

            total_written = next_total;
            bytes_since_disk_check = bytes_since_disk_check.saturating_add(chunk_len);
            bytes_since_progress = bytes_since_progress.saturating_add(chunk_len);

            if bytes_since_disk_check >= DISK_CHECK_INTERVAL_BYTES {
                bytes_since_disk_check = 0;
                let free_now = query_free_disk_bytes(&canon_root)
                    .map_err(UploadError::IoError)?;
                if free_now < min_free_bytes {
                    drop(file);
                    let _ = self.events_tx.send(FileWsEvent::UploadAborted {
                        filename: safe_name,
                        reason: "INSUFFICIENT_DISK_SPACE".to_string(),
                    });
                    return Err(UploadError::InsufficientStorage(format!(
                        "تم إيقاف الرفع: المساحة الفارغة أصبحت أقل من {min_free_gb} GB."
                    )));
                }
            }

            if bytes_since_progress >= PROGRESS_NOTIFY_INTERVAL_BYTES {
                bytes_since_progress = 0;
                let _ = self.events_tx.send(FileWsEvent::UploadProgress {
                    filename: safe_name.clone(),
                    bytes_written: total_written,
                    total_bytes: content_length,
                });
            }
        }

        if self.security.is_panic_locked() {
            drop(file);
            let _ = self.events_tx.send(FileWsEvent::UploadAborted {
                filename: safe_name,
                reason: "PANIC_LOCKED".to_string(),
            });
            return Err(UploadError::PanicLocked);
        }

        file.flush()
            .await
            .map_err(|e| UploadError::IoError(format!("فشل تفريغ المخزن المؤقت: {e}")))?;
        file.sync_all()
            .await
            .map_err(|e| UploadError::IoError(format!("فشل مزامنة القرص: {e}")))?;
        drop(file);

        // Final check on destination before atomic rename
        if let Ok(meta) = fs::symlink_metadata(&target_path) {
            if meta.is_dir() || !is_safe_entry_metadata(&meta, self.security.policy().files.allow_symlinks) {
                return Err(UploadError::BadFilename(
                    "الهدف الموجود محظور عند الإتمام.".to_string(),
                ));
            }
        }

        tokio::fs::rename(&tmp_path, &target_path)
            .await
            .map_err(|e| UploadError::IoError(format!("فشل اعتماد الملف النهائي: {e}")))?;
        tmp_guard.defuse();

        let final_meta = fs::symlink_metadata(&target_path)
            .map_err(|e| UploadError::IoError(format!("فشل قراءة بيانات الملف: {e}")))?;
        let entry = FileEntryInfo {
            name: safe_name.clone(),
            size_bytes: final_meta.len(),
            modified_at: metadata_modified_iso(&final_meta),
        };

        self.security.audit(
            "FILE_UPLOADED",
            peer_ip,
            None,
            &format!("name={} bytes={}", entry.name, entry.size_bytes),
        );

        let _ = self.events_tx.send(FileWsEvent::UploadComplete {
            filename: entry.name.clone(),
            size_bytes: entry.size_bytes,
        });
        let drops = list_safe_entries(&self.drops_dir);
        let send = list_safe_entries(&self.send_dir);
        let _ = self.events_tx.send(FileWsEvent::Snapshot { drops, send });

        Ok(entry)
    }

    pub async fn handle_stream_download(
        &self,
        decoded_name: &str,
        peer_ip: Option<std::net::IpAddr>,
    ) -> Result<Response, DownloadError> {
        self.stream_download(decoded_name, peer_ip, None).await
    }

    pub(crate) async fn stream_download(
        &self,
        decoded_name: &str,
        peer_ip: Option<std::net::IpAddr>,
        tracking: Option<(String, String)>,
    ) -> Result<Response, DownloadError> {
        let safe_name = validate_safe_filename(decoded_name)
            .map_err(DownloadError::BadFilename)?;

        let canon_root = fs::canonicalize(&self.send_dir)
            .map_err(|e| DownloadError::IoError(format!("Send root unavailable: {e}")))?;
        if canon_root != self.send_dir || !is_safe_root_dir(&canon_root) {
            return Err(DownloadError::BadFilename(
                "مجلد الإرسال غير صالح أمنيًا.".to_string(),
            ));
        }

        let candidate = canon_root.join(&safe_name);
        if candidate.parent() != Some(canon_root.as_path()) || !candidate.starts_with(&canon_root) {
            return Err(DownloadError::BadFilename(
                "مسار الملف خارج القفص المعتمد.".to_string(),
            ));
        }

        let meta = match fs::symlink_metadata(&candidate) {
            Ok(m) => m,
            Err(_) => {
                return Err(DownloadError::NotFound(
                    "الملف المطلوب غير موجود في Jisr_Send.".to_string(),
                ));
            }
        };

        if !meta.is_file() || !is_safe_entry_metadata(&meta, self.security.policy().files.allow_symlinks) {
            return Err(DownloadError::BadFilename(
                "الملف المطلوب غير مسموح بتنزيله (رابط رمزي أو ملف نظام/مخفي).".to_string(),
            ));
        }

        let canon_target = fs::canonicalize(&candidate)
            .map_err(|_| DownloadError::NotFound("تعذر الوصول للملف.".to_string()))?;
        if !canon_target.starts_with(&canon_root) {
            return Err(DownloadError::BadFilename(
                "تم رفض محاولة الخروج من القفص.".to_string(),
            ));
        }

        let file_len = meta.len();
        let file = tokio::fs::File::open(&canon_target)
            .await
            .map_err(|e| DownloadError::IoError(format!("تعذر فتح الملف: {e}")))?;

        self.security.audit(
            "FILE_DOWNLOADED",
            peer_ip,
            None,
            &format!("name={safe_name} bytes={file_len}"),
        );

        let security_ref = Arc::clone(&self.security);
        let tracker = tracking.map(|(device_id, transfer_id)| {
            let progress = DownloadTracker {
                tx: self.events_tx.clone(),
                device_id,
                transfer_id,
                sent: 0,
                total: file_len,
                last_update: std::time::Instant::now(),
            };
            progress.notify(false);
            progress
        });
        let byte_stream = stream::unfold(
            (file.take(file_len), security_ref, vec![0u8; STREAM_CHUNK_BYTES], tracker),
            |(mut f, sec, mut buf, mut progress)| async move {
                if sec.is_panic_locked() {
                    return None;
                }
                match f.read(&mut buf).await {
                    Ok(0) => None,
                    Ok(n) => {
                        let chunk = Bytes::copy_from_slice(&buf[..n]);
                        if let Some(tracker) = &mut progress {
                            tracker.advance(n);
                        }
                        Some((Ok::<Bytes, std::io::Error>(chunk), (f, sec, buf, progress)))
                    }
                    Err(e) => Some((Err(e), (f, sec, buf, progress))),
                }
            },
        );

        let body = Body::from_stream(byte_stream);
        let ascii_disp_name: String = safe_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let encoded_utf8 = percent_encode_utf8(&safe_name);
        let content_disp = format!(
            "attachment; filename=\"{ascii_disp_name}\"; filename*=UTF-8''{encoded_utf8}"
        );

        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        if let Ok(len_val) = HeaderValue::from_str(&file_len.to_string()) {
            headers.insert(header::CONTENT_LENGTH, len_val);
        }
        if let Ok(disp_val) = HeaderValue::from_str(&content_disp) {
            headers.insert(header::CONTENT_DISPOSITION, disp_val);
        }

        Ok((StatusCode::OK, headers, body).into_response())
    }
}

pub fn decode_percent_utf8(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 {
            return Err("Null byte in filename is forbidden".to_string());
        }
        if b == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Incomplete percent-escape sequence".to_string());
            }
            let hi = from_hex_nibble(bytes[i + 1])
                .ok_or_else(|| "Invalid percent-escape hex digit".to_string())?;
            let lo = from_hex_nibble(bytes[i + 2])
                .ok_or_else(|| "Invalid percent-escape hex digit".to_string())?;
            let val = (hi << 4) | lo;
            if val == 0 {
                return Err("Encoded null byte (%00) is forbidden".to_string());
            }
            out.push(val);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }

    String::from_utf8(out).map_err(|_| "Filename is not valid UTF-8".to_string())
}

fn from_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_encode_utf8(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(to_hex_upper(b >> 4));
            out.push(to_hex_upper(b & 0x0F));
        }
    }
    out
}

fn to_hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

pub fn validate_safe_filename(name: &str) -> Result<String, String> {
    if name.trim().is_empty() {
        return Err("اسم الملف فارغ.".to_string());
    }
    if name.len() > 200 {
        return Err("اسم الملف يتجاوز الحد الأقصى (200 بايت).".to_string());
    }
    if name == "." || name == ".." {
        return Err("أسماء المسار النسبية غير مسموحة.".to_string());
    }
    if name.to_ascii_lowercase().starts_with(".jisr_tmp_") {
        return Err("بادئة الملف المؤقت محجوزة للنظام.".to_string());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("لا يُسمح بنقطة أو مسافة في نهاية اسم الملف.".to_string());
    }

    for c in name.chars() {
        if c == '\0' || c.is_control() {
            return Err("اسم الملف يحتوي على محارف تحكم غير صالحة.".to_string());
        }
        if matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*') {
            return Err("اسم الملف يحتوي على محارف مسار أو نظام محظورة.".to_string());
        }
    }

    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let upper = stem.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        return Err("اسم جهاز ويندوز محجوز وغير مسموح.".to_string());
    }

    Ok(name.to_string())
}

fn is_safe_root_dir(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return false;
    }
    let attrs = meta.file_attributes();
    (attrs & FILE_ATTRIBUTE_REPARSE_POINT) == 0
}

pub fn is_safe_entry_metadata(meta: &fs::Metadata, allow_symlinks: bool) -> bool {
    if !allow_symlinks && meta.file_type().is_symlink() {
        return false;
    }
    let attrs = meta.file_attributes();
    if !allow_symlinks && (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return false;
    }
    if (attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)) != 0 {
        return false;
    }
    true
}

fn list_safe_entries(dir: &Path) -> Vec<FileEntryInfo> {
    if !is_safe_root_dir(dir) {
        return Vec::new();
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let path = item.path();
        let Some(name_os) = path.file_name() else {
            continue;
        };
        let name = name_os.to_string_lossy().to_string();
        if name.starts_with(".jisr_tmp_") {
            continue;
        }
        if validate_safe_filename(&name).is_err() {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() || !is_safe_entry_metadata(&meta, false) {
            continue;
        }
        entries.push(FileEntryInfo {
            name,
            size_bytes: meta.len(),
            modified_at: metadata_modified_iso(&meta),
        });
    }
    entries.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then_with(|| a.name.cmp(&b.name)));
    entries
}

fn metadata_modified_iso(meta: &fs::Metadata) -> String {
    meta.modified()
        .ok()
        .map(|st| {
            let dt: DateTime<Utc> = st.into();
            dt.to_rfc3339_opts(SecondsFormat::Secs, true)
        })
        .unwrap_or_else(|| Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true))
}

fn ensure_canonical_folder(primary_base: &Path, folder_name: &str, fallback_base: &Path) -> PathBuf {
    for base in [primary_base, fallback_base] {
        let candidate = base.join(folder_name);
        // Inspect the original entry before canonicalization can hide a junction.
        if fs::create_dir_all(&candidate).is_err() || !is_safe_root_dir(&candidate) {
            continue;
        }
        if let (Ok(parent), Ok(canon)) = (fs::canonicalize(base), fs::canonicalize(&candidate)) {
            if canon == parent.join(folder_name) && is_safe_root_dir(&canon) {
                return canon;
            }
        }
    }
    // Never pin the target of a redirected fallback directory.
    fallback_base.join(folder_name)
}

pub fn query_free_disk_bytes(dir: &Path) -> Result<u64, String> {
    let mut wide: Vec<u16> = dir.as_os_str().to_string_lossy().encode_utf16().collect();
    wide.push(0);
    let mut free_available: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut total_free: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_available,
            &mut total_bytes,
            &mut total_free,
        )
    };
    if ok == 0 {
        Err("Failed to query disk free space via GetDiskFreeSpaceExW".to_string())
    } else {
        Ok(free_available)
    }
}
