# Wipper SDK

[日本語](README.md)

Record with [Wipper](https://audio.ztraqto.com/p/wipper) from your own program: its window, its sound,
and timelapses of the work in it. There is a Rust API (the crate `wipper-sdk`) and a plain C API
(`include/wipper_sdk.h`) for C, C++ and any language that calls C.

| | |
| --- | --- |
| Version | 1.1.2, for Wipper 1.1.2; also works with 1.1.0 |
| Windows | 10 / 11, x64: `wipper_sdk.dll`, `wipper_sdk.dll.lib` |
| macOS | 13 or newer, Apple silicon and Intel: `libwipper_sdk.dylib` |
| Licence | MIT; third-party parts in `THIRD-PARTY-NOTICES.txt` |

**For C, download** the libraries from [Releases](https://github.com/Ztraqto/Wipper-SDK/releases). For Rust, see
[Rust](#rust). This repository holds the source of the SDK; Wipper itself and its Engine are not in it.

**Wipper has to be installed** on the user's computer. The SDK starts Wipper's Engine as a background process, and
the Engine captures and encodes. Everything stays on the computer; the SDK uses no network.

> The macOS library is built and checked on Windows. It has not been run on a Mac yet. It is signed ad hoc and not
> notarized: sign it with your program. The Windows library is not signed.

## What it does

| Part | C functions |
| --- | --- |
| Record the program (its window, a monitor, a region; its sound or the computer's) | `wipper_recorder_*`, `wipper_audio_sender_*` |
| A timelapse of the work in the program, over many sessions | `wipper_recorder_start_timelapse`, `..._stop_timelapse`, `..._timelapse_status` |
| All timelapses: list, check, export as one video | `wipper_timelapses`, `wipper_timelapse_check`, `wipper_timelapse_export`, `wipper_export_*` |
| Receive the sound of Wipper instances | `wipper_instances`, `wipper_receiver_*` |
| A DAW that operates the Wipper plugins in it | `wipper_host_*` |
| Start the Engine early | `wipper_engine_start`, `wipper_engine_running` |

## Recording

```c
WipperRecorder* recorder = wipper_recorder_new("My App");
wipper_recorder_set_target(recorder, WIPPER_TARGET_OWN_WINDOW, 0, 0, NULL); /* the default */
wipper_recorder_set_audio_source(recorder, WIPPER_AUDIO_SYSTEM);            /* or send your own sound */

wipper_recorder_start(recorder, NULL);   /* returns at once */
WipperStatus status = {sizeof status};
wipper_recorder_status(recorder, &status); /* STARTING, then RECORDING; status.error says what is wrong */

wipper_recorder_stop(recorder);          /* status.file is the video, once saved */
wipper_recorder_free(recorder);
```

- A call returns `WIPPER_OK` or a negative `WIPPER_ERROR_*`; `wipper_last_error()` says why.
- Start, stop, pause and resume are asynchronous: ask `wipper_recorder_status` for what came of them. One operation at
  a time per recorder, and one recording at a time on the computer.
- What `WipperQuality` and the output folder leave at 0 or NULL is as the user set it in Wipper. The SDK does not
  change the user's settings.
- To record the program's own sound, make a `wipper_audio_sender_new` and call `wipper_audio_sender_write` from the
  audio thread: it neither blocks nor allocates. No other call is for the audio thread.
- On macOS the system asks the user to allow screen recording for your program.

[examples/record.c](examples/record.c) is a whole program.

## Timelapses

```c
WipperTimelapse lapse = {sizeof lapse};
lapse.id = "5f0c1f0e-6f7e-4b1c-9f59-3a1f0f0c2b7d"; /* keep it with the document */
lapse.name = "My Song";
lapse.mode = WIPPER_TIMELAPSE_FAST;                /* or _FULL, with sound */
wipper_recorder_start_timelapse(recorder, &lapse);

WipperExportOptions options = {sizeof options};
options.id = lapse.id;
WipperExport* video = wipper_timelapse_export(&options);
WipperExportStatus made = {sizeof made};
wipper_export_status(video, &made); /* every second or so: made.state, made.progress, made.file */
```

- The same `id` in a later session goes on with the same timelapse. An export makes one video of all of it, also while
  it is being recorded.
- It is recorded only while the program, or one it started, is in front. A fast one also waits while nothing changes.
- One timelapse is recorded at a time on the computer, the first asked for. The others wait
  (`WIPPER_TIMELAPSE_OTHER`).
- It can run beside a normal recording.

## Rust

```toml
[dependencies]
wipper-sdk = { git = "https://github.com/Ztraqto/Wipper-SDK", tag = "v1.1.2" }
```

```rust
use wipper_sdk::{AudioSource, Recorder, timelapse::Timelapse};

let recorder = Recorder::new("My App")?;
recorder.set_audio_source(AudioSource::System);
recorder.start()?;                 // returns at once
let status = recorder.status();    // state, file, error
recorder.stop()?;                  // status.file is the video, once saved

recorder.start_timelapse(&Timelapse { id: "my-song-1".into(), ..Default::default() })?;
```

- Everything of the C API is there: `Recorder`, `AudioSender`, `timelapse`, `receiver`, `Host`, `engine`. The
  documentation is in the source: `cargo doc --open -p wipper-sdk`.
- Rust 1.99 or newer. The crate is not on crates.io. It uses the public
  [Ferritron](https://github.com/Ztraqto/Ferritron) (Apache-2.0) for its shared memory.
- `crates/wipper-protocol` is what the SDK and Wipper agree on. It changes with Wipper: use `wipper-sdk`, not it.
- [examples/record.rs](examples/record.rs) is a whole program: `cargo run --example record`.

## DAWs

After `wipper_host_register`, the Wipper plugins in the DAW record the window the DAW named, and `wipper_host_send`
operates them. The timelapse actions (`WIPPER_ACTION_TIMELAPSE_*`) need Wipper **1.1.2 or newer**: an older one ignores
them.

## Building a C program

Windows (MSVC). Put `wipper_sdk.dll` next to your program; it needs no Visual C++ redistributable.

```bat
cl /utf-8 /I include examples\record.c lib\wipper_sdk.dll.lib
```

macOS. Put the library into the program's `Contents/Frameworks`:

```sh
clang -I include examples/record.c lib/libwipper_sdk.dylib -Wl,-rpath,@executable_path/../Frameworks -o record
```

To try the example outside a bundle, use `-Wl,-rpath,@executable_path/lib` instead.

To build the library itself: `cargo rustc --release --lib --crate-type cdylib`.
