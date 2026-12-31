//! The Engine's channel (Engine -> editors): a fuller status as JSON, and the preview.
//!
//! One MegaLink channel ([`channel`]), written by the Engine: [`TAG_INFO`] records (an
//! [`EngineInfo`] as JSON, every 250 ms while an editor reads) and [`TAG_PREVIEW`] records (a
//! small RGBA picture of what is recorded: [`PREVIEW_HEADER`] bytes, then `width * height * 4`).

use serde::{Deserialize, Serialize};

pub fn channel() -> String {
    format!("engine{}", super::suffix())
}

/// What stands before the version in the Engine's file, as "1.1.3" and a NUL (since 1.1.3): for a
/// program that chooses between Engines without starting them.
pub const VERSION_MARK: &str = "wipper-engine-version:";

/// Whether an Engine runs: it holds its named mutex ([`crate::engine_mutex_name`]).
pub fn running() -> bool {
    holds(&crate::engine_mutex_name())
}

/// Whether an Engine process holds the mutex `name`.
#[cfg(windows)]
pub(crate) fn holds(name: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `name` is a live, NUL-terminated UTF-16 string.
    let handle = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
    if handle.is_null() {
        return false;
    }
    // SAFETY: the handle just opened, used nowhere else.
    unsafe { CloseHandle(handle) };
    true
}

/// Whether process `pid` runs (when it cannot be told, it counts as running).
#[cfg(windows)]
pub fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: plain values; the handle is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        // SAFETY: reads this thread's last error. An invalid parameter: no such process.
        return unsafe { GetLastError() } != ERROR_INVALID_PARAMETER;
    }
    let mut code = 0u32;
    // SAFETY: the handle just opened, used nowhere else; `code` lives through the call.
    let known = unsafe {
        let known = GetExitCodeProcess(process, &mut code);
        CloseHandle(process);
        known
    };
    known == 0 || code == STILL_ACTIVE as u32
}

/// Whether process `pid` runs, also as another user.
#[cfg(unix)]
pub fn process_alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks.
    let found = unsafe { libc::kill(pid as libc::pid_t, 0) } == 0;
    found || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Unix: the Engine holds an exclusive `flock` on its lock file ([`crate::paths::lock`]).
#[cfg(unix)]
pub(crate) fn holds(name: &str) -> bool {
    use std::os::fd::AsRawFd;
    let Ok(f) = std::fs::OpenOptions::new()
        .read(true)
        .open(crate::paths::lock(name))
    else {
        return false;
    };
    // Free: no Engine (the lock is let go at once, with the file). Taken: one runs.
    // SAFETY: the descriptor belongs to `f`, which outlives the call.
    unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) != 0 }
}

pub const RING_BYTES: usize = 8 << 20;
pub const TAG_INFO: u32 = u32::from_le_bytes(*b"WIN1");
pub const TAG_PREVIEW: u32 = u32::from_le_bytes(*b"WPV1");
/// Preview record header: width (u32), height (u32), the recorded instance's key (u64).
pub const PREVIEW_HEADER: usize = 16;
/// The preview's largest size.
pub const PREVIEW_MAX: (u32, u32) = (640, 360);
/// The preview's frame interval (about 30 frames a second, when the picture changes).
pub const PREVIEW_INTERVAL_MS: u64 = 33;

/// Why there is no picture, as the Engine says it (in [`EngineInfo::error`] or
/// [`EngineInfo::preview_error`], maybe with more around it): the editor has its own words for
/// these.
pub const SOURCE_UNAVAILABLE: &str = "Capture source unavailable";
/// macOS: no Screen Recording permission. It is asked for, and given to, the program Wipper runs in.
pub const SCREEN_NOT_ALLOWED: &str = "macOS does not allow screen recording: turn on the DAW (the program Wipper runs in) in System Settings > Privacy & Security > Screen Recording, then restart it";

pub fn preview_header(width: u32, height: u32, key: u64) -> [u8; PREVIEW_HEADER] {
    let mut h = [0u8; PREVIEW_HEADER];
    h[0..4].copy_from_slice(&width.to_le_bytes());
    h[4..8].copy_from_slice(&height.to_le_bytes());
    h[8..16].copy_from_slice(&key.to_le_bytes());
    h
}

/// (width, height, key) of a preview record.
pub fn read_preview_header(b: &[u8]) -> Option<(u32, u32, u64)> {
    let b = b.get(..PREVIEW_HEADER)?;
    Some((
        u32::from_le_bytes(b[0..4].try_into().ok()?),
        u32::from_le_bytes(b[4..8].try_into().ok()?),
        u64::from_le_bytes(b[8..16].try_into().ok()?),
    ))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EngineInfo {
    pub version: String,
    pub pid: u32,
    /// "idle", "recording", "paused", "finishing".
    pub state: String,
    pub key: u64,
    pub take: u64,
    /// Most recent Start for each instance, in start order, independent of finish order.
    pub takes: Vec<(u64, u64)>,
    pub finishing: Vec<(u64, u64)>,
    pub closing_files: Vec<String>,
    /// Repeated across publications so readers can see every outcome of a single tick.
    pub outcomes: Vec<Outcome>,
    pub seconds: f64,
    /// Bytes written so far.
    pub bytes: u64,
    /// Bytes a minute at the bitrate of the last 10 seconds.
    pub bytes_per_minute: f64,
    pub video: Option<[u32; 2]>,
    pub frames: u64,
    pub hardware: bool,
    pub lost_records: u64,
    pub gaps: u32,
    pub drift_ms: f64,
    pub sample_rate: f64,
    /// The microphone's level (peak, linear), when it is on.
    pub mic_level: f32,
    pub playback_level: f32,
    pub preview_error: Option<(u64, String)>,
    pub error: String,
    /// Only recordings update these fields. Fit has its own input, output and result.
    pub file: String,
    pub last_file: String,
    pub last_key: u64,
    pub last_take: u64,
    pub job: String,
    pub job_key: u64,
    pub job_id: u64,
    pub job_file: String,
    pub job_progress: f32,
    pub job_result: String,
    /// The plugins the Engine runs (the user turned on).
    pub plugins: Vec<PluginState>,
    /// The microphones (and other inputs) of the system: (id, name), for the settings.
    pub mics: Vec<(String, String)>,
    /// What Wipper's processes use (macOS only: on Windows the editor measures it itself).
    pub usage: Usage,
}

/// How much of the computer all of Wipper's processes use. None: not measured (which is not 0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// The share of the processor, 0..1 of all its cores.
    pub cpu: Option<f32>,
    /// Bytes.
    pub memory: Option<u64>,
}

const HISTORY_LIMIT: usize = 64;

/// Final recording and conversion results, or an operation rejected before it could start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutcomeKind {
    Saved,
    Recovered,
    SaveFailed,
    Fitted,
    Unchanged,
    FitFailed,
    Rejected,
}

/// A result is identified by its request and take, even when other jobs finish first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub key: u64,
    /// The stop or job request, zero for an automatic finish.
    pub id: u64,
    /// The recording id. Always zero for a fit.
    pub take: u64,
    pub kind: OutcomeKind,
    /// The intended recording path or the job's input, and the actual result (empty on failure).
    pub source: String,
    pub file: String,
    pub stamp: Option<FileStamp>,
    pub message: String,
}

impl Outcome {
    pub fn is_recording(&self) -> bool {
        matches!(
            self.kind,
            OutcomeKind::Saved | OutcomeKind::Recovered | OutcomeKind::SaveFailed
        )
    }

    pub fn is_fit(&self) -> bool {
        matches!(
            self.kind,
            OutcomeKind::Fitted | OutcomeKind::Unchanged | OutcomeKind::FitFailed
        )
    }

    /// Require the exact Stop receipt before applying a keep or discard decision.
    pub fn matches_stop(&self, stop: crate::operation::Operation) -> bool {
        self.is_recording()
            && stop.op == crate::Op::Stop
            && self.key == stop.key
            && self.take == stop.take
            && self.id == stop.id
            && self.take != 0
    }
}

impl EngineInfo {
    /// Record start order independently of completion order and conversion jobs.
    pub fn started(&mut self, key: u64, take: u64) {
        self.takes.retain(|(k, _)| *k != key);
        self.takes.push((key, take));
        if self.takes.len() > HISTORY_LIMIT {
            self.takes.remove(0);
        }
    }

    pub fn latest_take(&self, key: u64) -> Option<u64> {
        self.takes
            .iter()
            .rev()
            .find(|(k, _)| *k == key)
            .map(|(_, t)| *t)
    }

    /// An older take finishing late must not replace the most recently started recording.
    pub fn outcome(&mut self, result: Outcome) {
        if result.is_recording() && self.takes.last() == Some(&(result.key, result.take)) {
            self.last_key = result.key;
            self.last_take = result.take;
            self.last_file.clone_from(&result.file);
        }
        self.outcomes.push(result);
        if self.outcomes.len() > HISTORY_LIMIT {
            self.outcomes.remove(0);
        }
    }

    /// Return only the latest take's own outcome, including a failure or partial recovery.
    pub fn recording(&self, key: u64) -> Option<&Outcome> {
        let take = self.latest_take(key)?;
        self.outcomes
            .iter()
            .rev()
            .find(|o| o.key == key && o.take == take && o.is_recording())
    }

    pub fn saving(&self, key: u64) -> bool {
        self.latest_take(key)
            .is_some_and(|take| self.finishing.contains(&(key, take)))
    }

    pub fn writing(&self, file: &str) -> bool {
        !file.is_empty() && (self.file == file || self.closing_files.iter().any(|f| f == file))
    }

    pub fn fitting(&self) -> bool {
        !self.job.is_empty() && self.job_result.is_empty()
    }
}

/// The identity of a saved file, including replacements at the same path. Failure to obtain
/// it disables automatic disposal. Opening a file is never necessary in the audio callback.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStamp {
    volume: u64,
    number: u64,
    pub bytes: u64,
    pub modified: std::time::SystemTime,
    created: Option<std::time::SystemTime>,
}

impl FileStamp {
    fn history_marker(self, path: &std::path::Path) -> Option<std::path::PathBuf> {
        let nanos = |t: std::time::SystemTime| {
            t.duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_nanos())
        };
        let created = self.created.and_then(nanos).unwrap_or_default();
        let name = format!(
            "{:x}-{:x}-{:x}-{:x}-{created:x}",
            self.volume,
            self.number,
            self.bytes,
            nanos(self.modified)?
        );
        Some(path.parent()?.join(".wipper").join("history").join(name))
    }

    pub fn remember(self, path: &std::path::Path) -> std::io::Result<()> {
        let marker = self
            .history_marker(path)
            .ok_or_else(|| std::io::Error::other("invalid history path or timestamp"))?;
        std::fs::create_dir_all(&marker)
    }

    pub fn completed(self, path: &std::path::Path) -> bool {
        self.history_marker(path)
            .is_some_and(|marker| marker.is_dir())
    }

    pub fn read(path: &str) -> Option<Self> {
        let file = std::fs::File::open(path).ok()?;
        Self::of(&file, path)
    }

    /// Reject a symlink at the supplied path even when its target opened successfully.
    pub fn of(file: &std::fs::File, path: &str) -> Option<Self> {
        let meta = file.metadata().ok()?;
        if !meta.is_file() || std::fs::symlink_metadata(path).ok()?.is_symlink() {
            return None;
        }
        #[cfg(unix)]
        let (volume, number) = {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino())
        };
        #[cfg(windows)]
        let (volume, number) = {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::{
                BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
            };
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            // SAFETY: the borrowed file keeps its handle live until the call returns, and info
            // is writable.
            if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
                return None;
            }
            (
                u64::from(info.dwVolumeSerialNumber),
                (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            )
        };
        #[cfg(not(any(unix, windows)))]
        let (volume, number) = (0, 0);
        Some(Self {
            volume,
            number,
            bytes: meta.len(),
            modified: meta.modified().ok()?,
            created: meta.created().ok(),
        })
    }

    /// Identity while writing a copy. Length and modification time may change on close.
    pub fn same_file(self, other: Self) -> bool {
        self.volume == other.volume && self.number == other.number && self.created == other.created
    }

    pub fn matches(self, path: &str) -> bool {
        Self::read(path) == Some(self)
    }
}

/// A plugin as the Engine runs it, for the editors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginState {
    pub id: String,
    /// "starting", "running", "stopped" (it failed; `status` says why).
    pub state: String,
    /// The plugin's status line and its level (`WIPPER_STATUS_*`: 0 off ... 4 error).
    pub level: u32,
    pub status: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(key: u64, take: u64, kind: OutcomeKind, file: &str) -> Outcome {
        Outcome {
            key,
            take,
            id: take + 1,
            kind,
            file: file.into(),
            source: file.into(),
            stamp: None,
            message: String::new(),
        }
    }

    #[test]
    fn the_usage_is_optional() {
        // An Engine from before it.
        let old: EngineInfo = serde_json::from_str(r#"{"version":"0.3.0","pid":7}"#).unwrap();
        assert_eq!((old.pid, old.usage), (7, Usage::default()));
        let info = EngineInfo {
            usage: Usage {
                cpu: Some(0.25),
                memory: Some(1 << 30),
            },
            ..Default::default()
        };
        let json = serde_json::to_string(&info).unwrap();
        assert_eq!(serde_json::from_str::<EngineInfo>(&json).unwrap(), info);
    }

    #[test]
    fn recording_order_is_independent_of_fit_and_finalizer_order() {
        let mut info = EngineInfo::default();
        info.started(1, 10);
        info.started(2, 11);
        info.started(2, 12);
        info.finishing.push((2, 11));
        info.closing_files.push("earlier.mp4".into());
        info.outcome(result(2, 12, OutcomeKind::Saved, "current.mp4"));
        info.outcome(result(2, 11, OutcomeKind::Saved, "earlier.mp4"));
        info.outcome(result(1, 10, OutcomeKind::Saved, "first.mp4"));
        info.outcome(result(1, 0, OutcomeKind::Fitted, "copy.mp4"));
        info.outcome(result(1, 0, OutcomeKind::Unchanged, "first.mp4"));
        assert_eq!(info.takes.last(), Some(&(2, 12)));
        assert_eq!(info.recording(2).unwrap().file, "current.mp4");
        assert_eq!(info.recording(1).unwrap().file, "first.mp4");
        assert_eq!((info.last_key, info.last_take), (2, 12));
        assert_eq!(info.last_file, "current.mp4");
        assert!(!info.saving(2));
        assert!(info.writing("earlier.mp4"));
        info.started(2, 13);
        assert!(info.recording(2).is_none());
        info.outcome(result(2, 13, OutcomeKind::SaveFailed, ""));
        assert!(info.last_file.is_empty());
        assert_eq!(info.recording(2).unwrap().kind, OutcomeKind::SaveFailed);
    }
}
