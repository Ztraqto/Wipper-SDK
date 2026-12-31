//! A program as a Wipper source: what it records, its sound, and the recordings' control.
//!
//! The recorder speaks to the Engine as a Wipper plugin instance does (`wipper_protocol`): a
//! private snapshot of the request per Start, the operation on the control channel, resent
//! until the Engine's status carries its reply, and the presence that keeps the Engine running.

use crate::{Error, ErrorKind, Result, engine, timelapse};
use ferritron_core::directlink::{DirectLink, Port};
use ferritron_core::megalink::{MegaLink, Reader, Writer, as_bytes};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use wipper_protocol::engine::{EngineInfo, OutcomeKind, TAG_INFO};
use wipper_protocol::operation::{Operation, Verdict};
use wipper_protocol::request::{self, Layer, Request};
use wipper_protocol::{AudioHeader, EngineState, Op, TAG_AUDIO};

/// The worker's turn: presence, resends and the Engine's status.
const TICK: Duration = Duration::from_millis(100);
const RESEND_EVERY: Duration = Duration::from_millis(250);
/// The Engine answers within a few hundred ms; this long without an answer is a failure (as for
/// the plugin).
const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
/// The Engine counts as running while its status is this fresh.
const ENGINE_ALIVE: Duration = Duration::from_millis(1_000);
/// A start of the Engine that did not come up is tried again after this long.
const ENGINE_RETRY: Duration = Duration::from_secs(5);
/// The Engine's fuller status counts while it is this fresh.
const INFO_FRESH: Duration = Duration::from_secs(2);
/// The channels an [`AudioSender`] accepts.
pub const MAX_CHANNELS: usize = 8;

/// What the picture shows.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Target {
    /// The program's own main window, found by the Engine from the process.
    #[default]
    OwnWindow,
    /// A window (Windows: HWND; macOS: CGWindowID).
    Window(i64),
    /// A monitor, by the system's order (0 = the main one).
    Monitor(u32),
    /// Physical pixels on the screen: left, top, right, bottom (within one monitor).
    Region([i32; 4]),
    /// Sound only.
    None,
}

/// Where the sound comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AudioSource {
    /// The program sends it ([`Recorder::audio_sender`]).
    #[default]
    Program,
    /// What the PC plays (the default playback device).
    System,
    /// No sound: the file has the picture alone, without a sound track and without the user's
    /// microphone. It needs a [`Target`] and an Engine of 1.1.3 or newer: when an older one runs,
    /// the recording does not start and [`Recorder::status`] says why.
    None,
}

/// The first Engine that records without sound; one before it would wait for the program's.
const NO_SOUND_SINCE: engine::Version = [1, 1, 3];

/// The quality of the recordings. `None` keeps the user's Wipper setting.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Quality {
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub fps: Option<u32>,
    /// 1 ..= 100.
    pub quality: Option<u32>,
    pub max_kbps: Option<u32>,
    /// "h264", "hevc" or "av1".
    pub video_codec: Option<String>,
    /// "mp4", "mov", "mkv", "webm" or "gif".
    pub container: Option<String>,
    /// "aac", "opus", "flac", "pcm", "pcm_f32" or "wav".
    pub audio_codec: Option<String>,
    pub audio_kbps: Option<u32>,
    /// 44100 or 48000 (0 = the codec's choice).
    pub audio_sample_rate: Option<u32>,
    /// The mouse pointer over the picture.
    pub cursor: Option<bool>,
    /// The seconds from one key frame to the next, at most (1 or more): a player goes to a place
    /// in the video from the key frame before it.
    pub keyframe_seconds: Option<u32>,
    /// The same number of frames every second, also while nothing changes (`true`), or frames only
    /// when the picture changes (`false`).
    pub constant_rate: Option<bool>,
}

impl Quality {
    pub(crate) fn apply(&self, video: &mut request::Video, audio: &mut request::Audio) {
        let set = |to: &mut u32, from: Option<u32>| *to = from.unwrap_or(*to);
        set(&mut video.max_width, self.max_width);
        set(&mut video.max_height, self.max_height);
        set(&mut video.fps, self.fps);
        set(&mut video.quality, self.quality);
        set(&mut video.max_kbps, self.max_kbps);
        set(&mut video.keyframe_seconds, self.keyframe_seconds);
        set(&mut audio.kbps, self.audio_kbps);
        set(&mut audio.sample_rate, self.audio_sample_rate);
        let text = |to: &mut String, from: &Option<String>| {
            if let Some(from) = from {
                to.clone_from(from);
            }
        };
        text(&mut video.codec, &self.video_codec);
        text(&mut video.container, &self.container);
        text(&mut audio.codec, &self.audio_codec);
        video.cursor = self.cursor.unwrap_or(video.cursor);
        video.constant_rate = self.constant_rate.unwrap_or(video.constant_rate);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RecorderState {
    #[default]
    Idle,
    /// A Start waits for the Engine (which may itself be starting).
    Starting,
    Recording,
    Paused,
    /// Stopped; the Engine still writes the end of the file.
    Saving,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Status {
    pub state: RecorderState,
    pub engine_running: bool,
    /// Of the current recording, or the last one.
    pub seconds: f64,
    pub bytes: u64,
    /// The recording's id (0 before the first).
    pub take: u64,
    /// The file being written, or the last one saved ("" when there is none). It is known up to
    /// about a second after the recording begins.
    pub file: String,
    /// Why the last operation or recording failed ("" when it did not).
    pub error: String,
}

#[derive(Default)]
struct Config {
    target: Target,
    audio: AudioSource,
    quality: Quality,
    out_dir: Option<PathBuf>,
    file_name: String,
    engine: Option<PathBuf>,
}

struct Ports {
    command: Port,
    status: Port,
    presence: Port,
}

struct Pending {
    command: Operation,
    since: Instant,
    sent: Option<Instant>,
    /// The oldest Engine it may be sent to, when an earlier one would take it for something else.
    engine_since: Option<engine::Version>,
}

#[derive(Default)]
struct Control {
    ports: Option<Ports>,
    pending: Option<Pending>,
    /// The take of the last Start the Engine applied.
    take: u64,
    /// Why the last operation failed, or what keeps the pending one waiting.
    failure: String,
    status: Option<(wipper_protocol::Status, Instant)>,
    /// The Engine's fuller status, and when it wrote it.
    info: Option<(EngineInfo, Instant)>,
    /// The Engine records `take`, as far as is known.
    recording: bool,
    /// When the Engine first said that it no longer does.
    ended: Option<Instant>,
    engine_started: Option<Instant>,
    presence_sent: Option<Instant>,
}

impl Control {
    /// The pending operation cannot reach the Engine now: it is tried until [`COMMAND_TIMEOUT`].
    fn hold_up(&mut self, error: Error) {
        if self.pending.is_some() {
            self.failure = error.message;
        }
    }

    /// Ends the pending operation, which the Engine did not confirm in time. What held it up is
    /// the reason, when that is known.
    fn give_up(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if self.failure.is_empty() {
            self.failure = format!(
                "{:?}: the Engine did not confirm the request",
                pending.command.op
            );
        }
        cancel(pending.command);
    }

    /// Takes the Engine's status, which it published `at`.
    fn note(&mut self, status: wipper_protocol::Status, at: Instant) {
        if status.state != EngineState::Idle && status.take == self.take {
            (self.recording, self.ended) = (true, None);
        } else if self.recording {
            (self.recording, self.ended) = (false, Some(at));
        }
        self.status = Some((status, at));
    }

    /// The take has ended, and the fuller status, which comes less often, does not tell yet what
    /// became of its file.
    fn settling(&self) -> bool {
        let told = |ended: Instant| self.info.as_ref().is_some_and(|(_, at)| *at > ended);
        self.ended
            .is_some_and(|ended| ended.elapsed() < INFO_FRESH && !told(ended))
    }
}

pub(crate) struct Shared {
    pub(crate) key: u64,
    name: String,
    config: Mutex<Config>,
    control: Mutex<Control>,
    pub(crate) timelapse: Mutex<timelapse::Control>,
    /// The writer of the sound's channel while a timelapse runs without a sender: the timelapse's
    /// Engine takes the recorder for gone when nobody has it.
    silent: Mutex<Option<Writer>>,
    senders: AtomicUsize,
    quit: AtomicBool,
}

impl Shared {
    pub(crate) fn engine_path(&self) -> Option<PathBuf> {
        lock(&self.config).engine.clone()
    }

    /// Holds the sound's channel while `on` and no sender does.
    pub(crate) fn hold_channel(&self, on: bool) -> Result<()> {
        let mut silent = lock(&self.silent);
        if !on {
            *silent = None;
        } else if silent.is_none() && self.senders.load(Ordering::Acquire) == 0 {
            // A sender that is just going still has it: the next turn gets it.
            *silent = open_channel(self.key)?.writer();
        }
        Ok(())
    }
}

fn open_channel(key: u64) -> std::io::Result<MegaLink> {
    MegaLink::open(
        wipper_protocol::NAMESPACE,
        &wipper_protocol::audio_channel(key),
        wipper_protocol::AUDIO_RING_BYTES,
    )
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One Wipper source. Dropping it stops its running recording and its timelapse, and lets the
/// Engine quit.
pub struct Recorder {
    pub(crate) shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Recorder {
    /// `name` is the program's name: the start of the files' names and what the Engine logs.
    pub fn new(name: &str) -> Result<Self> {
        if name.trim().is_empty() {
            return Err(Error::new(
                ErrorKind::InvalidArgument,
                "the program's name is empty",
            ));
        }
        let shared = Arc::new(Shared {
            key: wipper_protocol::new_id(),
            name: name.trim().to_string(),
            config: Mutex::default(),
            control: Mutex::default(),
            timelapse: Mutex::default(),
            silent: Mutex::default(),
            senders: AtomicUsize::new(0),
            quit: AtomicBool::new(false),
        });
        let worker = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("wipper-sdk".into())
                .spawn(move || run(&shared))?
        };
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    /// The recorder's key: its sound's channel and its entry in the catalog of Wipper instances.
    pub fn key(&self) -> u64 {
        self.shared.key
    }

    pub fn set_target(&self, target: Target) {
        lock(&self.shared.config).target = target;
    }

    pub fn set_audio_source(&self, source: AudioSource) {
        lock(&self.shared.config).audio = source;
    }

    pub fn set_quality(&self, quality: Quality) {
        lock(&self.shared.config).quality = quality;
    }

    /// None: the user's Wipper folder.
    pub fn set_output_dir(&self, dir: Option<PathBuf>) {
        lock(&self.shared.config).out_dir = dir;
    }

    /// The start of the files' names; "" = the program's name.
    pub fn set_file_name(&self, name: &str) {
        lock(&self.shared.config).file_name = name.trim().to_string();
    }

    /// The Engine to start when none runs; None = the shipped or the installed one ([`engine::find`]).
    pub fn set_engine_path(&self, path: Option<PathBuf>) {
        lock(&self.shared.config).engine = path;
    }

    /// The sender of the program's sound ([`AudioSource::Program`]), for the audio thread. One
    /// at a time per recorder.
    pub fn audio_sender(&self, sample_rate: f64, channels: usize) -> Result<AudioSender> {
        AudioSender::new(self.shared.clone(), sample_rate, channels)
    }

    /// Starts a recording with the current settings. The Engine is started when none runs.
    /// Returns the take's id; [`Recorder::status`] tells when it records or why it failed.
    pub fn start(&self) -> Result<u64> {
        let request = self.request(true)?;
        wipper_protocol::format::check_picture(&request)
            .map_err(|e| Error::new(ErrorKind::Settings, e))?;
        let mut control = lock(&self.shared.control);
        if control.pending.is_some() {
            return Err(Error::new(
                ErrorKind::Busy,
                "another operation waits for the Engine",
            ));
        }
        if fresh(&control).is_some_and(|s| s.state != EngineState::Idle) {
            return Err(Error::new(
                ErrorKind::Busy,
                "a recording is already running",
            ));
        }
        let no_sound = wipper_protocol::format::no_sound(&request.audio);
        let command = Operation::new(self.shared.key, Op::Start, 0);
        // The Engine starts from the immutable snapshot; the shared file serves its preview.
        request::write(&request)
            .and_then(|()| command.write(&request))
            .map_err(|e| {
                Error::new(
                    ErrorKind::Io,
                    format!("cannot save the recording request: {e}"),
                )
            })?;
        control.failure.clear();
        control.pending = Some(Pending {
            command,
            since: Instant::now(),
            sent: None,
            engine_since: no_sound.then_some(NO_SOUND_SINCE),
        });
        Ok(command.take)
    }

    pub fn stop(&self) -> Result<()> {
        self.operate(Op::Stop)
    }

    pub fn pause(&self) -> Result<()> {
        self.operate(Op::Pause)
    }

    pub fn resume(&self) -> Result<()> {
        self.operate(Op::Resume)
    }

    fn operate(&self, op: Op) -> Result<()> {
        let mut control = lock(&self.shared.control);
        if control.pending.is_some() {
            return Err(Error::new(
                ErrorKind::Busy,
                "another operation waits for the Engine",
            ));
        }
        let take = current(&control, self.shared.key)
            .map(|s| s.take)
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::NotFound,
                    "no recording of this program is running",
                )
            })?;
        control.failure.clear();
        let command = Operation::new(self.shared.key, op, take);
        control.pending = Some(Pending {
            command,
            since: Instant::now(),
            sent: None,
            engine_since: None,
        });
        Ok(())
    }

    pub fn status(&self) -> Status {
        let key = self.shared.key;
        let control = lock(&self.shared.control);
        let info = control
            .info
            .as_ref()
            .filter(|(_, at)| at.elapsed() < INFO_FRESH)
            .map(|(i, _)| i);
        let running = current(&control, key);
        let starting = control
            .pending
            .as_ref()
            .is_some_and(|p| p.command.op == Op::Start);
        let state = match running.map(|s| s.state) {
            _ if starting => RecorderState::Starting,
            Some(EngineState::Recording) => RecorderState::Recording,
            Some(EngineState::Paused) => RecorderState::Paused,
            _ if control.settling() || info.is_some_and(|i| i.saving(key)) => RecorderState::Saving,
            _ => RecorderState::Idle,
        };
        let saved = info.and_then(|i| i.recording(key));
        let mut status = Status {
            state,
            engine_running: fresh(&control).is_some(),
            seconds: running.map_or(0.0, |s| f64::from(s.seconds)),
            take: control.take,
            error: control.failure.clone(),
            ..Status::default()
        };
        if let Some(info) = info.filter(|i| running.is_some() && i.key == key) {
            status.seconds = info.seconds;
            status.bytes = info.bytes;
            status.file.clone_from(&info.file);
        } else if let Some(outcome) = saved {
            status.file.clone_from(&outcome.file);
            if outcome.kind == OutcomeKind::SaveFailed && status.error.is_empty() {
                status.error.clone_from(&outcome.message);
            }
        }
        status
    }

    /// The request of a Start: the user's Wipper settings with this recorder's choices. `sound`:
    /// it records sound, so there has to be some.
    pub(crate) fn request(&self, sound: bool) -> Result<Request> {
        let config = lock(&self.shared.config);
        if sound
            && config.audio == AudioSource::Program
            && self.shared.senders.load(Ordering::Acquire) == 0
        {
            return Err(Error::new(
                ErrorKind::InvalidArgument,
                "the program sends no sound: create an audio sender, or record the system's sound \
                 or none",
            ));
        }
        let settings = wipper_protocol::defaults::load().map_err(|e| {
            Error::new(
                ErrorKind::Settings,
                format!("cannot read the Wipper settings: {e}"),
            )
        })?;
        let mut video = settings.video.clone();
        let mut audio = settings.audio.clone();
        config.quality.apply(&mut video, &mut audio);
        audio.source = match config.audio {
            AudioSource::Program => "plugin",
            AudioSource::System => "loopback",
            AudioSource::None => wipper_protocol::format::NO_SOUND,
        }
        .into();
        audio.mic &= config.audio != AudioSource::None;
        let target = match config.target {
            Target::OwnWindow => request::Target::Daw,
            Target::Window(hwnd) => request::Target::Window { hwnd },
            Target::Monitor(index) => request::Target::Monitor { index },
            Target::Region(rect) => request::Target::Region { rect },
            Target::None => request::Target::None,
        };
        let mut layers = Vec::new();
        if target != request::Target::None {
            // A window's own sound would repeat the program's or the system's.
            layers.push(Layer {
                target,
                audio_tracks: 0,
                ..Layer::default()
            });
            if video.cursor {
                layers.push(wipper_protocol::defaults::cursor_layer());
            }
        }
        let out_dir = config
            .out_dir
            .clone()
            .unwrap_or_else(|| wipper_protocol::defaults::main_dir(&settings.out_dir));
        let file_name = if config.file_name.is_empty() {
            &self.shared.name
        } else {
            &config.file_name
        };
        Ok(Request {
            key: self.shared.key,
            pid: std::process::id(),
            daw_pid: None,
            recording_revision: None,
            target: request::Target::None,
            masks: Vec::new(),
            video,
            audio,
            out_dir: out_dir.display().to_string(),
            out_dir2: wipper_protocol::defaults::second_dir(&settings.out_dir2)
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
            name: file_name.clone(),
            preset: settings.preset.clone(),
            encoder: settings.encoder.clone(),
            ffmpeg_path: settings.ffmpeg_path.clone(),
            ffmpeg_args: settings.ffmpeg_args.clone(),
            layers,
            canvas: None,
            project: None,
            timelapse: None,
        })
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // A recording of this program would otherwise run on until the Engine notices that the
        // presence stopped.
        if self.stop().is_ok() {
            let until = Instant::now() + Duration::from_secs(2);
            while lock(&self.shared.control).pending.is_some() && Instant::now() < until {
                std::thread::sleep(TICK);
            }
        }
        self.shared.quit.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _finished = worker.join();
        }
        timelapse::close(&self.shared);
        if let Some(pending) = lock(&self.shared.control).pending.take() {
            cancel(pending.command);
        }
    }
}

/// The program's sound, for its audio thread: planar `f32` blocks, written to the recorder's
/// channel (as a Wipper plugin instance writes the DAW's). It also lists the recorder in the
/// catalog of Wipper instances, so that other readers (the OBS source "Wipper Audio") see it.
pub struct AudioSender {
    shared: Arc<Shared>,
    writer: Writer,
    sample_rate: f64,
    channels: usize,
    /// The next block's first sample, counted from the first block.
    position: u64,
}

impl AudioSender {
    fn new(shared: Arc<Shared>, sample_rate: f64, channels: usize) -> Result<Self> {
        if !(1..=MAX_CHANNELS).contains(&channels) || !(8_000.0..=384_000.0).contains(&sample_rate)
        {
            return Err(Error::new(
                ErrorKind::InvalidArgument,
                "1 to 8 channels at 8 to 384 kHz",
            ));
        }
        // Until this sender counts, the worker does not take the channel for a timelapse.
        let mut silent = lock(&shared.silent);
        let writer = match silent.take() {
            Some(writer) => writer,
            None => open_channel(shared.key)?.writer().ok_or_else(|| {
                Error::new(ErrorKind::Busy, "the recorder already has an audio sender")
            })?,
        };
        let entry = wipper_protocol::catalog::Entry::new(shared.key, sample_rate, &shared.name);
        // Entries of other processes are not this program's to remove.
        wipper_protocol::catalog::write(&entry, |_| true)?;
        shared.senders.fetch_add(1, Ordering::AcqRel);
        drop(silent);
        Ok(Self {
            shared,
            writer,
            sample_rate,
            channels,
            position: 0,
        })
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Sends one block: `channels[c]` holds channel c's samples, all of the same length. Returns
    /// false when the block was not sent (a malformed or too large block, or a full ring); the
    /// sample position still advances, so the Engine fills the gap with silence.
    /// Neither blocks nor allocates.
    pub fn write(&mut self, channels: &[&[f32]]) -> bool {
        let frames = channels.first().map_or(0, |c| c.len());
        let position = self.position;
        self.position += frames as u64;
        if channels.len() != self.channels
            || frames == 0
            || channels.iter().any(|c| c.len() != frames)
        {
            return false;
        }
        let header = AudioHeader {
            channels: self.channels as u32,
            frames: frames as u32,
            sample_rate: self.sample_rate,
            position,
            flags: 0,
        }
        .encode();
        let mut parts: [&[u8]; MAX_CHANNELS + 1] = [&[]; MAX_CHANNELS + 1];
        parts[0] = &header;
        for (part, samples) in parts[1..].iter_mut().zip(channels) {
            *part = as_bytes(samples);
        }
        self.writer.write(TAG_AUDIO, &parts[..=self.channels])
    }
}

impl Drop for AudioSender {
    fn drop(&mut self) {
        self.shared.senders.fetch_sub(1, Ordering::AcqRel);
        if let Err(error) = wipper_protocol::catalog::remove(self.shared.key) {
            eprintln!("Wipper SDK: cannot leave the catalog: {error}");
        }
    }
}

/// The Engine's status while it is fresh.
fn fresh(control: &Control) -> Option<&wipper_protocol::Status> {
    control
        .status
        .as_ref()
        .filter(|(_, at)| at.elapsed() < ENGINE_ALIVE)
        .map(|(s, _)| s)
}

/// The Engine's status while it records this recorder's take.
fn current(control: &Control, key: u64) -> Option<&wipper_protocol::Status> {
    fresh(control).filter(|s| s.key == key && s.state != EngineState::Idle && s.take != 0)
}

/// A snapshot the Engine did not claim is removed; one it claimed is already gone.
fn cancel(command: Operation) {
    if let Err(error) = command.cancel() {
        eprintln!(
            "Wipper SDK: cannot remove request {:016x}: {error}",
            command.id
        );
    }
}

/// The worker: until the recorder is dropped, every [`TICK`].
fn run(shared: &Shared) {
    let mut engine_view = EngineView::default();
    while !shared.quit.load(Ordering::Acquire) {
        let info = engine_view.poll();
        let start_engine = {
            let mut control = lock(&shared.control);
            if info.is_some() {
                control.info = info;
            }
            tick(&mut control)
        };
        // Outside the lock: starting a process can take a while.
        if start_engine {
            let path = lock(&shared.config).engine.clone();
            if let Err(error) = engine::start(path.as_deref()) {
                lock(&shared.control).hold_up(error);
            }
        }
        timelapse::tick(shared);
        std::thread::sleep(TICK);
    }
}

/// Presence, the Engine's status and the pending operation. Returns whether the Engine should be
/// started (a Start waits and none runs).
fn tick(control: &mut Control) -> bool {
    if control
        .pending
        .as_ref()
        .is_some_and(|p| p.since.elapsed() > COMMAND_TIMEOUT)
    {
        control.give_up();
    }
    if control.ports.is_none() {
        match open_ports() {
            Ok(ports) => control.ports = Some(ports),
            Err(error) => control.hold_up(error),
        }
    }
    let Some(ports) = &control.ports else {
        return false;
    };
    if control
        .presence_sent
        .is_none_or(|t| t.elapsed() >= Duration::from_millis(wipper_protocol::PRESENCE_INTERVAL_MS))
    {
        ports.presence.publish(&[1.0]);
        control.presence_sent = Some(Instant::now());
    }
    let mut values = [0.0f32; wipper_protocol::STATUS_VALUES];
    let reading = ports.status.read(&mut values);
    if let Some(reading) = reading
        && let Some(status) = wipper_protocol::Status::from_values(&values[..reading.len])
    {
        control.note(status, before_now(reading.age));
    }
    let Some(pending) = &control.pending else {
        return false;
    };
    let command = pending.command;
    match engine_fits(control, pending) {
        Ok(true) => {}
        // It tells its version within a moment of its start.
        Ok(false) => return wants_engine(control),
        Err(why) => {
            control.failure = why;
            control.pending = None;
            cancel(command);
            return false;
        }
    }
    let verdict = pending.sent.and_then(|_| fresh(control)?.verdict(command));
    match verdict {
        Some(Verdict::Applied) => {
            if command.op == Op::Start {
                control.take = command.take;
                (control.recording, control.ended) = (true, None);
            }
            control.failure.clear();
            control.pending = None;
        }
        Some(verdict) => {
            control.failure = refusal(control, command, verdict);
            control.pending = None;
            cancel(command);
        }
        None => {
            if pending.sent.is_none_or(|t| t.elapsed() >= RESEND_EVERY) {
                if let Some(ports) = &control.ports {
                    ports.command.publish(&command.to_values());
                }
                if let Some(pending) = &mut control.pending {
                    pending.sent = Some(Instant::now());
                }
            }
            return command.op == Op::Start && wants_engine(control);
        }
    }
    false
}

/// Whether `pending` can be sent to the Engine: not while its version is needed and not known. An
/// Engine that is too old for it is the error.
fn engine_fits(control: &Control, pending: &Pending) -> std::result::Result<bool, String> {
    let Some(oldest) = pending.engine_since.filter(|_| pending.sent.is_none()) else {
        return Ok(true);
    };
    let running = control
        .info
        .as_ref()
        .filter(|(_, at)| fresh(control).is_some() && at.elapsed() < INFO_FRESH)
        .and_then(|(info, _)| engine::leading_version(info.version.as_bytes()));
    match running {
        Some(running) if running < oldest => {
            let text = |[a, b, c]: engine::Version| format!("{a}.{b}.{c}");
            Err(format!(
                "a Wipper Engine of version {} runs, and recording without sound needs {} or \
                 newer: update Wipper, or close the program that started it",
                text(running),
                text(oldest)
            ))
        }
        running => Ok(running.is_some()),
    }
}

fn before_now(age: Duration) -> Instant {
    let now = Instant::now();
    now.checked_sub(age).unwrap_or(now)
}

fn open_ports() -> Result<Ports> {
    let failed = |why: String| {
        Error::new(
            ErrorKind::Io,
            format!("cannot open the Engine's control channel: {why}"),
        )
    };
    let link = DirectLink::open(
        wipper_protocol::NAMESPACE,
        &wipper_protocol::control_channel(),
    )
    .map_err(|e| failed(e.to_string()))?;
    let port = |name| {
        link.port(name)
            .ok_or_else(|| failed(format!("no free port for {name}")))
    };
    Ok(Ports {
        command: port(wipper_protocol::PORT_COMMAND)?,
        status: port(wipper_protocol::PORT_STATUS)?,
        presence: port(wipper_protocol::PORT_PRESENCE)?,
    })
}

/// No Engine answers and none was started in the last [`ENGINE_RETRY`].
fn wants_engine(control: &mut Control) -> bool {
    if fresh(control).is_some()
        || control
            .engine_started
            .is_some_and(|t| t.elapsed() < ENGINE_RETRY)
    {
        return false;
    }
    control.engine_started = Some(Instant::now());
    true
}

/// The Engine's reason when it published one (an operation it rejected), else the verdict's.
fn refusal(control: &Control, command: Operation, verdict: Verdict) -> String {
    let reason = control
        .info
        .as_ref()
        .and_then(|(info, _)| {
            info.outcomes
                .iter()
                .rev()
                .find(|o| o.kind == OutcomeKind::Rejected && o.id == command.id)
        })
        .map(|o| o.message.clone());
    reason.unwrap_or_else(|| {
        let what = match verdict {
            Verdict::Busy => "the Engine is busy",
            Verdict::Stale => "the recording has changed",
            _ => "the Engine could not carry out the request",
        };
        format!("{:?}: {what}", command.op)
    })
}

/// The Engine's fuller status (its MegaLink channel), joined when the Engine runs.
#[derive(Default)]
struct EngineView {
    reader: Option<Reader>,
    tried: Option<Instant>,
    buf: Vec<u8>,
}

impl EngineView {
    /// The newest fresh info record since the last call, and when it was written.
    fn poll(&mut self) -> Option<(EngineInfo, Instant)> {
        if self.reader.is_none() && self.tried.is_none_or(|t| t.elapsed() >= ENGINE_ALIVE) {
            self.tried = Some(Instant::now());
            let link = MegaLink::join(
                wipper_protocol::NAMESPACE,
                &wipper_protocol::engine::channel(),
            )
            .ok()?;
            let reader = link.reader();
            self.buf.resize(reader.max_record(), 0);
            self.reader = Some(reader);
        }
        let reader = self.reader.as_mut()?;
        let mut newest = None;
        // A read error (the reader fell a ring behind) ends this turn; the next one goes on.
        while let Ok(Some(record)) = reader.read(&mut self.buf) {
            let age = Duration::from_nanos(
                ferritron_core::megalink::now_ns().saturating_sub(record.time_ns),
            );
            if record.tag == TAG_INFO
                && age < INFO_FRESH
                && let Ok(info) = serde_json::from_slice::<EngineInfo>(&self.buf[..record.len])
            {
                newest = Some((info, before_now(age)));
            }
        }
        newest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting(since: Instant) -> Control {
        Control {
            pending: Some(Pending {
                command: Operation::new(1, Op::Stop, 1),
                since,
                sent: None,
                engine_since: None,
            }),
            ..Control::default()
        }
    }

    /// An earlier Engine would take a recording without sound for one with the program's sound.
    #[test]
    fn a_start_without_sound_goes_only_to_an_engine_that_knows_it() {
        let now = Instant::now();
        let mut pending = Pending {
            command: Operation::new(1, Op::Start, 0),
            since: now,
            sent: None,
            engine_since: Some(NO_SOUND_SINCE),
        };
        let with = |version: &str| Control {
            status: Some((wipper_protocol::Status::default(), Instant::now())),
            info: Some((
                EngineInfo {
                    version: version.into(),
                    ..EngineInfo::default()
                },
                Instant::now(),
            )),
            ..Control::default()
        };
        for version in ["1.1.3", "1.2.0", "2.0.0"] {
            assert_eq!(engine_fits(&with(version), &pending), Ok(true), "{version}");
        }
        let why = engine_fits(&with("1.1.2"), &pending).unwrap_err();
        assert!(why.contains("1.1.2") && why.contains("1.1.3"), "{why}");
        // Not known yet: no Engine, or one that did not tell.
        assert_eq!(engine_fits(&Control::default(), &pending), Ok(false));
        assert_eq!(engine_fits(&with(""), &pending), Ok(false));
        let mut gone = with("1.1.3");
        gone.status = None;
        assert_eq!(engine_fits(&gone, &pending), Ok(false));
        // It is sent again to the Engine that has it, and what every Engine knows to any.
        pending.sent = Some(now);
        assert_eq!(engine_fits(&gone, &pending), Ok(true));
        (pending.sent, pending.engine_since) = (None, None);
        assert_eq!(engine_fits(&with("1.1.2"), &pending), Ok(true));
    }

    /// The Engine tells that a recording ended before it tells what became of the file.
    #[test]
    fn an_ended_recording_is_being_saved_until_the_engine_tells_the_file() {
        let status = |state, take| wipper_protocol::Status {
            state,
            take,
            ..wipper_protocol::Status::default()
        };
        let mut control = Control {
            take: 7,
            ..Control::default()
        };
        let start = before_now(Duration::from_millis(500));
        let at = |ms| start + Duration::from_millis(ms);
        control.note(status(EngineState::Idle, 0), at(0));
        assert!(!control.settling(), "nothing was recorded");
        control.note(status(EngineState::Recording, 7), at(100));
        control.info = Some((EngineInfo::default(), at(150)));
        assert!(!control.settling(), "it records");
        control.note(status(EngineState::Idle, 7), at(200));
        control.note(status(EngineState::Idle, 7), at(300));
        assert!(control.settling(), "the fuller status is from before");
        control.info = Some((EngineInfo::default(), at(250)));
        assert!(!control.settling());
        // An Engine that never tells does not hold the recorder up.
        control.info = None;
        control.ended = Some(before_now(INFO_FRESH));
        assert!(!control.settling());
    }

    #[test]
    fn an_operation_without_an_answer_ends_with_its_reason() {
        let late = Instant::now()
            .checked_sub(COMMAND_TIMEOUT + TICK)
            .expect("the computer runs longer than the timeout");
        let mut control = waiting(late);
        control.hold_up(Error::new(ErrorKind::Engine, "not installed"));
        assert!(!tick(&mut control));
        assert!(control.pending.is_none());
        assert_eq!(control.failure, "not installed");

        let mut control = waiting(late);
        tick(&mut control);
        assert!(control.pending.is_none());
        assert_eq!(
            control.failure,
            "Stop: the Engine did not confirm the request"
        );

        // Nothing waits: nothing failed.
        control.failure.clear();
        control.hold_up(Error::new(ErrorKind::Engine, "not installed"));
        assert_eq!(control.failure, "");
    }
}
