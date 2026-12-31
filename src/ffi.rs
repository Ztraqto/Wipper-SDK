//! The C API (`include/wipper_sdk.h`): the same functions for C, C++ and any language that
//! calls C. Handles are opaque pointers; a call returns `WIPPER_OK` (0) or a negative
//! `WIPPER_ERROR_*`, and `wipper_last_error` says why. Strings are UTF-8 and NUL-terminated.
//!
//! No panic crosses the boundary: one becomes `WIPPER_ERROR_INTERNAL`.

use crate::receiver::{Instance, Receiver};
use crate::timelapse::{
    self, Cards, Export, ExportOptions, ExportQuality, ExportState, Mode, Timelapse,
    TimelapseState, TimelapseStatus, Trouble,
};
use crate::{
    AudioSender, AudioSource, Error, ErrorKind, Host, MAX_CHANNELS, Quality, Recorder,
    RecorderState, Target,
};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::Duration;

pub const WIPPER_OK: i32 = 0;
pub const WIPPER_ERROR_INVALID_ARGUMENT: i32 = -1;
pub const WIPPER_ERROR_BUSY: i32 = -2;
pub const WIPPER_ERROR_NOT_FOUND: i32 = -3;
pub const WIPPER_ERROR_ENGINE: i32 = -4;
pub const WIPPER_ERROR_SETTINGS: i32 = -5;
pub const WIPPER_ERROR_IO: i32 = -6;
pub const WIPPER_ERROR_INTERNAL: i32 = -7;

const FILE_BYTES: usize = 4096;
const ERROR_BYTES: usize = 1024;
const NAME_BYTES: usize = 256;
const ID_BYTES: usize = 128;

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::default());
}

fn set_error(message: &str) {
    let text = CString::new(message.replace('\0', " ")).unwrap_or_default();
    LAST_ERROR.with(|last| *last.borrow_mut() = text);
}

fn code(error: &Error) -> i32 {
    set_error(&error.message);
    match error.kind {
        ErrorKind::InvalidArgument => WIPPER_ERROR_INVALID_ARGUMENT,
        ErrorKind::Busy => WIPPER_ERROR_BUSY,
        ErrorKind::NotFound => WIPPER_ERROR_NOT_FOUND,
        ErrorKind::Engine => WIPPER_ERROR_ENGINE,
        ErrorKind::Settings => WIPPER_ERROR_SETTINGS,
        ErrorKind::Io => WIPPER_ERROR_IO,
    }
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidArgument, message)
}

/// Runs `f` and turns its result into a code; a panic is an internal error.
fn call(f: impl FnOnce() -> crate::Result<()>) -> i32 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => WIPPER_OK,
        Ok(Err(error)) => code(&error),
        Err(_) => {
            set_error("internal error in the Wipper SDK");
            WIPPER_ERROR_INTERNAL
        }
    }
}

/// Runs `f` and returns its number (0 or more), or the error's code.
fn number(f: impl FnOnce() -> crate::Result<i32>) -> i32 {
    let mut number = 0;
    let result = call(|| f().map(|n| number = n));
    if result == WIPPER_OK { number } else { result }
}

/// Runs `f` that makes a handle; null on failure.
fn make<T>(f: impl FnOnce() -> crate::Result<T>) -> *mut T {
    let mut made = None;
    if call(|| f().map(|value| made = Some(value))) != WIPPER_OK {
        return std::ptr::null_mut();
    }
    made.map_or(std::ptr::null_mut(), |value| Box::into_raw(Box::new(value)))
}

/// # Safety
/// `text` is null or a NUL-terminated string that lives for the call.
unsafe fn text<'a>(text: *const c_char) -> crate::Result<Option<&'a str>> {
    if text.is_null() {
        return Ok(None);
    }
    // SAFETY: the caller's contract.
    let text = unsafe { CStr::from_ptr(text) };
    text.to_str()
        .map(Some)
        .map_err(|_| invalid("a string is not UTF-8"))
}

/// # Safety
/// As [`text`].
unsafe fn path(path: *const c_char) -> crate::Result<Option<PathBuf>> {
    // SAFETY: the caller's contract.
    Ok(unsafe { text(path) }?
        .filter(|p| !p.is_empty())
        .map(PathBuf::from))
}

/// # Safety
/// `handle` is null or a live handle of this type, not used by another thread during the call
/// when `&mut` is taken.
unsafe fn handle<'a, T>(handle: *mut T) -> crate::Result<&'a mut T> {
    // SAFETY: the caller's contract.
    unsafe { handle.as_mut() }.ok_or_else(|| invalid("the handle is null"))
}

/// # Safety
/// `handle` is null or a live handle of this type.
unsafe fn shared<'a, T>(handle: *mut T) -> crate::Result<&'a T> {
    // SAFETY: the caller's contract.
    unsafe { handle.as_ref() }.ok_or_else(|| invalid("the handle is null"))
}

/// Drops a handle made by [`make`].
/// # Safety
/// `handle` is null or a live handle from [`make`], used by no other thread now or later.
unsafe fn free<T>(handle: *mut T) {
    if handle.is_null() {
        return;
    }
    // SAFETY: the caller's contract; the handle came from `Box::into_raw`.
    let dropped = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(handle) })));
    if dropped.is_err() {
        set_error("internal error in the Wipper SDK while freeing a handle");
    }
}

/// Copies `from` into `to` as a NUL-terminated string, cut at a character boundary.
/// Refuses a structure that is null or smaller than this version's, before there is a reference to
/// all of it.
/// # Safety
/// `p` is null or points to a structure that begins with its size in bytes.
unsafe fn sized<T>(p: *const T, null: &str, small: &str) -> crate::Result<()> {
    if p.is_null() {
        return Err(invalid(null));
    }
    // SAFETY: the caller's contract.
    if (unsafe { p.cast::<u32>().read() } as usize) < size_of::<T>() {
        return Err(invalid(small));
    }
    Ok(())
}

pub(crate) fn copy_text(to: &mut [c_char], from: &str) {
    let Some(room) = to.len().checked_sub(1) else {
        return;
    };
    let mut end = from.len().min(room);
    while !from.is_char_boundary(end) {
        end -= 1;
    }
    for (to, from) in to.iter_mut().zip(&from.as_bytes()[..end]) {
        *to = *from as c_char;
    }
    to[end] = 0;
}

#[unsafe(no_mangle)]
pub extern "C" fn wipper_sdk_version() -> u32 {
    crate::VERSION
}

/// The calling thread's last error, valid until its next failing call.
#[unsafe(no_mangle)]
pub extern "C" fn wipper_last_error() -> *const c_char {
    LAST_ERROR.with(|last| last.borrow().as_ptr())
}

// ---- Engine ----------------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn wipper_engine_running() -> i32 {
    i32::from(crate::engine::running())
}

/// # Safety
/// `path` is null or a string; `pid` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_engine_start(path: *const c_char, pid: *mut u32) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let path = unsafe { self::path(path) }?;
        let started = crate::engine::start(path.as_deref())?;
        // SAFETY: the caller's contract.
        if let Some(pid) = unsafe { pid.as_mut() } {
            *pid = started.unwrap_or(0);
        }
        Ok(())
    })
}

// ---- Recorder --------------------------------------------------------------------------------

pub const WIPPER_TARGET_OWN_WINDOW: i32 = 0;
pub const WIPPER_TARGET_WINDOW: i32 = 1;
pub const WIPPER_TARGET_MONITOR: i32 = 2;
pub const WIPPER_TARGET_REGION: i32 = 3;
pub const WIPPER_TARGET_NONE: i32 = 4;

pub const WIPPER_CONSTANT_RATE_ON: i32 = 1;
pub const WIPPER_CONSTANT_RATE_OFF: i32 = 2;

/// `WipperQuality`: 0, a null string and -1 (`cursor`, whose 0 is off) keep the user's Wipper
/// setting.
#[repr(C)]
pub struct WipperQuality {
    /// `sizeof(WipperQuality)`, which tells the fields the caller knows (`read_quality`).
    pub struct_size: u32,
    pub max_width: u32,
    pub max_height: u32,
    pub fps: u32,
    pub quality: u32,
    pub max_kbps: u32,
    pub video_codec: *const c_char,
    pub container: *const c_char,
    pub audio_codec: *const c_char,
    pub audio_kbps: u32,
    pub audio_sample_rate: u32,
    pub cursor: i32,
    /// Since SDK version 3, as what follows.
    pub keyframe_seconds: u32,
    /// 0 or `WIPPER_CONSTANT_RATE_*`.
    pub constant_rate: i32,
}

/// Where the fields of a `WipperQuality` up to SDK version 2 end, and its size: with the padding
/// after them, in which a new field is now.
const QUALITY_2_FIELDS: usize = std::mem::offset_of!(WipperQuality, keyframe_seconds);
pub(crate) const QUALITY_2_SIZE: usize =
    QUALITY_2_FIELDS.next_multiple_of(std::mem::align_of::<WipperQuality>());

/// The caller's `WipperQuality`, whose `struct_size` tells the version of its header: a field that
/// one does not have is 0. Nothing after `struct_size` bytes is read, nor an earlier one's padding.
/// # Safety
/// `quality` is null or points to `struct_size` readable bytes, that number first.
pub(crate) unsafe fn read_quality(quality: *const WipperQuality) -> crate::Result<WipperQuality> {
    if quality.is_null() {
        return Err(invalid("the quality is null"));
    }
    // SAFETY: the caller's contract; `struct_size` is the first field.
    let size = unsafe { quality.cast::<u32>().read() } as usize;
    let known = if size >= size_of::<WipperQuality>() {
        size_of::<WipperQuality>()
    } else if size >= QUALITY_2_SIZE {
        QUALITY_2_FIELDS
    } else {
        return Err(invalid("WipperQuality.struct_size is too small"));
    };
    let mut read = std::mem::MaybeUninit::<WipperQuality>::zeroed();
    // SAFETY: `known` bytes are in the caller's structure and in this one, and every field of a
    // `WipperQuality` may be 0.
    unsafe {
        std::ptr::copy_nonoverlapping(quality.cast::<u8>(), read.as_mut_ptr().cast::<u8>(), known);
        Ok(read.assume_init())
    }
}

#[repr(C)]
pub struct WipperStatus {
    /// `sizeof(WipperStatus)`, set by the caller.
    pub struct_size: u32,
    /// `WIPPER_STATE_*`.
    pub state: i32,
    pub engine_running: i32,
    pub seconds: f64,
    pub bytes: u64,
    pub take: u64,
    pub file: [c_char; FILE_BYTES],
    pub error: [c_char; ERROR_BYTES],
}

/// # Safety
/// `name` is a string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_new(name: *const c_char) -> *mut Recorder {
    // SAFETY: the caller's contract.
    make(|| Recorder::new(unsafe { text(name) }?.unwrap_or_default()))
}

/// Stops the recorder's recording, if one runs, and frees it.
/// # Safety
/// `recorder` is null or a live recorder, used by no other thread now or later.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_free(recorder: *mut Recorder) {
    // SAFETY: the caller's contract.
    unsafe { free(recorder) };
}

/// # Safety
/// `recorder` is a live recorder.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_key(recorder: *mut Recorder) -> u64 {
    // SAFETY: the caller's contract.
    unsafe { recorder.as_ref() }.map_or(0, Recorder::key)
}

/// `window` is read for `WIPPER_TARGET_WINDOW`, `monitor` for `WIPPER_TARGET_MONITOR`, and
/// `region` (left, top, right, bottom) for `WIPPER_TARGET_REGION`.
/// # Safety
/// `recorder` is a live recorder; `region` is null or four readable values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_set_target(
    recorder: *mut Recorder,
    kind: i32,
    window: i64,
    monitor: u32,
    region: *const i32,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let recorder = unsafe { shared(recorder) }?;
        let target = match kind {
            WIPPER_TARGET_OWN_WINDOW => Target::OwnWindow,
            WIPPER_TARGET_WINDOW if window != 0 => Target::Window(window),
            WIPPER_TARGET_MONITOR => Target::Monitor(monitor),
            WIPPER_TARGET_REGION if !region.is_null() => {
                // SAFETY: the caller's contract.
                let r = unsafe { std::slice::from_raw_parts(region, 4) };
                if r[0] >= r[2] || r[1] >= r[3] {
                    return Err(invalid("the region is empty"));
                }
                Target::Region([r[0], r[1], r[2], r[3]])
            }
            WIPPER_TARGET_NONE => Target::None,
            _ => {
                return Err(invalid(
                    "unknown target, or its window or region is missing",
                ));
            }
        };
        recorder.set_target(target);
        Ok(())
    })
}

pub const WIPPER_AUDIO_PROGRAM: i32 = 0;
pub const WIPPER_AUDIO_SYSTEM: i32 = 1;
pub const WIPPER_AUDIO_NONE: i32 = 2;

/// # Safety
/// `recorder` is a live recorder.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_set_audio_source(
    recorder: *mut Recorder,
    source: i32,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let recorder = unsafe { shared(recorder) }?;
        recorder.set_audio_source(match source {
            WIPPER_AUDIO_PROGRAM => AudioSource::Program,
            WIPPER_AUDIO_SYSTEM => AudioSource::System,
            WIPPER_AUDIO_NONE => AudioSource::None,
            _ => return Err(invalid("unknown audio source")),
        });
        Ok(())
    })
}

/// # Safety
/// `recorder` is a live recorder; `quality` points to a `WipperQuality` of this or an earlier SDK
/// version, as its `struct_size` says, whose strings live for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_set_quality(
    recorder: *mut Recorder,
    quality: *const WipperQuality,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let recorder = unsafe { shared(recorder) }?;
        // SAFETY: the caller's contract.
        let q = unsafe { read_quality(quality) }?;
        let set = |v: u32| (v != 0).then_some(v);
        // SAFETY: the caller's contract.
        let string = |s: *const c_char| unsafe { text(s) }.map(|s| s.map(str::to_string));
        recorder.set_quality(Quality {
            max_width: set(q.max_width),
            max_height: set(q.max_height),
            fps: set(q.fps),
            quality: set(q.quality),
            max_kbps: set(q.max_kbps),
            video_codec: string(q.video_codec)?,
            container: string(q.container)?,
            audio_codec: string(q.audio_codec)?,
            audio_kbps: set(q.audio_kbps),
            audio_sample_rate: set(q.audio_sample_rate),
            cursor: (q.cursor >= 0).then_some(q.cursor != 0),
            keyframe_seconds: set(q.keyframe_seconds),
            constant_rate: match q.constant_rate {
                0 => None,
                WIPPER_CONSTANT_RATE_ON => Some(true),
                WIPPER_CONSTANT_RATE_OFF => Some(false),
                _ => return Err(invalid("unknown WipperQuality.constant_rate")),
            },
        });
        Ok(())
    })
}

/// `dir` null: the user's Wipper folder; `file_name` null or "": the program's name.
/// # Safety
/// `recorder` is a live recorder; the strings are null or strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_set_output(
    recorder: *mut Recorder,
    dir: *const c_char,
    file_name: *const c_char,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let recorder = unsafe { shared(recorder) }?;
        // SAFETY: the caller's contract.
        let (dir, file_name) = unsafe { (path(dir)?, text(file_name)?) };
        recorder.set_output_dir(dir);
        recorder.set_file_name(file_name.unwrap_or_default());
        Ok(())
    })
}

/// `path` null: the shipped or the installed Engine, the newest one.
/// # Safety
/// `recorder` is a live recorder; `path` is null or a string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_set_engine_path(
    recorder: *mut Recorder,
    path: *const c_char,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let recorder = unsafe { shared(recorder) }?;
        // SAFETY: the caller's contract.
        recorder.set_engine_path(unsafe { self::path(path) }?);
        Ok(())
    })
}

/// # Safety
/// `recorder` is a live recorder; `take` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_start(recorder: *mut Recorder, take: *mut u64) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let started = unsafe { shared(recorder) }?.start()?;
        // SAFETY: the caller's contract.
        if let Some(take) = unsafe { take.as_mut() } {
            *take = started;
        }
        Ok(())
    })
}

/// # Safety
/// `recorder` is a live recorder.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_stop(recorder: *mut Recorder) -> i32 {
    // SAFETY: the caller's contract.
    call(|| unsafe { shared(recorder) }?.stop())
}

/// # Safety
/// `recorder` is a live recorder.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_pause(recorder: *mut Recorder) -> i32 {
    // SAFETY: the caller's contract.
    call(|| unsafe { shared(recorder) }?.pause())
}

/// # Safety
/// `recorder` is a live recorder.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_resume(recorder: *mut Recorder) -> i32 {
    // SAFETY: the caller's contract.
    call(|| unsafe { shared(recorder) }?.resume())
}

pub const WIPPER_STATE_IDLE: i32 = 0;
pub const WIPPER_STATE_STARTING: i32 = 1;
pub const WIPPER_STATE_RECORDING: i32 = 2;
pub const WIPPER_STATE_PAUSED: i32 = 3;
pub const WIPPER_STATE_SAVING: i32 = 4;

/// # Safety
/// `recorder` is a live recorder; `out` points to a writable `WipperStatus` whose `struct_size`
/// is set.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_status(
    recorder: *mut Recorder,
    out: *mut WipperStatus,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let recorder = unsafe { shared(recorder) }?;
        // SAFETY: the caller's contract.
        let out = unsafe {
            sized(
                out,
                "the status is null",
                "WipperStatus.struct_size is too small",
            )?;
            &mut *out
        };
        let status = recorder.status();
        out.state = match status.state {
            RecorderState::Idle => WIPPER_STATE_IDLE,
            RecorderState::Starting => WIPPER_STATE_STARTING,
            RecorderState::Recording => WIPPER_STATE_RECORDING,
            RecorderState::Paused => WIPPER_STATE_PAUSED,
            RecorderState::Saving => WIPPER_STATE_SAVING,
        };
        out.engine_running = i32::from(status.engine_running);
        out.seconds = status.seconds;
        out.bytes = status.bytes;
        out.take = status.take;
        copy_text(&mut out.file, &status.file);
        copy_text(&mut out.error, &status.error);
        Ok(())
    })
}

// ---- Audio sender ----------------------------------------------------------------------------

/// # Safety
/// `recorder` is a live recorder. The sender may outlive it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_audio_sender_new(
    recorder: *mut Recorder,
    sample_rate: f64,
    channels: u32,
) -> *mut AudioSender {
    // SAFETY: the caller's contract.
    make(|| unsafe { shared(recorder) }?.audio_sender(sample_rate, channels as usize))
}

/// Sends one block of `frames` samples per channel; `channels` holds one pointer per channel
/// (as many as the sender was made with). For the audio thread: neither blocks nor allocates.
/// Returns 1 when the block was sent, 0 when not, `WIPPER_ERROR_INVALID_ARGUMENT` for a null
/// pointer. `wipper_last_error` does not tell of it: to keep a message allocates.
/// # Safety
/// `sender` is a live sender used by this thread only; `channels` points to the sender's number
/// of pointers, each to `frames` readable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_audio_sender_write(
    sender: *mut AudioSender,
    channels: *const *const f32,
    frames: u32,
) -> i32 {
    // SAFETY: the caller's contract.
    let (Some(sender), false) = (unsafe { sender.as_mut() }, channels.is_null()) else {
        return WIPPER_ERROR_INVALID_ARGUMENT;
    };
    let count = sender.channels();
    let mut planes: [&[f32]; MAX_CHANNELS] = [&[]; MAX_CHANNELS];
    for (index, plane) in planes[..count].iter_mut().enumerate() {
        // SAFETY: the caller's contract: `count` pointers, each to `frames` floats.
        let pointer = unsafe { *channels.add(index) };
        if pointer.is_null() {
            return WIPPER_ERROR_INVALID_ARGUMENT;
        }
        // SAFETY: as above.
        *plane = unsafe { std::slice::from_raw_parts(pointer, frames as usize) };
    }
    i32::from(sender.write(&planes[..count]))
}

/// # Safety
/// `sender` is null or a live sender, used by no other thread now or later.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_audio_sender_free(sender: *mut AudioSender) {
    // SAFETY: the caller's contract.
    unsafe { free(sender) };
}

// ---- Receiving -------------------------------------------------------------------------------

#[repr(C)]
pub struct WipperInstance {
    pub key: u64,
    pub pid: u32,
    pub sample_rate: f64,
    pub name: [c_char; NAME_BYTES],
}

#[repr(C)]
pub struct WipperBlock {
    pub channels: u32,
    pub frames: u32,
    pub sample_rate: f64,
    pub position: u64,
    pub time_ns: u64,
}

fn write_instance(instance: &Instance, to: &mut WipperInstance) {
    to.key = instance.key;
    to.pid = instance.pid;
    to.sample_rate = instance.sample_rate;
    copy_text(&mut to.name, &instance.name);
}

/// The live Wipper instances: writes up to `max` to `out` (may be null) and returns how many
/// there are.
/// # Safety
/// `out` is null or has room for `max` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_instances(out: *mut WipperInstance, max: u32) -> i32 {
    // SAFETY: the caller's contract.
    unsafe {
        fill(
            out,
            max,
            || Ok(crate::receiver::instances()),
            write_instance,
        )
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wipper_receiver_open(key: u64) -> *mut Receiver {
    make(|| Receiver::open(key))
}

/// The most floats one block can need (`channels * frames`).
/// # Safety
/// `receiver` is a live receiver.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_receiver_max_samples(receiver: *mut Receiver) -> u32 {
    // SAFETY: the caller's contract.
    unsafe { receiver.as_ref() }.map_or(0, |r| u32::try_from(r.max_samples()).unwrap_or(u32::MAX))
}

/// Reads the next block into `samples` (planar: channel 0's frames, then channel 1's...).
/// Returns 1 with a block, 0 when none waits, or an error. A block larger than `capacity` floats
/// is dropped with `WIPPER_ERROR_INVALID_ARGUMENT` (`block` still says its size).
/// # Safety
/// `receiver` is a live receiver used by this thread only; `samples` has room for `capacity`
/// floats; `block` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_receiver_read(
    receiver: *mut Receiver,
    samples: *mut f32,
    capacity: u32,
    block: *mut WipperBlock,
) -> i32 {
    number(|| {
        // SAFETY: the caller's contract.
        let receiver = unsafe { handle(receiver) }?;
        // SAFETY: the caller's contract.
        let info = unsafe { block.as_mut() }.ok_or_else(|| invalid("the block is null"))?;
        let Some(read) = receiver.read()? else {
            return Ok(0);
        };
        *info = WipperBlock {
            channels: read.channels as u32,
            frames: read.frames as u32,
            sample_rate: read.sample_rate,
            position: read.position,
            time_ns: read.time_ns,
        };
        if samples.is_null() || read.samples.len() > capacity as usize {
            return Err(invalid("the samples buffer is too small for the block"));
        }
        // SAFETY: the caller's contract: room for `capacity` floats.
        unsafe {
            std::ptr::copy_nonoverlapping(read.samples.as_ptr(), samples, read.samples.len())
        };
        Ok(1)
    })
}

/// Waits up to `timeout_ms` for a block; returns 1 when one waits.
/// # Safety
/// `receiver` is a live receiver.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_receiver_wait(receiver: *mut Receiver, timeout_ms: u32) -> i32 {
    number(|| {
        // SAFETY: the caller's contract.
        let receiver = unsafe { shared(receiver) }?;
        let timeout = Duration::from_millis(u64::from(timeout_ms));
        Ok(i32::from(receiver.wait(timeout)))
    })
}

/// # Safety
/// `receiver` is null or a live receiver, used by no other thread now or later.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_receiver_free(receiver: *mut Receiver) {
    // SAFETY: the caller's contract.
    unsafe { free(receiver) };
}

// ---- Host ------------------------------------------------------------------------------------

pub const WIPPER_ACTION_TOGGLE: i32 = 1;
pub const WIPPER_ACTION_START: i32 = 2;
pub const WIPPER_ACTION_STOP: i32 = 3;
pub const WIPPER_ACTION_PAUSE: i32 = 4;
pub const WIPPER_ACTION_RESUME: i32 = 5;
pub const WIPPER_ACTION_TIMELAPSE_TOGGLE: i32 = 6;
pub const WIPPER_ACTION_TIMELAPSE_ON: i32 = 7;
pub const WIPPER_ACTION_TIMELAPSE_OFF: i32 = 8;

/// # Safety
/// `name` is a string; `version` is null or a string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_host_register(
    name: *const c_char,
    version: *const c_char,
    window: i64,
) -> *mut Host {
    make(|| {
        // SAFETY: the caller's contract.
        let (name, version) = unsafe { (text(name)?, text(version)?) };
        Host::register(
            name.unwrap_or_default(),
            version.unwrap_or_default(),
            window,
        )
    })
}

/// # Safety
/// `host` is a live host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_host_set_window(host: *mut Host, window: i64) -> i32 {
    // SAFETY: the caller's contract.
    call(|| unsafe { handle(host) }?.set_window(window))
}

/// The Wipper instances in this program: as `wipper_instances`.
/// # Safety
/// `host` is a live host; `out` is null or has room for `max` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_host_instances(
    host: *mut Host,
    out: *mut WipperInstance,
    max: u32,
) -> i32 {
    // SAFETY: the caller's contract.
    unsafe { fill(out, max, || Ok(shared(host)?.instances()), write_instance) }
}

/// # Safety
/// `host` is a live host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_host_send(host: *mut Host, key: u64, action: i32) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let host = unsafe { handle(host) }?;
        let action = match action {
            WIPPER_ACTION_TOGGLE => crate::Action::Toggle,
            WIPPER_ACTION_START => crate::Action::Start,
            WIPPER_ACTION_STOP => crate::Action::Stop,
            WIPPER_ACTION_PAUSE => crate::Action::Pause,
            WIPPER_ACTION_RESUME => crate::Action::Resume,
            WIPPER_ACTION_TIMELAPSE_TOGGLE => crate::Action::TimelapseToggle,
            WIPPER_ACTION_TIMELAPSE_ON => crate::Action::TimelapseOn,
            WIPPER_ACTION_TIMELAPSE_OFF => crate::Action::TimelapseOff,
            _ => return Err(invalid("unknown action")),
        };
        host.send(key, action)
    })
}

/// Unregisters and frees.
/// # Safety
/// `host` is null or a live host, used by no other thread now or later.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_host_free(host: *mut Host) {
    // SAFETY: the caller's contract.
    unsafe { free(host) };
}

// ---- Timelapses ------------------------------------------------------------------------------

pub const WIPPER_TIMELAPSE_FAST: i32 = 0;
pub const WIPPER_TIMELAPSE_FULL: i32 = 1;

/// `WipperTimelapse`: 0 and a null string (but for `id`) are the defaults.
#[repr(C)]
pub struct WipperTimelapse {
    /// `sizeof(WipperTimelapse)`.
    pub struct_size: u32,
    /// `WIPPER_TIMELAPSE_*`.
    pub mode: i32,
    pub id: *const c_char,
    pub name: *const c_char,
    pub interval_ms: u32,
    pub microphone: i32,
    pub canvas_width: u32,
    pub canvas_height: u32,
}

pub const WIPPER_TIMELAPSE_OFF: i32 = 0;
pub const WIPPER_TIMELAPSE_STARTING: i32 = 1;
pub const WIPPER_TIMELAPSE_RECORDING: i32 = 2;
pub const WIPPER_TIMELAPSE_HIDDEN: i32 = 3;
pub const WIPPER_TIMELAPSE_STILL: i32 = 4;
pub const WIPPER_TIMELAPSE_AWAY: i32 = 5;
pub const WIPPER_TIMELAPSE_NO_SPACE: i32 = 6;
pub const WIPPER_TIMELAPSE_OTHER: i32 = 7;
pub const WIPPER_TIMELAPSE_PROBLEM: i32 = 8;

#[repr(C)]
pub struct WipperTimelapseStatus {
    /// `sizeof(WipperTimelapseStatus)`, set by the caller.
    pub struct_size: u32,
    pub state: i32,
    pub seconds: f64,
    pub bytes: u64,
    pub id: [c_char; ID_BYTES],
    pub file: [c_char; FILE_BYTES],
    pub error: [c_char; ERROR_BYTES],
}

/// # Safety
/// `recorder` is a live recorder; `timelapse` points to a `WipperTimelapse` whose strings live
/// for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_start_timelapse(
    recorder: *mut Recorder,
    timelapse: *const WipperTimelapse,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let recorder = unsafe { shared(recorder) }?;
        // SAFETY: the caller's contract.
        let t = unsafe {
            sized(
                timelapse,
                "the timelapse is null",
                "WipperTimelapse.struct_size is too small",
            )?;
            &*timelapse
        };
        // SAFETY: the caller's contract.
        let (id, name) = unsafe { (text(t.id)?, text(t.name)?) };
        recorder.start_timelapse(&Timelapse {
            id: id.unwrap_or_default().into(),
            name: name.unwrap_or_default().into(),
            mode: match (t.mode, t.interval_ms) {
                (WIPPER_TIMELAPSE_FULL, _) => Mode::Full,
                (WIPPER_TIMELAPSE_FAST, 0) => Mode::default(),
                (WIPPER_TIMELAPSE_FAST, ms) => Mode::Fast(ms),
                _ => return Err(invalid("unknown timelapse mode")),
            },
            microphone: t.microphone != 0,
            canvas: (t.canvas_width != 0 || t.canvas_height != 0)
                .then_some([t.canvas_width, t.canvas_height]),
        })
    })
}

/// # Safety
/// `recorder` is a live recorder.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_stop_timelapse(recorder: *mut Recorder) -> i32 {
    // SAFETY: the caller's contract.
    call(|| unsafe { shared(recorder) }?.stop_timelapse())
}

/// # Safety
/// `out` is null or a `WipperTimelapseStatus` whose `struct_size` is set.
unsafe fn tell_timelapse(
    out: *mut WipperTimelapseStatus,
    status: impl FnOnce() -> TimelapseStatus,
) -> crate::Result<()> {
    // SAFETY: the caller's contract.
    let out = unsafe {
        sized(
            out,
            "the status is null",
            "WipperTimelapseStatus.struct_size is too small",
        )?;
        &mut *out
    };
    let status = status();
    out.state = match status.state {
        TimelapseState::Off => WIPPER_TIMELAPSE_OFF,
        TimelapseState::Starting => WIPPER_TIMELAPSE_STARTING,
        TimelapseState::Recording => WIPPER_TIMELAPSE_RECORDING,
        TimelapseState::Hidden => WIPPER_TIMELAPSE_HIDDEN,
        TimelapseState::Still => WIPPER_TIMELAPSE_STILL,
        TimelapseState::Away => WIPPER_TIMELAPSE_AWAY,
        TimelapseState::NoSpace => WIPPER_TIMELAPSE_NO_SPACE,
        TimelapseState::Other => WIPPER_TIMELAPSE_OTHER,
        TimelapseState::Problem => WIPPER_TIMELAPSE_PROBLEM,
    };
    out.seconds = status.seconds;
    out.bytes = status.bytes;
    copy_text(&mut out.id, &status.id);
    copy_text(&mut out.file, &status.file);
    copy_text(&mut out.error, &status.error);
    Ok(())
}

/// # Safety
/// `recorder` is a live recorder; `out` points to a writable `WipperTimelapseStatus` whose
/// `struct_size` is set.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_recorder_timelapse_status(
    recorder: *mut Recorder,
    out: *mut WipperTimelapseStatus,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let recorder = unsafe { shared(recorder) }?;
        // SAFETY: the caller's contract.
        unsafe { tell_timelapse(out, || recorder.timelapse_status()) }
    })
}

/// # Safety
/// `host` is a live host; `out` as for `wipper_recorder_timelapse_status`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_host_timelapse_status(
    host: *mut Host,
    out: *mut WipperTimelapseStatus,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let host = unsafe { shared(host) }?;
        // SAFETY: the caller's contract.
        unsafe { tell_timelapse(out, || host.timelapse_status()) }
    })
}

#[repr(C)]
pub struct WipperTimelapseInfo {
    pub id: [c_char; ID_BYTES],
    pub name: [c_char; NAME_BYTES],
    pub segments: u32,
    pub missing: u32,
    pub has_fast: i32,
    pub has_full: i32,
    pub length_ms: u64,
    pub recorded_ms: u64,
    pub idle_ms: u64,
    pub bytes: u64,
    pub last_ms: u64,
}

/// Runs `f`, writes up to `max` of its items to `out` and returns how many there are.
/// # Safety
/// `out` is null or has room for `max` entries.
unsafe fn fill<T, C>(
    out: *mut C,
    max: u32,
    f: impl FnOnce() -> crate::Result<Vec<T>>,
    write: impl Fn(&T, &mut C),
) -> i32 {
    number(|| {
        let items = f()?;
        if !out.is_null() {
            for (index, item) in items.iter().take(max as usize).enumerate() {
                // SAFETY: the caller's contract.
                write(item, unsafe { &mut *out.add(index) });
            }
        }
        Ok(i32::try_from(items.len()).unwrap_or(i32::MAX))
    })
}

/// # Safety
/// `dir` is null or a string; `out` is null or has room for `max` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_timelapses(
    dir: *const c_char,
    out: *mut WipperTimelapseInfo,
    max: u32,
) -> i32 {
    // SAFETY: the caller's contract.
    unsafe {
        fill(
            out,
            max,
            || timelapse::list(path(dir)?.as_deref()),
            |info: &timelapse::Info, to| {
                copy_text(&mut to.id, &info.id);
                copy_text(&mut to.name, &info.name);
                (to.segments, to.missing) = (info.segments, info.missing);
                (to.has_fast, to.has_full) = (i32::from(info.has_fast), i32::from(info.has_full));
                (to.length_ms, to.recorded_ms) = (info.length_ms, info.recorded_ms);
                (to.idle_ms, to.bytes, to.last_ms) = (info.idle_ms, info.bytes, info.last_ms);
            },
        )
    }
}

pub const WIPPER_TROUBLE_MISSING: i32 = 1;
pub const WIPPER_TROUBLE_CHANGED: i32 = 2;
pub const WIPPER_TROUBLE_RECORD: i32 = 3;

#[repr(C)]
pub struct WipperTrouble {
    /// `WIPPER_TROUBLE_*`.
    pub kind: i32,
    pub file: [c_char; NAME_BYTES],
}

/// # Safety
/// `id` is a string, `dir` null or a string; `out` is null or has room for `max` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_timelapse_check(
    id: *const c_char,
    dir: *const c_char,
    out: *mut WipperTrouble,
    max: u32,
) -> i32 {
    // SAFETY: the caller's contract.
    unsafe {
        fill(
            out,
            max,
            || timelapse::check(text(id)?.unwrap_or_default(), path(dir)?.as_deref()),
            |trouble: &Trouble, to| {
                let (kind, file) = match trouble {
                    Trouble::Missing(file) => (WIPPER_TROUBLE_MISSING, file),
                    Trouble::Changed(file) => (WIPPER_TROUBLE_CHANGED, file),
                    Trouble::Chain(file) => (WIPPER_TROUBLE_RECORD, file),
                };
                to.kind = kind;
                copy_text(&mut to.file, file);
            },
        )
    }
}

pub const WIPPER_CARDS_NONE: i32 = 0;
pub const WIPPER_CARDS_DAYS: i32 = 1;
pub const WIPPER_CARDS_STOPS: i32 = 2;

pub const WIPPER_EXPORT_STANDARD: i32 = 0;
pub const WIPPER_EXPORT_HIGH: i32 = 1;
pub const WIPPER_EXPORT_SMALL: i32 = 2;

/// `WipperExportOptions`: 0 and a null string (but for `id`) are the defaults.
#[repr(C)]
pub struct WipperExportOptions {
    /// `sizeof(WipperExportOptions)`.
    pub struct_size: u32,
    pub speed: u32,
    pub id: *const c_char,
    pub dir: *const c_char,
    pub file: *const c_char,
    pub engine: *const c_char,
    /// `WIPPER_EXPORT_*`.
    pub quality: i32,
    pub silent: i32,
    pub skip_idle: i32,
    /// `WIPPER_CARDS_*`, and their words.
    pub cards: i32,
    pub card_text: *const c_char,
    pub card_text2: *const c_char,
}

pub const WIPPER_EXPORT_RUNNING: i32 = 0;
pub const WIPPER_EXPORT_DONE: i32 = 1;
pub const WIPPER_EXPORT_FAILED: i32 = 2;
pub const WIPPER_EXPORT_CANCELLED: i32 = 3;

#[repr(C)]
pub struct WipperExportStatus {
    /// `sizeof(WipperExportStatus)`, set by the caller.
    pub struct_size: u32,
    pub state: i32,
    pub progress: f32,
    pub file: [c_char; FILE_BYTES],
    pub error: [c_char; ERROR_BYTES],
}

/// # Safety
/// `options` points to a `WipperExportOptions` whose strings live for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_timelapse_export(
    options: *const WipperExportOptions,
) -> *mut Export {
    make(|| {
        // SAFETY: the caller's contract.
        let o = unsafe {
            sized(
                options,
                "the options are null",
                "WipperExportOptions.struct_size is too small",
            )?;
            &*options
        };
        let words = |s: *const c_char, default: &str| {
            // SAFETY: the caller's contract.
            unsafe { text(s) }.map(|s| s.unwrap_or(default).to_string())
        };
        // SAFETY: the caller's contract.
        let (dir, file, engine) = unsafe { (path(o.dir)?, path(o.file)?, path(o.engine)?) };
        timelapse::export(&ExportOptions {
            id: words(o.id, "")?,
            dir,
            speed: o.speed,
            quality: match o.quality {
                WIPPER_EXPORT_STANDARD => ExportQuality::Standard,
                WIPPER_EXPORT_HIGH => ExportQuality::High,
                WIPPER_EXPORT_SMALL => ExportQuality::Small,
                _ => return Err(invalid("unknown export quality")),
            },
            silent: o.silent != 0,
            skip_idle: o.skip_idle != 0,
            cards: match o.cards {
                WIPPER_CARDS_NONE => None,
                WIPPER_CARDS_DAYS => Some(Cards::Days(words(
                    o.card_text,
                    "Day {n} ({date} / {zone})",
                )?)),
                WIPPER_CARDS_STOPS => Some(Cards::Stops([
                    words(o.card_text, "Stopped")?,
                    words(o.card_text2, "Went on")?,
                ])),
                _ => return Err(invalid("unknown cards")),
            },
            file,
            engine,
        })
    })
}

/// # Safety
/// `export` is a live export; `out` points to a writable `WipperExportStatus` whose `struct_size`
/// is set.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_export_status(
    export: *mut Export,
    out: *mut WipperExportStatus,
) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        let export = unsafe { shared(export) }?;
        // SAFETY: the caller's contract.
        let out = unsafe {
            sized(
                out,
                "the status is null",
                "WipperExportStatus.struct_size is too small",
            )?;
            &mut *out
        };
        let status = export.status();
        out.state = match status.state {
            ExportState::Running => WIPPER_EXPORT_RUNNING,
            ExportState::Done => WIPPER_EXPORT_DONE,
            ExportState::Failed => WIPPER_EXPORT_FAILED,
            ExportState::Cancelled => WIPPER_EXPORT_CANCELLED,
        };
        out.progress = status.progress;
        copy_text(&mut out.file, &status.file);
        copy_text(&mut out.error, &status.error);
        Ok(())
    })
}

/// # Safety
/// `export` is a live export.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_export_cancel(export: *mut Export) -> i32 {
    call(|| {
        // SAFETY: the caller's contract.
        unsafe { shared(export) }?.cancel()
    })
}

/// Frees the handle; an export that still runs goes on.
/// # Safety
/// `export` is null or a live export, used by no other thread now or later.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wipper_export_free(export: *mut Export) {
    // SAFETY: the caller's contract.
    unsafe { free(export) };
}
