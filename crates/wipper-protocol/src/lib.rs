//! What the Wipper plugin, the Wipper SDK and the Wipper Engine agree on: the names of the channels they meet
//! on, the tags and the layout of the records they exchange, and the values on the control ports.
//!
//! - **Audio** goes through one Ferritron MegaLink channel per plugin instance
//!   ([`audio_channel`]): one record per processed block, tagged [`TAG_AUDIO`], made of an
//!   [`AudioHeader`] followed by the planar channels (all of the left channel's `f32`s, then the
//!   right's).
//! - **Control** goes through one Ferritron DirectLink channel ([`control_channel`]): the plugins
//!   publish [`Command`]s on [`PORT_COMMAND`] and their [`PORT_PRESENCE`] heartbeat, the Engine
//!   publishes its [`Status`] on [`PORT_STATUS`].
//!
//! - The Engine's fuller status and the preview go the other way on its own MegaLink channel
//!   ([`engine`]); what a recording needs of the user's settings is in [`defaults`].
//!
//! Everything here is plain data and allocation-free where the audio thread uses it
//! ([`AudioHeader::encode`]). This crate does not depend on Ferritron.
//!
//! It holds the agreement as a whole, also what the SDK itself does not use: Wipper's editor and
//! Engine take the same definitions from here.

#![warn(clippy::undocumented_unsafe_blocks)]

/// The DirectLink / MegaLink namespace (the plugin's id).
pub const NAMESPACE: &str = "com.ztraqto.wipper";

/// The version as people see it. "f1": the first fix of a release, which Cargo's version (three
/// numbers) cannot say.
pub const VERSION_SHOWN: &str = "1.1.3";
/// The same as the update page counts it (up to four numbers): a fix like 1.0.0f1 is 1.0.0.1.
pub const VERSION_UPDATE: &str = "1.1.3";

/// The size of each instance's audio ring: 4 MiB is about 10.9 s of stereo `f32` at 48 kHz, so a
/// reader that stalls (or an Engine that restarts) for a few seconds loses nothing.
pub const AUDIO_RING_BYTES: usize = 4 << 20;

/// The tag of an audio record.
pub const TAG_AUDIO: u32 = u32::from_le_bytes(*b"WAU1");

/// The control ports (DirectLink port names, at most 48 bytes).
pub const PORT_COMMAND: &str = "command";
pub const PORT_STATUS: &str = "status";
pub const PORT_PRESENCE: &str = "presence";
/// The DAW's transport, for the Engine's plugins (OBS's recording follows it, for one): see
/// [`TransportValues`]. Published by the plugins' background task every 100 ms.
pub const PORT_TRANSPORT: &str = "transport";
/// The instance whose preview an editor wants while nothing records: the key (see
/// [`preview_wish_values`]), published by an open editor every 250 ms. The Engine captures that
/// instance's target for the preview only (nothing is encoded) while the wish is fresh.
pub const PORT_PREVIEW: &str = "preview";
/// A preview wish counts while it is this fresh.
pub const PREVIEW_WISH_MS: u64 = 1_000;

pub fn preview_wish_values(key: u64) -> [f32; 4] {
    split_key(key)
}

pub fn preview_wish_key(v: &[f32]) -> Option<u64> {
    (v.len() >= 4).then(|| join_key(v)).filter(|k| *k != 0)
}

/// What [`PORT_TRANSPORT`] carries: whether the DAW plays, and the bar it is in (1-based, 0 when
/// the host does not say); from 1.1.0 also whether sound came through Wipper just now, and the
/// process that says all this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TransportValues {
    pub playing: bool,
    pub bar: u32,
    pub sound: bool,
    pub pid: u32,
}

impl TransportValues {
    pub fn to_values(&self) -> [f32; 5] {
        let flag = |b: bool| u8::from(b).into();
        [
            flag(self.playing),
            self.bar.min((1 << 24) - 1) as f32,
            flag(self.sound),
            (self.pid >> 16) as f32,
            (self.pid & 0xffff) as f32,
        ]
    }

    pub fn from_values(v: &[f32]) -> Option<TransportValues> {
        let more = |i: usize| v.get(i).copied().unwrap_or(0.0).max(0.0);
        (v.len() >= 2).then(|| TransportValues {
            playing: v[0] > 0.5,
            bar: v[1].max(0.0) as u32,
            sound: more(2) > 0.5,
            pid: (more(3) as u32) << 16 | (more(4) as u32 & 0xffff),
        })
    }
}

/// The bar (1-based) a block is in, from the host's bar start and time signature.
pub fn bar_number(bar_start_beats: Option<f64>, time_signature: Option<(u16, u16)>) -> u32 {
    let (Some(start), Some((num, den))) = (bar_start_beats, time_signature) else {
        return 0;
    };
    if num == 0 || den == 0 || start < 0.0 {
        return 0;
    }
    let beats_per_bar = num as f64 * 4.0 / den as f64;
    ((start / beats_per_bar + 1e-6).floor() as u64 + 1).min(u32::MAX as u64) as u32
}

/// How often the plugins publish their presence, and how long the Engine waits after the last
/// one before it quits (when it is not recording).
pub const PRESENCE_INTERVAL_MS: u64 = 500;
pub const ENGINE_LINGER_MS: u64 = 5_000;

/// How recently the Engine must have read for the plugin to write audio (the plugin does no work
/// while nobody listens).
pub const READER_WITHIN_MS: u64 = 1_000;

/// An optional suffix for every name below, from `WIPPER_LINK_SUFFIX`, so that tests (and two
/// development builds) can run an Engine of their own next to the user's. Empty normally.
pub fn suffix() -> String {
    std::env::var("WIPPER_LINK_SUFFIX").unwrap_or_default()
}

/// The DirectLink channel of the control ports.
pub fn control_channel() -> String {
    format!("control{}", suffix())
}

/// The MegaLink channel an instance writes its audio to.
pub fn audio_channel(key: u64) -> String {
    format!("audio-{key:016x}{}", suffix())
}

/// The named mutex the running Engine holds (one Engine per logon session).
pub fn engine_mutex_name() -> String {
    format!("Local\\Ztraqto.Wipper.Engine{}", suffix())
}

// ---- Audio records ---------------------------------------------------------------------------

/// Bytes of an encoded [`AudioHeader`].
pub const HEADER_BYTES: usize = 32;
const HEADER_VERSION: u32 = 1;

/// The start of every audio record. The samples follow it: `channels` planar channels of
/// `frames` `f32`s each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioHeader {
    pub channels: u32,
    pub frames: u32,
    pub sample_rate: f64,
    /// The block's first sample, counted from the instance's first processed sample (also for
    /// blocks that were not sent), so the reader can tell a gap from a lost record.
    pub position: u64,
    pub flags: u32,
}

impl AudioHeader {
    /// The header's bytes (little endian). No allocation.
    pub fn encode(&self) -> [u8; HEADER_BYTES] {
        let mut b = [0u8; HEADER_BYTES];
        b[0..4].copy_from_slice(&HEADER_VERSION.to_le_bytes());
        b[4..8].copy_from_slice(&self.channels.to_le_bytes());
        b[8..12].copy_from_slice(&self.frames.to_le_bytes());
        b[12..16].copy_from_slice(&self.flags.to_le_bytes());
        b[16..24].copy_from_slice(&self.sample_rate.to_le_bytes());
        b[24..32].copy_from_slice(&self.position.to_le_bytes());
        b
    }

    /// Reads a header from the start of a record; None when it is too short or of another version.
    pub fn decode(bytes: &[u8]) -> Option<AudioHeader> {
        let b = bytes.get(..HEADER_BYTES)?;
        let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        if u32_at(0) != HEADER_VERSION {
            return None;
        }
        Some(AudioHeader {
            channels: u32_at(4),
            frames: u32_at(8),
            flags: u32_at(12),
            sample_rate: f64::from_le_bytes(b[16..24].try_into().unwrap()),
            position: u64::from_le_bytes(b[24..32].try_into().unwrap()),
        })
    }

    /// The payload bytes a record with this header has after the header.
    pub fn samples_bytes(&self) -> usize {
        self.channels as usize * self.frames as usize * 4
    }
}

// ---- Control (DirectLink values are f32: integers stay exact below 2^24) ---------------------

/// What a plugin asks the Engine to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Op {
    Start = 1,
    Stop = 2,
    Pause = 3,
    Resume = 4,
    /// Fit the instance's last recording into N MB (the job file says which and how much).
    Fit = 5,
}

impl Op {
    fn from_value(value: f32) -> Option<Self> {
        match value as u32 {
            1 => Some(Self::Start),
            2 => Some(Self::Stop),
            3 => Some(Self::Pause),
            4 => Some(Self::Resume),
            5 => Some(Self::Fit),
            _ => None,
        }
    }
}

/// The original control packet, retained for existing tools. Editors use [`operation::Operation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// Below 2^24, never 0.
    pub nonce: u32,
    pub op: Op,
    /// The instance (its [`audio_channel`]).
    pub key: u64,
}

pub const COMMAND_VALUES: usize = 6;

impl Command {
    pub fn to_values(&self) -> [f32; COMMAND_VALUES] {
        let k = split_key(self.key);
        [
            self.nonce as f32,
            self.op as u32 as f32,
            k[0],
            k[1],
            k[2],
            k[3],
        ]
    }

    pub fn from_values(v: &[f32]) -> Option<Command> {
        if v.len() < COMMAND_VALUES || v[0] <= 0.0 {
            return None;
        }
        let op = Op::from_value(v[1])?;
        Some(Command {
            nonce: v[0] as u32,
            op,
            key: join_key(&v[2..6]),
        })
    }
}

/// Nonzero ID for a new request, take or temporary file. Each plugin module has its own
/// sequence, and the random seed and module address distinguish modules in the same process.
pub fn new_id() -> u64 {
    use std::hash::{BuildHasher, RandomState};
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let id = RandomState::new().hash_one((std::process::id(), &NEXT as *const _ as usize, n));
        if id != 0 {
            return id;
        }
    }
}

/// Legacy clients have a 24-bit field. Seed once and count requests, even for equal times.
pub fn nonce_from(time_ns: u64) -> u32 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: std::sync::OnceLock<AtomicU64> = std::sync::OnceLock::new();
    let next = NEXT.get_or_init(|| AtomicU64::new(time_ns));
    (next.fetch_add(1, Ordering::Relaxed) % ((1 << 24) - 1)) as u32 + 1
}

/// What the Engine is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EngineState {
    #[default]
    Idle = 0,
    Recording = 1,
    Paused = 2,
}

/// The Engine's status on [`PORT_STATUS`], published every 100 ms. Its age tells whether the
/// Engine runs.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Status {
    pub state: EngineState,
    /// Seconds recorded so far (of the current or last recording).
    pub seconds: f32,
    /// The nonce of the last command the Engine acted on.
    pub ack: u32,
    /// The instance being (or last) recorded.
    pub key: u64,
    /// Records lost so far in this recording (the reader fell a ring behind).
    pub lost_records: u32,
    /// Gaps in the instance's sample positions (blocks it did not send), filled with silence.
    pub gaps: u32,
    /// The latest difference between the records' clock and their sample count, in ms.
    pub drift_ms: f32,
    pub sample_rate: f32,
    /// The Engine's process id (for the watchdog, which ends a hung Engine).
    pub pid: u32,
    /// Retained at idle so an editor can identify the take still being saved.
    pub take: u64,
    pub replies: [Option<operation::Reply>; REPLY_COUNT],
}

const LEGACY_STATUS_VALUES: usize = 13;
const REPLIES_AT: usize = LEGACY_STATUS_VALUES + 4;
const REPLY_COUNT: usize = 3;
pub const STATUS_VALUES: usize = REPLIES_AT + REPLY_COUNT * operation::REPLY_VALUES;

impl Status {
    /// Keep the most recent replies first without evicting history for a repeated publication.
    pub fn reply(&mut self, reply: operation::Reply) {
        if self.replies[0] != Some(reply) {
            self.replies.rotate_right(1);
            self.replies[0] = Some(reply);
        }
    }

    /// Look up the exact operation, including the target instance and take.
    pub fn verdict(&self, command: operation::Operation) -> Option<operation::Verdict> {
        self.replies
            .iter()
            .flatten()
            .find(|r| r.command == command)
            .map(|r| r.verdict)
    }

    pub fn to_values(&self) -> [f32; STATUS_VALUES] {
        let mut values = [0.0; STATUS_VALUES];
        let k = split_key(self.key);
        values[..LEGACY_STATUS_VALUES].copy_from_slice(&[
            self.state as u32 as f32,
            self.seconds,
            self.ack as f32,
            k[0],
            k[1],
            k[2],
            k[3],
            self.lost_records.min(1 << 24) as f32,
            self.gaps.min(1 << 24) as f32,
            self.drift_ms,
            self.sample_rate,
            (self.pid & 0xffff) as f32,
            (self.pid >> 16) as f32,
        ]);
        values[LEGACY_STATUS_VALUES..REPLIES_AT].copy_from_slice(&split_key(self.take));
        let (fields, _) = values[REPLIES_AT..].as_chunks_mut::<{ operation::REPLY_VALUES }>();
        for (v, reply) in fields.iter_mut().zip(self.replies) {
            if let Some(reply) = reply {
                reply.write(v);
            }
        }
        values
    }

    pub fn from_values(v: &[f32]) -> Option<Status> {
        if v.len() < LEGACY_STATUS_VALUES {
            return None;
        }
        let mut replies = [None; REPLY_COUNT];
        if let Some(fields) = v.get(REPLIES_AT..) {
            let (fields, _) = fields.as_chunks::<{ operation::REPLY_VALUES }>();
            for (reply, fields) in replies.iter_mut().zip(fields) {
                *reply = operation::Reply::read(fields);
            }
        }
        Some(Status {
            state: match v[0] as u32 {
                1 => EngineState::Recording,
                2 => EngineState::Paused,
                _ => EngineState::Idle,
            },
            seconds: v[1],
            ack: v[2] as u32,
            key: join_key(&v[3..7]),
            lost_records: v[7] as u32,
            gaps: v[8] as u32,
            drift_ms: v[9],
            sample_rate: v[10],
            pid: v[11] as u32 | ((v[12] as u32) << 16),
            take: v.get(LEGACY_STATUS_VALUES..REPLIES_AT).map_or(0, join_key),
            replies,
        })
    }
}

/// A 64-bit key as four 16-bit floats (exact in `f32`).
fn split_key(key: u64) -> [f32; 4] {
    [0, 1, 2, 3].map(|i| ((key >> (16 * i)) & 0xffff) as f32)
}

fn join_key(v: &[f32]) -> u64 {
    v.iter()
        .take(4)
        .enumerate()
        .fold(0, |k, (i, &x)| k | ((x as u64 & 0xffff) << (16 * i)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_round_trips() {
        let h = AudioHeader {
            channels: 2,
            frames: 512,
            sample_rate: 44_100.0,
            position: 1 << 40,
            flags: 3,
        };
        assert_eq!(AudioHeader::decode(&h.encode()), Some(h));
        assert_eq!(h.samples_bytes(), 2 * 512 * 4);
        assert_eq!(AudioHeader::decode(&h.encode()[..HEADER_BYTES - 1]), None);
    }

    #[test]
    fn command_and_status_round_trip_through_floats() {
        let key = 0xfedc_ba98_7654_3210;
        let c = Command {
            nonce: (1 << 24) - 1,
            op: Op::Stop,
            key,
        };
        assert_eq!(Command::from_values(&c.to_values()), Some(c));
        assert_eq!(
            Command::from_values(&[0.0; COMMAND_VALUES]),
            None,
            "nothing published yet"
        );
        let s = Status {
            state: EngineState::Recording,
            seconds: 12.5,
            ack: 77,
            key,
            lost_records: 3,
            gaps: 1,
            drift_ms: -0.25,
            sample_rate: 48_000.0,
            pid: 0x1234_5678,
            ..Status::default()
        };
        assert_eq!(Status::from_values(&s.to_values()), Some(s));
        assert_eq!(
            Status::from_values(&s.to_values()[..LEGACY_STATUS_VALUES]),
            Some(s)
        );
    }

    #[test]
    fn bars_and_transport_values() {
        assert_eq!(bar_number(Some(0.0), Some((4, 4))), 1);
        assert_eq!(bar_number(Some(8.0), Some((4, 4))), 3);
        assert_eq!(
            bar_number(Some(7.0), Some((7, 8))),
            3,
            "7/8 is 3.5 quarter notes a bar"
        );
        assert_eq!(bar_number(None, Some((4, 4))), 0);
        let t = TransportValues {
            playing: true,
            bar: 1234,
            sound: true,
            pid: 0xfedc_ba98,
        };
        assert_eq!(TransportValues::from_values(&t.to_values()), Some(t));
    }

    #[test]
    fn nonces_are_exact_in_f32_and_never_zero() {
        assert_ne!(nonce_from(0), nonce_from(0));
        assert_ne!(nonce_from(0), nonce_from(16_777_215_000));
        for t in [0, 999, 1_000, u64::MAX, 16_777_215_000, 16_777_214_999] {
            let n = nonce_from(t);
            assert!(n > 0 && n < (1 << 24));
            assert_eq!(n as f32 as u32, n);
        }
    }
}

// ---- Recording requests (plugin -> Engine, a JSON file read when a recording starts) ----------

pub mod catalog;
pub mod defaults;
pub mod engine;
pub mod format;
pub mod host;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod operation;
pub mod paths;
pub mod project;
pub mod record;
pub mod screen;
pub mod timelapse;

pub mod request {
    //! The current preview and live masks, also used by legacy tools and extensions.
    //! A new recording command carries its own immutable snapshot in [`crate::operation`].
    //! Missing fields take their defaults for existing settings and requests.

    use serde::{Deserialize, Serialize};
    use std::path::PathBuf;

    /// What to record.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum Target {
        /// The DAW's main window (see [`Request::daw_process`]).
        #[default]
        Daw,
        Window {
            hwnd: i64,
        },
        Monitor {
            index: u32,
        },
        /// Physical pixels on the screen: left, top, right, bottom.
        Region {
            rect: [i32; 4],
        },
        /// Sound only.
        None,
        /// The mouse pointer (0.3.0): drawn over the source under it, where it is on that source
        /// (its own rectangle is not used). New profiles have it on top.
        Cursor,
    }

    /// Window metadata saved with the profile only. A layer label is freely editable.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct WindowIdentity {
        pub title: String,
        pub application: String,
        pub pid: u32,
        pub unique: bool,
    }

    /// A Windows region must show part of a connected output. One across outputs records the
    /// part on the output holding most of it, as 0.3.x did (the Engine logs it): refusing it
    /// stopped recordings that worked, such as a region saved before the monitors changed.
    pub fn check_region([x, y, r, b]: [i32; 4], monitors: &[[i32; 4]]) -> Result<(), String> {
        if x < r
            && y < b
            && monitors
                .iter()
                .any(|&[l, t, right, bottom]| x < right && l < r && y < bottom && t < b)
        {
            return Ok(());
        }
        Err("Select a region on a connected monitor.".into())
    }

    #[cfg(test)]
    #[test]
    fn regions_need_a_connected_output() {
        let screens = [[-1080, 0, 0, 1920], [0, 0, 1920, 1080]];
        assert!(check_region([-1080, 0, 0, 1920], &screens).is_ok());
        assert!(
            check_region([-5, 0, 5, 100], &screens).is_ok(),
            "across two outputs"
        );
        assert!(check_region([100, 0, 100, 100], &screens).is_err(), "empty");
        assert!(
            check_region([1920, 0, 2000, 100], &screens).is_err(),
            "beside every output"
        );
    }

    /// A source of the picture of a recording profile: what it shows and where on the canvas
    /// (`rect`: left, top, width, height as parts of the canvas, 0 to 1). The source keeps its
    /// shape inside the rectangle. Layers are drawn in order: the last one on top.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct Layer {
        #[serde(skip_serializing_if = "Option::is_none")]
        pub window: Option<WindowIdentity>,
        pub name: String,
        pub target: Target,
        pub rect: [f32; 4],
        pub visible: bool,
        /// What is cut off the source before it is placed: left, top, right, bottom, as parts
        /// of the source (0 to 1; all 0: the whole source).
        pub crop: [f32; 4],
        /// A window source's sound (0.3.0: what its program plays, through Windows' process
        /// loopback): the sound tracks it goes to (bit 0 = track 1); 0 = its sound is not
        /// recorded. Other sources have no sound of their own.
        pub audio_tracks: u8,
    }

    /// Nothing cut off.
    pub const NO_CROP: [f32; 4] = [0.0; 4];

    /// The part of a source a crop keeps: left, top, right, bottom (0 to 1), never empty.
    pub fn crop_window(crop: [f32; 4]) -> [f32; 4] {
        let c = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 0.95)
            } else {
                0.0
            }
        };
        let [l, t, r, b] = crop.map(c);
        let (l, r) = if l + r > 0.95 {
            (l * 0.95 / (l + r), r * 0.95 / (l + r))
        } else {
            (l, r)
        };
        let (t, b) = if t + b > 0.95 {
            (t * 0.95 / (t + b), b * 0.95 / (t + b))
        } else {
            (t, b)
        };
        [l, t, 1.0 - r, 1.0 - b]
    }

    /// The whole canvas.
    pub const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    impl Default for Layer {
        fn default() -> Self {
            Layer {
                window: None,
                name: String::new(),
                target: Target::Daw,
                rect: FULL,
                visible: true,
                crop: NO_CROP,
                audio_tracks: 1,
            }
        }
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct Video {
        pub max_width: u32,
        pub max_height: u32,
        pub fps: u32,
        /// 0..=100.
        pub quality: u32,
        pub max_kbps: u32,
        pub keyframe_seconds: u32,
        pub b_frames: u32,
        pub cursor: bool,
        /// A frame at every tick of `fps` even when nothing changed (editing software likes it).
        pub constant_rate: bool,
        /// The video codec: "h264", "hevc" or "av1" ([`crate::format::VIDEO_CODECS`]).
        pub codec: String,
        /// The file: "mp4", "mov", "mkv", "webm" or "gif" ([`crate::format::CONTAINERS`]).
        pub container: String,
    }

    impl Default for Video {
        /// The "standard" preset (chapter 5): 1080p, 30 fps, quality with a ceiling.
        fn default() -> Self {
            Video {
                max_width: 1920,
                max_height: 1080,
                fps: 30,
                quality: 60,
                max_kbps: 4_000,
                keyframe_seconds: 5,
                b_frames: 0,
                cursor: true,
                constant_rate: false,
                codec: "h264".into(),
                container: "mp4".into(),
            }
        }
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct Audio {
        /// "aac" (default), "opus", "flac", "pcm" (24-bit), "pcm_f32" (32-bit float), or "wav" (the sound alone into a WAV
        /// file, for checks).
        pub codec: String,
        pub kbps: u32,
        /// The rate the file's sound is at: 0 = automatic (the codec's choice from the DAW's
        /// rate, as before 0.3.0), 44100 or 48000. Opus is always 48 kHz.
        pub sample_rate: u32,
        /// Normalization when the recording ends: 0 = off, [`crate::format::NORMALIZE_PEAK`] (raised
        /// until the peak reaches the ceiling, at most [`crate::format::NORMALIZE_MAX_LUFS`] loud),
        /// or the integrated loudness to bring the sound to (LUFS, e.g. -14.0; at most
        /// [`crate::format::NORMALIZE_MAX_BOOST_DB`] up). The gain is constant.
        pub normalize_lufs: f32,
        /// What keeps the sound under 0 dBFS (always on): "limiter" (look-ahead, true peak) or
        /// "clipper" (hard clipping at the ceiling).
        pub peak_guard: String,
        /// The sound tracks of the file (0.3.0, as OBS's): 1 ..= [`crate::format::MAX_TRACKS`].
        /// Each source of sound says which tracks it goes to (`daw_tracks`, `mic_tracks`,
        /// [`Layer::audio_tracks`]); track 1 is the one players play.
        pub tracks: u32,
        /// The DAW's sound (or the PC's, standalone) and the microphone: their tracks (bit 0 =
        /// track 1).
        pub daw_tracks: u8,
        pub mic_tracks: u8,
        /// The DAW's delay to take into account (0.3.0, the quality preset's): the sound the
        /// plugin is given is heard later (the audio interface's output buffer: ASIO; plugins
        /// after Wipper that the host delays), and the screen shows what is heard. 0 = not taken
        /// into account (as before), [`crate::format::DAW_DELAY_AUTO`] = estimated from the DAW's
        /// blocks, else milliseconds (at most [`crate::format::DAW_DELAY_MAX_MS`]).
        pub daw_delay_ms: i32,
        /// 1.0.0: how much later the picture goes against the DAW's sound (ms, the user's, for
        /// every preset; at most ±[`crate::format::PICTURE_DELAY_MAX_MS`]). Plugins before
        /// Wipper that the host delays (FL Studio's Master: Maximus, a linear-phase EQ…) give
        /// Wipper its sound that much after the DAW's screen shows it, and no plugin format tells
        /// a plugin how much: positive puts the DAW's sound that much earlier in the file
        /// (against the picture and the microphone); negative, later. 0 = none.
        pub picture_delay_ms: i32,
        /// The microphone (Engine side): device id ("" = default), gain in dB, on/off.
        pub mic: bool,
        pub mic_device: String,
        pub mic_gain_db: f32,
        /// Where the sound comes from: "plugin" (the DAW, through MegaLink), "loopback" (what the
        /// PC plays: the standalone app) or [`crate::format::NO_SOUND`] (the picture alone, since
        /// 1.1.3); and the playback device for the loopback.
        pub source: String,
        pub loopback_device: String,
    }

    impl Default for Audio {
        fn default() -> Self {
            Audio {
                codec: "aac".into(),
                kbps: 192,
                sample_rate: 0,
                normalize_lufs: 0.0,
                peak_guard: "limiter".into(),
                tracks: 1,
                daw_tracks: 1,
                mic_tracks: 1,
                // 0.3.0: on by default (the owner's choice), from the DAW's blocks.
                daw_delay_ms: crate::format::DAW_DELAY_AUTO,
                picture_delay_ms: 0,
                mic: false,
                mic_device: String::new(),
                mic_gain_db: 0.0,
                source: "plugin".into(),
                loopback_device: String::new(),
            }
        }
    }

    impl Audio {
        /// The part of the sound a quality preset holds (codec, bitrate, rate, the DAW's delay);
        /// the rest (the microphone, the source, normalization, the peak guard) is the user's, for
        /// every preset.
        pub fn quality_part(&self) -> Audio {
            Audio {
                codec: self.codec.clone(),
                kbps: self.kbps,
                sample_rate: self.sample_rate,
                daw_delay_ms: self.daw_delay_ms,
                ..Audio::default()
            }
        }

        /// The same quality-preset part.
        pub fn same_quality(&self, other: &Audio) -> bool {
            self.codec == other.codec
                && self.kbps == other.kbps
                && self.sample_rate == other.sample_rate
                && self.daw_delay_ms == other.daw_delay_ms
        }
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
    #[serde(default)]
    pub struct Request {
        pub key: u64,
        /// The plugin's process (the DAW, unless `daw_pid` is there): the instance's in the
        /// catalog.
        pub pid: u32,
        /// macOS: the DAW's process when the plugin runs in another one (an Audio Unit out of
        /// process). Its windows are the DAW's; nothing else is asked of it.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub daw_pid: Option<u32>,
        /// Present on host-resolved requests. Legacy tools can still supply their own targets.
        pub recording_revision: Option<u64>,
        pub target: Target,
        /// Rectangles painted over (Wipper's editor where Windows could not leave it out).
        pub masks: Vec<[i32; 4]>,
        pub video: Video,
        pub audio: Audio,
        /// Where the file goes ("" = the Engine's default folder).
        pub out_dir: String,
        /// The second folder ("" = none): used when `out_dir`'s drive runs out of room.
        pub out_dir2: String,
        /// The start of the file's name (the project or track name); "" = "Wipper".
        pub name: String,
        /// A preset name, for the file's metadata and the status.
        pub preset: String,
        /// The encoder ("mf", "ffmpeg", `sdk:<dll>`) and FFmpeg's program and arguments.
        pub encoder: String,
        pub ffmpeg_path: String,
        pub ffmpeg_args: String,
        /// The recording profile's sources (bottom first). Empty: `target` alone, on the whole
        /// picture (requests of before the profiles, and tools).
        pub layers: Vec<Layer>,
        /// The canvas the layers are placed on (pixels, scaled down to the video's largest size);
        /// None: the size of the bottom layer's source.
        pub canvas: Option<[u32; 2]>,
        /// The DAW project it belongs to, when it has a name: its folder in `out_dir` or `out_dir2`.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub project: Option<super::project::Project>,
        /// It is a segment of the project's timelapse, for the timelapse's own Engine.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub timelapse: Option<super::timelapse::Segment>,
    }

    impl Request {
        /// The process whose windows are the DAW's ([`Target::Daw`]).
        pub fn daw_process(&self) -> u32 {
            self.daw_pid.unwrap_or(self.pid)
        }
    }

    /// The folder of the request files.
    pub fn dir() -> PathBuf {
        crate::paths::local()
            .join("Wipper")
            .join(format!("requests{}", super::suffix()))
    }

    pub fn path(key: u64) -> PathBuf {
        dir().join(format!("{key:016x}.json"))
    }

    /// A job for the Engine besides recording: fit `file` into `mb` megabytes (`Op::Fit`).
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
    #[serde(default)]
    pub struct Job {
        pub file: String,
        pub mb: f64,
    }

    pub fn job_path(key: u64) -> PathBuf {
        dir().join(format!("{key:016x}.job.json"))
    }

    pub fn write_job(key: u64, job: &Job) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        std::fs::write(
            job_path(key),
            serde_json::to_vec(job).map_err(std::io::Error::other)?,
        )
    }

    pub fn read_job(key: u64) -> Option<Job> {
        serde_json::from_slice(&std::fs::read(job_path(key)).ok()?).ok()
    }

    /// Writes the request (atomically: a temporary file renamed over the old one).
    pub fn write(request: &Request) -> std::io::Result<()> {
        let path = path(request.key);
        std::fs::create_dir_all(dir())?;
        let bytes = serde_json::to_vec_pretty(request).map_err(std::io::Error::other)?;
        let tmp = path.with_extension(format!("{:016x}.tmp", crate::new_id()));
        write_new(&tmp, &bytes, Some(&path))
    }

    // Only remove a file we created. A failed create_new can mean it belongs to another request.
    pub(super) fn write_new(
        path: &std::path::Path,
        bytes: &[u8],
        publish_as: Option<&std::path::Path>,
    ) -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::fs::File::create_new(path)?;
        let written = file.write_all(bytes).and_then(|_| file.flush());
        drop(file);
        let result = written.and_then(|_| match publish_as {
            Some(destination) => std::fs::rename(path, destination),
            None => Ok(()),
        });
        let Err(error) = result else { return Ok(()) };
        match remove_if_present(path) {
            Ok(()) => Err(error),
            Err(cleanup) => Err(std::io::Error::new(
                error.kind(),
                format!("{error}; cannot remove {}: {cleanup}", path.display()),
            )),
        }
    }

    pub(super) fn remove_if_present(path: &std::path::Path) -> std::io::Result<()> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    /// Reads the request of `key`; None when there is none or it does not parse.
    pub fn read(key: u64) -> Option<Request> {
        serde_json::from_slice::<Request>(&std::fs::read(path(key)).ok()?)
            .ok()
            .filter(|r| r.key == key)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn missing_fields_take_defaults_and_targets_round_trip() {
            let r: Request = serde_json::from_str(
                r#"{"key": 5, "target": {"kind": "region", "rect": [1, 2, 3, 4]}}"#,
            )
            .unwrap();
            assert_eq!(r.key, 5);
            assert_eq!(r.target, Target::Region { rect: [1, 2, 3, 4] });
            assert_eq!(r.video, Video::default());
            let back: Request = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
            assert_eq!(back, r);
        }

        #[test]
        fn the_daw_is_the_plugins_process_unless_the_request_names_another() {
            // As written before the field, and by a plugin inside the DAW: no such key.
            let old: Request = serde_json::from_str(r#"{"key": 5, "pid": 70}"#).unwrap();
            assert_eq!((old.pid, old.daw_pid, old.daw_process()), (70, None, 70));
            assert!(!serde_json::to_string(&old).unwrap().contains("daw_pid"));
            let hosted = Request {
                daw_pid: Some(12),
                ..old
            };
            let back: Request =
                serde_json::from_str(&serde_json::to_string(&hosted).unwrap()).unwrap();
            assert_eq!((back.pid, back.daw_process()), (70, 12));
        }
    }
}
