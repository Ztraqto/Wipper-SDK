//! Timelapses: the work in the program as a silent fast video or in full length with sound, over
//! as many sessions as it takes, beside the normal recordings.
//!
//! - **Record** ([`Recorder::start_timelapse`]): the timelapse goes on while the program runs, and
//!   goes on where it was when the program starts it again with the same [`Timelapse::id`]. An
//!   Engine process of its own records it, in segments, and only while the program (or one it
//!   started) is in front. The computer records one timelapse at a time: the first asked for.
//! - **What there is** ([`list`], [`check`]): every timelapse in the user's Wipper folders, a DAW
//!   project's too, and whether its files are still those its production record names.
//! - **Export** ([`export`]): its segments as one video, also while it is being recorded.
//!
//! Nothing here is for the audio thread: the calls read and write small files ([`check`] reads the
//! whole videos).

use crate::recorder::{Shared, lock};
use crate::{Error, ErrorKind, Recorder, Result, canvas, engine};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wipper_protocol::project::Project;
use wipper_protocol::record::{self, Entry};
use wipper_protocol::request::{Request, Target};
use wipper_protocol::timelapse::{self as link, Doing, ExportJob, Format, Job, Segment, end};

pub use link::{Cards, ExportQuality};
pub use record::Trouble;

/// How often the job is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// An Engine that did not come up is started again after this long.
const RELAUNCH_AFTER: Duration = Duration::from_secs(5);
/// What an export came to is waited for this long after the Engine took its request away.
const RESULT_WITHIN: Duration = Duration::from_secs(5);
const MAX_ID: usize = 64;

/// How a timelapse is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A picture every so many ms (100 to 60000), played at 30 a second, without sound; none
    /// while nothing changes.
    Fast(u32),
    /// In full length, with sound.
    Full,
}

impl Default for Mode {
    fn default() -> Self {
        Self::Fast(1_000)
    }
}

/// A timelapse to record. What it shows, its quality and its folder are the recorder's.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Timelapse {
    /// Which one it is: the program keeps the id with its document and gives the same one to go on
    /// with it. 1 to 64 letters, digits, `-` and `_` (a UUID).
    pub id: String,
    /// The start of the files' names, what was made (""= the recorder's file name).
    pub name: String,
    pub mode: Mode,
    /// The user's microphone too ([`Mode::Full`]).
    pub microphone: bool,
    /// The size of the picture; None = what is recorded has when the timelapse begins. It stays as
    /// it was at the timelapse's first segment, as do the largest size, the frame rate and the
    /// codec of the recorder's quality.
    pub canvas: Option<[u32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TimelapseState {
    #[default]
    Off,
    /// The Engine has not begun yet.
    Starting,
    Recording,
    /// Nothing is recorded now: the source is minimized or cannot be seen...
    Hidden,
    /// ...nothing changes (a fast one)...
    Still,
    /// ...or another program is in front.
    Away,
    /// The drives are full.
    NoSpace,
    /// Another program's or project's timelapse is being recorded: this one begins when that ends.
    Other,
    /// It cannot be recorded now, the error says why; it is tried again.
    Problem,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TimelapseStatus {
    pub state: TimelapseState,
    /// The timelapse's id ("" while it is not known).
    pub id: String,
    /// The segment being recorded ("" while there is none): its file, how long it plays, its size.
    /// The earlier ones are in [`list`].
    pub file: String,
    pub seconds: f64,
    pub bytes: u64,
    pub error: String,
}

/// What the recorder's timelapse is to be, kept up by the recorder's worker.
#[derive(Default)]
pub(crate) struct Control {
    wanted: Option<Wanted>,
    looked: Option<Instant>,
    launched: Option<Instant>,
}

struct Wanted {
    request: Request,
    since_ms: u64,
    /// The format every segment has; None until the source was seen.
    format: Option<Format>,
    /// The source could not be measured yet.
    hidden: bool,
    error: String,
}

impl Recorder {
    /// Records a timelapse with the recorder's settings as they are now, until
    /// [`Recorder::stop_timelapse`] or the recorder's end. Called again while one is recorded, it
    /// changes it: another segment begins. [`Recorder::timelapse_status`] tells what it does.
    ///
    /// Independent of [`Recorder::start`]: both can record at once. [`Mode::Full`] needs a sound
    /// ([`Recorder::audio_sender`], or the system's).
    pub fn start_timelapse(&self, timelapse: &Timelapse) -> Result<()> {
        let mut request = self.request_of(timelapse)?;
        let mut format = read_format(&timelapse.id)?;
        if format.is_none()
            && let Some(canvas) = timelapse.canvas
        {
            let new = Format::of(&request, canvas);
            save_format(&timelapse.id, &new)?;
            format = Some(new);
        }
        if let Some(format) = &format {
            format.apply(&mut request);
        }
        let mut control = lock(&self.shared.timelapse);
        let since_ms = control
            .wanted
            .as_ref()
            .map_or_else(link::now_ms, |w| w.since_ms);
        control.wanted = Some(Wanted {
            request,
            since_ms,
            format,
            hidden: false,
            error: String::new(),
        });
        control.looked = None;
        Ok(())
    }

    /// Ends the timelapse for now; its segment is closed in the background. After an error it is
    /// still on.
    pub fn stop_timelapse(&self) -> Result<()> {
        let mut control = lock(&self.shared.timelapse);
        if control.wanted.is_none() {
            return Err(Error::new(
                ErrorKind::NotFound,
                "no timelapse of this program is on",
            ));
        }
        link::end_job(self.shared.key, end::OFF)?;
        control.wanted = None;
        Ok(())
    }

    pub fn timelapse_status(&self) -> TimelapseStatus {
        let control = lock(&self.shared.timelapse);
        let Some(wanted) = &control.wanted else {
            return TimelapseStatus::default();
        };
        let mut status = status_of(true, |key| key == self.shared.key);
        if status.state == TimelapseState::Starting {
            if !wanted.error.is_empty() {
                status.state = TimelapseState::Problem;
                status.error.clone_from(&wanted.error);
            } else if wanted.hidden {
                status.state = TimelapseState::Hidden;
            }
        }
        if let Some(segment) = &wanted.request.timelapse {
            status.id.clone_from(&segment.id);
        }
        status
    }

    fn request_of(&self, t: &Timelapse) -> Result<Request> {
        check_id(&t.id)?;
        let interval_ms = match t.mode {
            Mode::Full => 0,
            Mode::Fast(ms) if (link::INTERVAL_RANGE[0]..=link::INTERVAL_RANGE[1]).contains(&ms) => {
                ms
            }
            Mode::Fast(_) => return Err(invalid("a picture every 100 to 60000 ms")),
        };
        if t.canvas
            .is_some_and(|c| c.iter().any(|s| !(2..=16_384).contains(s) || s % 2 != 0))
        {
            return Err(invalid("the picture's sides are even, 2 to 16384 pixels"));
        }
        let mut request = self.request(t.mode == Mode::Full)?;
        if request
            .layers
            .iter()
            .all(|l| matches!(l.target, Target::None | Target::Cursor))
        {
            return Err(invalid("a timelapse needs a picture: set a target"));
        }
        if wipper_protocol::format::no_sound(&request.audio) {
            if t.mode == Mode::Full {
                return Err(invalid(
                    "a full-length timelapse has sound: set a sound source, or record a fast one",
                ));
            }
            // A fast one records no sound whatever its source, and every Engine knows this one.
            request.audio.source = "plugin".into();
        }
        link::joinable(&mut request.video, &mut request.audio);
        request.audio.mic = t.mode == Mode::Full && t.microphone;
        request.encoder = "mf".into();
        request.preset.clear();
        let name = match t.name.trim() {
            "" => std::mem::take(&mut request.name),
            name => name.to_string(),
        };
        request.name.clear();
        request.project = Some(Project {
            id: t.id.clone(),
            name,
            since: String::new(),
        });
        request.timelapse = Some(Segment {
            id: t.id.clone(),
            interval_ms,
            started_ms: 0,
        });
        Ok(request)
    }
}

/// The recorder's worker: keeps the job of its timelapse as it should be, and the Engine running.
pub(crate) fn tick(shared: &Shared) {
    let mut control = lock(&shared.timelapse);
    let held = shared.hold_channel(control.wanted.is_some());
    if control.looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
        return;
    }
    control.looked = Some(Instant::now());
    let Some(wanted) = &mut control.wanted else {
        return;
    };
    match held.and_then(|()| look(shared.key, wanted)) {
        Ok(false) => return,
        Ok(true) => {}
        Err(error) => {
            wanted.error = error.message;
            return;
        }
    }
    if link::running() {
        wanted.error.clear();
    } else if control
        .launched
        .is_none_or(|t| t.elapsed() >= RELAUNCH_AFTER)
    {
        control.launched = Some(Instant::now());
        // Outside the lock: starting a process can take a while.
        drop(control);
        if let Err(error) = engine::start_timelapse(shared.engine_path().as_deref())
            && let Some(wanted) = &mut lock(&shared.timelapse).wanted
        {
            wanted.error = error.message;
        }
    }
}

/// Writes the job when it is not as wanted. Returns whether the Engine has something to do.
fn look(key: u64, wanted: &mut Wanted) -> Result<bool> {
    let old = link::read_job(key);
    if old.as_ref().is_some_and(|j| !j.ended.is_empty()) {
        // Turned off a moment ago: the Engine takes the job away when the segment is closed.
        // Without an Engine it is only in the way.
        if link::running() {
            return Ok(false);
        }
        link::remove_job(key)?;
    }
    if wanted.format.is_none() {
        let id = wanted
            .request
            .timelapse
            .as_ref()
            .map_or("", |t| t.id.as_str());
        let Some(size) = canvas::measure(&wanted.request) else {
            wanted.hidden = true;
            // What was recorded before a change of the timelapse is over.
            link::end_job(key, end::CHANGED)?;
            return Ok(false);
        };
        let format = Format::of(&wanted.request, size);
        save_format(id, &format)?;
        format.apply(&mut wanted.request);
        wanted.format = Some(format);
    }
    wanted.hidden = false;
    let same = |j: &Job| {
        j.ended.is_empty() && j.request == wanted.request && j.since_ms == wanted.since_ms
    };
    if !old.as_ref().is_some_and(same) {
        link::write_job(&Job {
            request: wanted.request.clone(),
            since_ms: wanted.since_ms,
            ended: String::new(),
        })?;
    }
    Ok(true)
}

/// The recorder goes: so does its timelapse.
pub(crate) fn close(shared: &Shared) {
    if lock(&shared.timelapse).wanted.take().is_some()
        && let Err(error) = link::end_job(shared.key, end::CLOSED)
    {
        // The Engine ends it by itself when it sees that the recorder is gone.
        eprintln!("Wipper SDK: cannot end the timelapse: {error}");
    }
}

/// What the timelapse of the instances that are `mine` does; `on`: one of them is to be recorded.
pub(crate) fn status_of(on: bool, mine: impl Fn(u64) -> bool) -> TimelapseStatus {
    let mut status = TimelapseStatus::default();
    if !on {
        return status;
    }
    status.state = TimelapseState::Starting;
    let Some(state) = link::read_state().filter(|s| s.key != 0) else {
        return status;
    };
    if !mine(state.key) {
        status.state = TimelapseState::Other;
        return status;
    }
    status.state = match state.doing {
        Doing::Idle => TimelapseState::Starting,
        Doing::Recording => TimelapseState::Recording,
        Doing::Hidden => TimelapseState::Hidden,
        Doing::Still => TimelapseState::Still,
        Doing::Away => TimelapseState::Away,
        Doing::NoSpace => TimelapseState::NoSpace,
        Doing::Problem => TimelapseState::Problem,
    };
    status.id = state.id;
    status.file = state.file;
    status.seconds = state.seconds;
    status.bytes = state.bytes;
    status.error = state.message;
    status
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidArgument, message)
}

fn check_id(id: &str) -> Result<()> {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if id.is_empty() || id.len() > MAX_ID || !id.bytes().all(plain) {
        return Err(invalid(
            "a timelapse's id has 1 to 64 letters, digits, - and _",
        ));
    }
    Ok(())
}

/// The formats of the timelapses of programs (a DAW's project keeps its own).
///
/// They are kept for good, a file of about 100 bytes for each timelapse, on purpose: a program can
/// go on with a document's timelapse after any time, and without its format the new segments could
/// not be joined with the earlier ones. The records do not tell which are over, as they can be in
/// folders only the program knows.
fn format_path(id: &str) -> PathBuf {
    wipper_protocol::paths::local()
        .join("Wipper")
        .join(format!("sdk-timelapses{}", wipper_protocol::suffix()))
        .join(format!("tl-{id}.json"))
}

/// None: the timelapse has not begun. One that cannot be read is an error, not a new beginning:
/// segments of another format could not be joined with the earlier ones.
fn read_format(id: &str) -> Result<Option<Format>> {
    let path = format_path(id);
    let failed = |why: String| {
        Error::new(
            ErrorKind::Io,
            format!("the timelapse's format {}: {why}", path.display()),
        )
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed(e.to_string())),
    };
    let format: Format = serde_json::from_slice(&bytes).map_err(|e| failed(e.to_string()))?;
    if format.canvas.iter().any(|s| *s < 2) || format.codec.is_empty() {
        return Err(failed("not a format".into()));
    }
    Ok(Some(format))
}

fn save_format(id: &str, format: &Format) -> Result<()> {
    Ok(link::write_json(&format_path(id), format)?)
}

// ---- What there is ---------------------------------------------------------------------------

/// A timelapse as its production records say, over all its folders. Only closed segments count,
/// not the one being recorded.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Info {
    pub id: String,
    pub name: String,
    pub segments: u32,
    /// The segments whose files are gone.
    pub missing: u32,
    pub has_fast: bool,
    pub has_full: bool,
    /// How long the segments play, and how long the work they show took.
    pub length_ms: u64,
    pub recorded_ms: u64,
    /// The playing time nobody worked in ([`ExportOptions::skip_idle`] leaves it out).
    pub idle_ms: u64,
    pub bytes: u64,
    /// When the last of it was recorded or exported (ms since 1970, UTC).
    pub last_ms: u64,
    /// Where its segments and records are.
    pub folders: Vec<PathBuf>,
}

/// The folders with segments and records: in the user's Wipper folders and in `dir`.
fn folders(dir: Option<&Path>) -> Result<Vec<PathBuf>> {
    let settings = wipper_protocol::defaults::load().map_err(|e| {
        Error::new(
            ErrorKind::Settings,
            format!("cannot read the Wipper settings: {e}"),
        )
    })?;
    let mut seen = BTreeSet::new();
    Ok(dir
        .map(Path::to_path_buf)
        .into_iter()
        .chain(wipper_protocol::defaults::out_dirs(
            &settings.out_dir,
            &settings.out_dir2,
            &settings.past_dirs,
        ))
        .flat_map(|main| record::data_dirs(&main))
        .filter(|f| seen.insert(f.canonicalize().unwrap_or_else(|_| f.clone())))
        .collect())
}

impl Info {
    fn add(&mut self, folder: &Path, record: &record::Record) {
        let last = record.entries.last().map_or(0, |e| e.ended_ms);
        if last >= self.last_ms {
            (self.name, self.last_ms) = (record.project.name.clone(), last);
        }
        if !self.folders.iter().any(|f| f == folder) {
            self.folders.push(folder.to_path_buf());
        }
        for e in record.segments() {
            self.segments += 1;
            self.missing += u32::from(!folder.join(&e.file).is_file());
            self.has_fast |= e.fast();
            self.has_full |= !e.fast();
            self.length_ms += e.length_ms;
            self.recorded_ms += recorded(e);
            self.idle_ms += e
                .idle
                .iter()
                .map(|[from, to]| to.saturating_sub(*from))
                .sum::<u64>();
            self.bytes += e.bytes;
        }
    }
}

/// How much work a segment shows (ms).
fn recorded(e: &Entry) -> u64 {
    if e.fast() {
        e.length_ms * u64::from(e.interval_ms) * u64::from(link::FPS) / 1_000
    } else {
        e.length_ms
    }
}

/// Every timelapse in the user's Wipper folders and in `dir` (one given to
/// [`Recorder::set_output_dir`]), the last recorded first: this program's, other programs' and DAW
/// projects'.
pub fn list(dir: Option<&Path>) -> Result<Vec<Info>> {
    let mut all: Vec<Info> = Vec::new();
    for folder in folders(dir)? {
        for (_, record) in record::records(&folder) {
            let at = all
                .iter()
                .position(|i| i.id == record.timelapse)
                .unwrap_or_else(|| {
                    all.push(Info {
                        id: record.timelapse.clone(),
                        ..Info::default()
                    });
                    all.len() - 1
                });
            all[at].add(&folder, &record);
        }
    }
    all.sort_by_key(|i| std::cmp::Reverse(i.last_ms));
    Ok(all)
}

/// Compares the timelapse's files with its production record; empty: they agree. It reads the
/// videos whole, so it can take minutes. `dir`: as for [`list`].
///
/// It finds files that were changed, exchanged or taken away after they were recorded. It does not
/// prove who made them, nor that the whole record was not made anew.
pub fn check(id: &str, dir: Option<&Path>) -> Result<Vec<Trouble>> {
    let found: Vec<_> = folders(dir)?
        .into_iter()
        .filter_map(|f| record::find(&f, id).map(|(_, r)| (f, r)))
        .collect();
    if found.is_empty() {
        return Err(no_timelapse(id));
    }
    Ok(found.iter().flat_map(|(f, r)| r.check(Some(f))).collect())
}

fn no_timelapse(id: &str) -> Error {
    Error::new(ErrorKind::NotFound, format!("no timelapse {id}"))
}

// ---- Export ----------------------------------------------------------------------------------

/// How a timelapse becomes one video (an MP4).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ExportOptions {
    /// The timelapse's id.
    pub id: String,
    /// Another folder with segments of it, as for [`list`].
    pub dir: Option<PathBuf>,
    /// 0: as recorded, nothing is encoded again. Else (2 to 1000) without sound, with what was
    /// recorded in full length this many times as fast.
    pub speed: u32,
    /// Of what `speed` encodes.
    pub quality: ExportQuality,
    /// Without the sound of what was recorded in full length.
    pub silent: bool,
    /// Without the time nobody worked in the program.
    pub skip_idle: bool,
    /// Three seconds of black with a text where the recording stopped and went on later.
    pub cards: Option<Cards>,
    /// The file to write; None = one named after the timelapse in the `Timelapse` folder. The name
    /// gets a number when it is taken, and always ends in `.mp4`.
    pub file: Option<PathBuf>,
    /// The Engine to start when none runs; None = the shipped or the installed one ([`engine::find`]).
    pub engine: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportState {
    /// It waits for the Engine (one export at a time) or is being made.
    #[default]
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ExportStatus {
    pub state: ExportState,
    /// 0 to 1.
    pub progress: f32,
    /// The video, when it is done.
    pub file: String,
    /// Why it failed.
    pub error: String,
}

/// An export asked for. Dropping it lets the export go on.
pub struct Export {
    id: u64,
    engine: Option<PathBuf>,
    last: Mutex<Last>,
}

struct Last {
    status: ExportStatus,
    launched: Instant,
    /// Since when the request is gone without a result.
    gone: Option<Instant>,
}

/// Makes one video of a timelapse, in the background. What is being recorded until now is in it:
/// its segment is closed, and the recording goes on in a new one.
pub fn export(options: &ExportOptions) -> Result<Export> {
    if options.speed == 1 || options.speed > 1_000 {
        return Err(invalid("the speed is 0 (as recorded) or 2 to 1000"));
    }
    let out = match &options.file {
        None => String::new(),
        Some(file) if file.file_name().is_none() => return Err(invalid("the video has no name")),
        Some(file) => std::path::absolute(file)?.display().to_string(),
    };
    let mut info = Info::default();
    for folder in folders(options.dir.as_deref())? {
        if let Some((_, record)) = record::find(&folder, &options.id) {
            info.add(&folder, &record);
        }
    }
    // What is being recorded now, maybe the first of it.
    if let Some(state) =
        link::read_state().filter(|s| s.id == options.id && !s.id.is_empty() && s.seconds > 0.0)
        && let Some(folder) = Path::new(&state.file).parent()
    {
        if !info.folders.iter().any(|f| f == folder) {
            info.folders.push(folder.to_path_buf());
        }
        if info.name.is_empty()
            && let Some(project) = link::read_job(state.key).and_then(|j| j.request.project)
        {
            info.name = project.name;
        }
    }
    let mut folders = info.folders.iter().map(|f| f.display().to_string());
    let folder = folders.next().ok_or_else(|| no_timelapse(&options.id))?;
    let job = ExportJob {
        id: wipper_protocol::new_id(),
        folder,
        more: folders.collect(),
        timelapse: options.id.clone(),
        name: info.name,
        speed: options.speed,
        quality: options.quality,
        silent: options.silent,
        skip_idle: options.skip_idle,
        cards: options.cards.clone(),
        out,
        dir: String::new(),
    };
    link::write_export(&job)?;
    if let Err(error) = engine::start_timelapse(options.engine.as_deref()) {
        withdraw(job.id);
        return Err(error);
    }
    Ok(Export {
        id: job.id,
        engine: options.engine.clone(),
        last: Mutex::new(Last {
            status: ExportStatus::default(),
            launched: Instant::now(),
            gone: None,
        }),
    })
}

/// Takes back the request of an export that failed already, for a reason of its own.
fn withdraw(id: u64) {
    if let Err(error) = link::remove_export(id) {
        eprintln!("Wipper SDK: {error}");
    }
}

impl Export {
    /// How far it is, or what it came to. The Engine tells the result for about two minutes: ask
    /// at least every few seconds while it runs; the handle keeps the answer.
    pub fn status(&self) -> ExportStatus {
        let mut last = lock(&self.last);
        self.update(&mut last);
        last.status.clone()
    }

    fn update(&self, last: &mut Last) {
        if last.status.state != ExportState::Running {
            return;
        }
        // The request first: the Engine takes it away before it tells the result.
        let waiting = link::exports().iter().any(|j| j.id == self.id);
        let told = link::last_state().and_then(|s| s.exports.into_iter().find(|e| e.id == self.id));
        match told {
            Some(e) if e.done => {
                last.status = ExportStatus {
                    state: if e.error.is_empty() {
                        ExportState::Done
                    } else {
                        ExportState::Failed
                    },
                    progress: 1.0,
                    file: e.file,
                    error: e.error,
                };
            }
            told => {
                if let Some(e) = told {
                    last.status.progress = e.progress;
                }
                if waiting {
                    last.gone = None;
                    self.keep_engine(last);
                } else if last.gone.get_or_insert_with(Instant::now).elapsed() > RESULT_WITHIN {
                    last.fail("the export ended; what it came to is not known".into());
                }
            }
        }
    }

    /// An Engine that quit just when it was asked, or died, is started again.
    fn keep_engine(&self, last: &mut Last) {
        if link::running() || last.launched.elapsed() < RELAUNCH_AFTER {
            return;
        }
        last.launched = Instant::now();
        if let Err(error) = engine::start_timelapse(self.engine.as_deref()) {
            withdraw(self.id);
            last.fail(error.message);
        }
    }

    /// Stops it, unless it is done already. The segments stay as they are. After an error it still
    /// runs.
    pub fn cancel(&self) -> Result<()> {
        let mut last = lock(&self.last);
        self.update(&mut last);
        if last.status.state == ExportState::Running {
            link::remove_export(self.id)?;
            last.status.state = ExportState::Cancelled;
        }
        Ok(())
    }
}

impl Last {
    fn fail(&mut self, error: String) {
        self.status.state = ExportState::Failed;
        self.status.error = error;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioSource, Quality};

    #[test]
    fn a_timelapse_is_asked_for_as_the_engine_can_join_it() {
        let recorder = Recorder::new("SDK test").unwrap();
        let t = Timelapse {
            id: "doc-1".into(),
            ..Timelapse::default()
        };
        recorder.set_target(crate::Target::Region([0, 0, 200, 100]));
        recorder.set_quality(Quality {
            container: Some("gif".into()),
            video_codec: Some("av1".into()),
            audio_codec: Some("wav".into()),
            ..Quality::default()
        });
        // A fast one needs no sound.
        let r = recorder.request_of(&t).unwrap();
        assert_eq!(
            (
                r.video.container.as_str(),
                r.video.codec.as_str(),
                r.audio.codec.as_str(),
                r.encoder.as_str(),
                r.audio.mic
            ),
            ("mp4", "h264", "aac", "mf", false)
        );
        let project = r.project.unwrap();
        assert!(project.named() && !project.is_dated() && project.name == "SDK test");
        assert_eq!(r.timelapse.unwrap().interval_ms, 1_000);

        let kind = |t: &Timelapse| recorder.request_of(t).unwrap_err().kind;
        let full = Timelapse {
            mode: Mode::Full,
            microphone: true,
            ..t.clone()
        };
        assert_eq!(kind(&full), ErrorKind::InvalidArgument, "no sound");
        recorder.set_audio_source(AudioSource::System);
        let r = recorder.request_of(&full).unwrap();
        assert!(r.audio.mic && !r.timelapse.unwrap().fast());
        recorder.set_audio_source(AudioSource::None);
        assert_eq!(kind(&full), ErrorKind::InvalidArgument, "it has sound");
        assert_eq!(recorder.request_of(&t).unwrap().audio.source, "plugin");
        for bad in [
            Timelapse {
                id: String::new(),
                ..t.clone()
            },
            Timelapse {
                id: "../x".into(),
                ..t.clone()
            },
            Timelapse {
                mode: Mode::Fast(50),
                ..t.clone()
            },
            Timelapse {
                canvas: Some([101, 100]),
                ..t.clone()
            },
        ] {
            assert_eq!(kind(&bad), ErrorKind::InvalidArgument, "{bad:?}");
        }
        recorder.set_target(crate::Target::None);
        assert_eq!(kind(&t), ErrorKind::InvalidArgument, "no picture");
        assert_eq!(
            recorder.stop_timelapse().unwrap_err().kind,
            ErrorKind::NotFound
        );
        assert_eq!(recorder.timelapse_status(), TimelapseStatus::default());
    }

    #[test]
    fn a_format_that_cannot_be_read_is_not_replaced() {
        let id = format!("format-{:016x}", wipper_protocol::new_id());
        assert_eq!(read_format(&id).unwrap(), None);
        let format = Format {
            canvas: [640, 360],
            codec: "h264".into(),
            ..Format::default()
        };
        save_format(&id, &format).unwrap();
        assert_eq!(read_format(&id).unwrap(), Some(format));

        let path = format_path(&id);
        std::fs::write(&path, "{").unwrap();
        let recorder = Recorder::new("SDK test").unwrap();
        recorder.set_target(crate::Target::Region([0, 0, 200, 100]));
        let started = recorder.start_timelapse(&Timelapse {
            id,
            canvas: Some([200, 100]),
            ..Timelapse::default()
        });
        let kept = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(started.unwrap_err().kind, ErrorKind::Io);
        assert_eq!(kept, b"{");
    }

    #[test]
    fn a_folders_timelapses_are_listed_and_checked() {
        let dir = std::env::temp_dir().join(format!(
            "wipper-sdk-list-{:016x}",
            wipper_protocol::new_id()
        ));
        let data = record::data_dir(&dir);
        std::fs::create_dir_all(&data).unwrap();
        let id = format!("list-{:016x}", wipper_protocol::new_id());
        let project = Project {
            id: id.clone(),
            name: "Song".into(),
            since: String::new(),
        };
        for (file, interval_ms) in [("1.mp4", 500), ("2.mp4", 0)] {
            std::fs::write(data.join(file), file).unwrap();
            let entry = Entry {
                kind: "segment".into(),
                file: file.into(),
                interval_ms,
                length_ms: 2_000,
                idle: vec![[0, 500]],
                ended_ms: link::now_ms(),
                ..Entry::default()
            };
            record::append(&data, &project, &id, entry).unwrap();
        }
        let find = || {
            list(Some(&dir))
                .unwrap()
                .into_iter()
                .find(|i| i.id == id)
                .unwrap()
        };
        let info = find();
        assert_eq!(
            (info.name.as_str(), info.segments, info.missing),
            ("Song", 2, 0)
        );
        assert!(info.has_fast && info.has_full);
        assert_eq!(
            (info.length_ms, info.recorded_ms, info.idle_ms, info.bytes),
            (4_000, 30_000 + 2_000, 1_000, 10)
        );
        assert_eq!(check(&id, Some(&dir)).unwrap(), []);
        std::fs::remove_file(data.join("2.mp4")).unwrap();
        assert_eq!(find().missing, 1);
        assert_eq!(
            check(&id, Some(&dir)).unwrap(),
            [Trouble::Missing("2.mp4".into())]
        );
        assert_eq!(
            check("nothing", Some(&dir)).unwrap_err().kind,
            ErrorKind::NotFound
        );
        let nothing = ExportOptions {
            id: "nothing".into(),
            ..ExportOptions::default()
        };
        assert_eq!(
            export(&nothing).err().map(|e| e.kind),
            Some(ErrorKind::NotFound)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
