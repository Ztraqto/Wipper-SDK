//! The timelapse of a DAW project (1.1.0, docs/timelapse-1.1.0.md): what the plugin and the
//! timelapse's Engine agree on.
//!
//! - The timelapse is recorded by an Engine process of its own (`wipper-engine timelapse`): one
//!   process cannot duplicate a monitor twice, and what happens to it leaves the normal
//!   recordings alone.
//! - The plugin leaves a [`Job`] for each project whose timelapse is on (`requests/timelapse/<the
//!   instance's key>.json`) and changes it when the timelapse is turned off or the project is
//!   closed. A job counts as long as its instance lives, so a DAW that crashed ends it too.
//! - The Engine records the job that came first (one timelapse at a time on the computer) and
//!   says what it does in [`State`].

use crate::request::{self, Audio, Request, Video};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

/// The folder of the exported videos, in the folder of the recordings.
pub const FOLDER: &str = "Timelapse";
/// The folder in it of what they are made of: the segments and the production records.
pub const DATA: &str = ".tldata";
/// The choices of the time between two pictures of a fast timelapse (ms); shown at [`FPS`].
pub const INTERVALS: [u32; 4] = [500, 1_000, 2_000, 5_000];
/// What the user can type instead (ms), in steps of the first.
pub const INTERVAL_RANGE: [u32; 2] = [100, 60_000];
/// The frame rate a fast timelapse plays at.
pub const FPS: u32 = 30;

/// What makes a recording a segment of a timelapse ([`Request::timelapse`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Segment {
    /// The timelapse it belongs to.
    pub id: String,
    /// The time between two pictures (ms, no sound); 0: in full length, with sound.
    pub interval_ms: u32,
    /// When it was started (ms since 1970, UTC); set by the Engine.
    pub started_ms: u64,
}

impl Segment {
    pub fn fast(&self) -> bool {
        self.interval_ms > 0
    }
}

/// What stays the same in every part of a timelapse, so that they can become one video: set when
/// it begins.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Format {
    pub canvas: [u32; 2],
    pub max: [u32; 2],
    pub fps: u32,
    pub codec: String,
}

impl Format {
    /// The format of a timelapse that begins with `r` on a picture of `canvas`.
    pub fn of(r: &Request, canvas: [u32; 2]) -> Format {
        Format {
            canvas,
            max: [r.video.max_width, r.video.max_height],
            fps: r.video.fps,
            codec: r.video.codec.clone(),
        }
    }

    pub fn apply(&self, r: &mut Request) {
        r.canvas = Some(self.canvas);
        [r.video.max_width, r.video.max_height] = self.max;
        r.video.fps = self.fps;
        r.video.codec.clone_from(&self.codec);
    }
}

/// The size of the picture (pixels) of a timelapse that begins with what is at `rect` on the screen,
/// cut to `crop` ([`request::Layer::crop`]).
pub fn canvas_size(rect: [i32; 4], crop: [f32; 4]) -> [u32; 2] {
    /// More than any screen has; a region a program made up stays a number to calculate with.
    const LARGEST: f32 = 65_536.0;
    // macOS counts in points: a Retina display has two pixels in each.
    let scale = if cfg!(target_os = "macos") { 2.0 } else { 1.0 };
    let crop = request::crop_window(crop);
    // Even, as videos are; a line more, so that the picture is not scaled.
    let side = |from: i32, to: i32, part: f32| {
        let pixels = to.saturating_sub(from).max(2) as f32 * part * scale;
        (pixels.round().clamp(2.0, LARGEST) as u32).next_multiple_of(2)
    };
    [
        side(rect[0], rect[2], crop[2] - crop[0]),
        side(rect[1], rect[3], crop[3] - crop[1]),
    ]
}

/// Makes the settings those of a part of a timelapse: one kind of file, whatever the settings are
/// for, so that what a crash leaves can be finished, and the parts can be joined. The encoder has
/// to be Wipper's own ("mf").
pub fn joinable(video: &mut Video, audio: &mut Audio) {
    video.container = "mp4".into();
    if !matches!(video.codec.as_str(), "h264" | "hevc") {
        video.codec = "h264".into();
    }
    video.b_frames = 0;
    if !matches!(audio.codec.as_str(), "aac") || audio.kbps == 0 {
        audio.codec = "aac".into();
        audio.kbps = 192;
    }
    audio.sample_rate = 48_000;
    audio.normalize_lufs = 0.0;
    (audio.tracks, audio.daw_tracks, audio.mic_tracks) = (1, 1, 1);
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    /// What to record. A change of it (but for what only follows the windows) begins a new segment.
    pub request: Request,
    /// When the timelapse was asked for (ms since 1970): the first one is recorded.
    pub since_ms: u64,
    /// Not empty: it is over, and why ([`end`]).
    pub ended: String,
}

/// Why a segment ended.
pub mod end {
    /// The timelapse was turned off.
    pub const OFF: &str = "off";
    /// The project or the DAW was closed.
    pub const CLOSED: &str = "closed";
    /// The settings changed.
    pub const CHANGED: &str = "changed";
    /// Long segments are split.
    pub const SPLIT: &str = "split";
    /// A video of the timelapse was asked for: what was recorded until then is in it.
    pub const EXPORT: &str = "export";
    /// Neither the DAW nor a plugin was in front for long.
    pub const AWAY: &str = "away";
    /// The drive ran low on room.
    pub const SPACE: &str = "space";
    /// The recording failed.
    pub const FAILED: &str = "failed";
    /// The Engine stopped (a crash, a power cut); recovered later.
    pub const CRASH: &str = "crash";
}

/// What the timelapse's Engine does, for the editors.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// When it was written (ms since 1970).
    pub at_ms: u64,
    /// The Engine's process that wrote it (0: an Engine before 1.1.3).
    pub pid: u32,
    /// The instance, the project and the timelapse it is about.
    pub key: u64,
    pub project: String,
    pub id: String,
    pub doing: Doing,
    /// The Engine's words for a problem, as in [`crate::engine::EngineInfo::error`].
    pub message: String,
    /// The segment being recorded.
    pub file: String,
    /// How long it plays, and its size.
    pub seconds: f64,
    pub bytes: u64,
    /// Since when it is recorded (ms since 1970, and the time zone, minutes east of UTC), the time
    /// between two of its pictures (0: in full length), and how much of it nobody worked.
    pub started_ms: u64,
    pub utc_offset_minutes: i32,
    pub interval_ms: u32,
    pub idle_ms: u64,
    /// The exports that run or just ended.
    pub exports: Vec<Export>,
}

impl State {
    /// Whether it still holds: written within `within_ms`, or its Engine lives, which writes one
    /// every second but on a busy drive waits for it.
    pub fn holds(&self, within_ms: u64) -> bool {
        self.holds_with(within_ms, running)
    }

    fn holds_with(&self, within_ms: u64, engine_runs: impl FnOnce() -> bool) -> bool {
        now_ms().abs_diff(self.at_ms) < within_ms
            || (self.pid != 0 && engine_runs() && crate::engine::process_alive(self.pid))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Doing {
    #[default]
    Idle,
    Recording,
    /// Nothing to record now: the DAW is minimized or cannot be seen, or (fast) nothing changes.
    Hidden,
    Still,
    /// Another program is in front: only work in the DAW and its plugins is recorded.
    Away,
    /// No room on the drives.
    NoSpace,
    Problem,
}

/// A video made of a timelapse's segments.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Export {
    /// The request's id ([`ExportJob::id`]).
    pub id: u64,
    pub timelapse: String,
    /// 0 to 1.
    pub progress: f32,
    pub done: bool,
    pub file: String,
    pub error: String,
}

/// What the cards of a video say, and so where they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cards {
    /// Which day it is, where it goes on on another day than before
    /// ([`crate::record::days`]): the line, with `{n}`, `{date}` and `{zone}` in it.
    Days(String),
    /// When it stopped and went on, at every stop: the words for the two.
    Stops([String; 2]),
}

/// The user's choice of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStyle {
    #[default]
    Days,
    Stops,
}

impl CardStyle {
    pub const ALL: [CardStyle; 2] = [CardStyle::Days, CardStyle::Stops];
}

/// "動画に書き出す": the segments of a timelapse into one video. The one being recorded is closed for
/// it, and the recording goes on in a new one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportJob {
    pub id: u64,
    /// The folder of the segments (`Timelapse/.tldata`), and the timelapse.
    pub folder: String,
    /// More folders with segments of it: the user chose another one, or the first drive was full.
    pub more: Vec<String>,
    pub timelapse: String,
    /// The start of the file's name (the project's name).
    pub name: String,
    /// 0: as recorded; else a silent version with the full-length segments this many times as fast
    /// (the fast ones stay as they are).
    pub speed: u32,
    /// The bit rate of what is encoded for it, when `speed` is not 0.
    pub quality: ExportQuality,
    /// Without the sound of the full-length segments.
    pub silent: bool,
    /// The time nobody worked in the DAW ([`crate::record::Entry::idle`]) is left out.
    pub skip_idle: bool,
    /// Three seconds of black with white text where the recording stopped and went on later.
    /// None: no such cards.
    pub cards: Option<Cards>,
    /// The file to write (a number is added when it is there already); "": one named after the
    /// project, in `dir` ("": beside the first folder of the segments).
    pub out: String,
    pub dir: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportQuality {
    High,
    #[default]
    Standard,
    Small,
}

impl ExportQuality {
    pub const ALL: [ExportQuality; 3] = [
        ExportQuality::High,
        ExportQuality::Standard,
        ExportQuality::Small,
    ];
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The mutex the timelapse's Engine holds.
pub fn mutex_name() -> String {
    format!("Local\\Ztraqto.Wipper.Timelapse{}", crate::suffix())
}

/// Whether the timelapse's Engine runs.
pub fn running() -> bool {
    crate::engine::holds(&mutex_name())
}

/// The folder of the jobs and the state.
pub fn dir() -> PathBuf {
    request::dir().join("timelapse")
}

/// Where the segments being written are listed, for the next Engine (apart from the normal
/// recordings' list: each Engine finishes only its own).
pub fn recovery_dir() -> PathBuf {
    dir().join("recovery")
}

/// Whether an Engine left segments to finish.
pub fn unfinished() -> bool {
    std::fs::read_dir(recovery_dir()).is_ok_and(|mut e| e.next().is_some())
}

fn job_path(key: u64) -> PathBuf {
    dir().join(format!("{key:016x}.job.json"))
}

fn export_path(id: u64) -> PathBuf {
    dir().join(format!("{id:016x}.export.json"))
}

fn state_path() -> PathBuf {
    dir().join("state.json")
}

/// Writes `value` whole: a temporary file renamed over the old one.
pub fn write_json(path: &std::path::Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let tmp = path.with_extension(format!("{:016x}.tmp", crate::new_id()));
    request::write_new(&tmp, &bytes, Some(path))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Option<T> {
    load_json(path).ok().flatten()
}

/// None: there is no such file.
fn load_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> io::Result<Option<T>> {
    let failed =
        |e: io::Error| io::Error::new(e.kind(), format!("cannot read {}: {e}", path.display()));
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| failed(e.into())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(failed(e)),
    }
}

/// One that is gone already is fine: the Engine and who asked it both take files away.
fn remove_file(path: &std::path::Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(io::Error::new(
            e.kind(),
            format!("cannot remove {}: {e}", path.display()),
        )),
        _ => Ok(()),
    }
}

pub fn write_job(job: &Job) -> io::Result<()> {
    write_json(&job_path(job.request.key), job)
}

pub fn read_job(key: u64) -> Option<Job> {
    read_json(&job_path(key))
}

/// The timelapse of `key` is over (`why`: [`end`]): the Engine removes the job when it has ended
/// the segment.
pub fn end_job(key: u64, why: &str) -> io::Result<()> {
    if !running() {
        return remove_job(key);
    }
    let Some(mut job) = load_json::<Job>(&job_path(key))? else {
        return Ok(());
    };
    if !job.ended.is_empty() {
        return Ok(());
    }
    job.ended = why.into();
    write_job(&job)
}

pub fn remove_job(key: u64) -> io::Result<()> {
    remove_file(&job_path(key))
}

fn files(ending: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir()) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with(ending))
        .collect()
}

/// Every job, the oldest first.
pub fn jobs() -> Vec<Job> {
    let mut jobs: Vec<Job> = files(".job.json")
        .iter()
        .filter_map(|p| read_json(p))
        .collect();
    jobs.sort_by_key(|j| (j.since_ms, j.request.key));
    jobs
}

pub fn write_export(job: &ExportJob) -> io::Result<()> {
    write_json(&export_path(job.id), job)
}

/// The exports asked for; taken ones are [`remove_export`]d when they ended.
pub fn exports() -> Vec<ExportJob> {
    files(".export.json")
        .iter()
        .filter_map(|p| read_json(p))
        .collect()
}

/// Ends an export's request: it is done, or the user cancelled it (the Engine stops it).
pub fn remove_export(id: u64) -> io::Result<()> {
    remove_file(&export_path(id))
}

pub fn write_state(state: &State) -> io::Result<()> {
    write_json(&state_path(), state)
}

/// What the Engine does now: the state it wrote last, while it [holds](State::holds).
pub fn read_state() -> Option<State> {
    last_state().filter(|s| s.holds(4_000))
}

/// The state the Engine wrote last, however long ago: what an export came to stays in it when the
/// Engine quits.
pub fn last_state() -> Option<State> {
    read_json(&state_path())
}

/// Whether `new` is recorded in the same segment as `old`: only what follows the windows differs.
/// (A new name of the project ends it: the files of the next one begin with it.)
pub fn same_segment(old: &Request, new: &Request) -> bool {
    let plain = |r: &Request| {
        let mut r = r.clone();
        r.masks.clear();
        r.recording_revision = None;
        if let Some(t) = &mut r.timelapse {
            t.started_ms = 0;
        }
        r
    };
    plain(old) == plain(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state the drive kept late still tells what the Engine does; one of an Engine that is gone
    /// does not, nor one of an Engine before 1.1.3, which does not say who wrote it.
    #[test]
    fn a_late_state_holds_while_its_engine_lives() {
        let state = |age: u64, pid| State {
            at_ms: now_ms() - age,
            pid,
            ..State::default()
        };
        let me = std::process::id();
        let holds = |engine_runs: bool| {
            [state(0, 0), state(9_000, me), state(9_000, 0)]
                .map(|s| s.holds_with(4_000, || engine_runs))
        };
        assert_eq!(holds(false), [true, false, false]);
        assert_eq!(holds(true), [true, true, false]);
        // Another Engine than the one that wrote it: no process has this id.
        assert!(!state(9_000, u32::MAX - 1).holds_with(4_000, || true));
    }

    #[test]
    fn a_segment_goes_on_through_what_follows_the_windows_but_not_a_new_name() {
        let old = Request {
            key: 4,
            project: Some(crate::project::Project::new("A")),
            timelapse: Some(Segment {
                id: "t".into(),
                interval_ms: 1_000,
                started_ms: 5,
            }),
            ..Request::default()
        };
        let mut new = old.clone();
        new.masks = vec![[0, 0, 5, 5]];
        new.timelapse.as_mut().unwrap().started_ms = 9;
        assert!(same_segment(&old, &new));
        let mut named = new.clone();
        named.project.as_mut().unwrap().name = "B".into();
        assert!(!same_segment(&old, &named));
        new.timelapse.as_mut().unwrap().interval_ms = 2_000;
        assert!(!same_segment(&old, &new));
        let other = Request {
            project: Some(crate::project::Project::new("A")),
            ..old.clone()
        };
        assert!(
            !same_segment(&old, &other),
            "another project of the same name"
        );
    }
}
