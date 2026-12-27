//! The Wipper SDK: what another program needs to work with Wipper natively.
//!
//! - **Record** ([`Recorder`]): the program becomes a Wipper source. It chooses what is recorded
//!   (its own window by default, another window, a monitor, a region or nothing), the quality and
//!   the folder, sends its sound ([`AudioSender`]) or has the PC's sound recorded, and starts,
//!   pauses and stops recordings. The Wipper Engine does the capture and the encoding.
//! - **Timelapse** ([`timelapse`]): a recorder also records a timelapse of the work in the program
//!   over many sessions ([`Recorder::start_timelapse`]); every timelapse on the computer can be
//!   listed, checked against its production record and exported as one video.
//! - **Engine** ([`engine`]): the Engine runs as a background child process of the program,
//!   without a window; it quits by itself a few seconds after the last [`Recorder`] is gone. The
//!   program ships it: `wipper-engine` from the SDK's release package goes beside the program
//!   ([`engine::find`]). Wipper itself need not be installed for what a [`Recorder`] does.
//! - **Receive** ([`receiver`]): the sound of every live Wipper instance (the Wipper plugin in a
//!   DAW, or another program's recorder), as planar `f32` blocks with their sample positions.
//! - **Host** ([`Host`]): a DAW registers itself, so the Wipper plugin it hosts records its main
//!   window and its own buttons can operate those Wipper instances, their timelapse too.
//!
//! The C API (`include/wipper_sdk.h`) wraps the same functions ([`ffi`]).
//!
//! Every call is made off the audio thread, except [`AudioSender::write`], which neither blocks
//! nor allocates.

#![warn(clippy::undocumented_unsafe_blocks)]

mod canvas;
pub mod engine;
pub mod ffi;
mod host;
pub mod receiver;
mod recorder;
pub mod timelapse;

pub use host::{Action, Host};
pub use recorder::{
    AudioSender, AudioSource, MAX_CHANNELS, Quality, Recorder, RecorderState, Status, Target,
};

/// The SDK's version, also of its C ABI: a program checks it before relying on a function added
/// later (`wipper_sdk_version`).
pub const VERSION: u32 = 2;

/// Why a call failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// An argument the call does not accept (a size, a string, a missing pointer).
    InvalidArgument,
    /// Another operation of this recorder is still waiting for the Engine, or a recording runs.
    Busy,
    /// No recording to pause, resume or stop; no such Wipper instance or timelapse.
    NotFound,
    /// The Engine was not found or could not be started.
    Engine,
    /// The recording settings cannot be recorded (the codec, the container, the size).
    Settings,
    /// Files or shared memory.
    Io,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::new(ErrorKind::Io, error.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests;
