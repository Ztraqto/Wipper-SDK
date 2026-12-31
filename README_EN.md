# Wipper SDK

[日本語](README.md)

Record with [Wipper](https://audio.ztraqto.com/p/wipper) from your own program: its window, its sound,
and timelapses of the work in it. There is a Rust API (the crate `wipper-sdk`) and a plain C API
(`include/wipper_sdk.h`) for C, C++ and any language that calls C.

| | |
| --- | --- |
| Version | 1.1.3, with the Engine 1.1.3 |
| Windows | 10 / 11, x64: `wipper_sdk.dll`, `wipper_sdk.dll.lib`, `wipper-engine.exe` |
| macOS | 13 or newer, Apple silicon and Intel: `libwipper_sdk.dylib`, `wipper-engine` |
| Licence | The source code: MIT ([LICENSE](LICENSE)). The built files in `lib`: the [terms of use](TERMS.md#terms-of-use-of-the-wipper-sdk), free to redistribute |

**Download** the library and the Engine from [Releases](https://github.com/Ztraqto/Wipper-SDK/releases). Programs in
Rust take the Engine from there too ([Rust](#rust)). This repository holds the source of the SDK, not the Engine's
executable file, nor the source of Wipper or its Engine.

Wipper's Engine captures and encodes; the SDK starts it as a background process. **Ship the Engine with your program:
the user need not install Wipper** ([What to ship](#what-to-ship-with-your-program)). Everything stays on the computer;
the SDK uses no network.

> The files for macOS are built and checked on Windows. They have not been run on a Mac yet. They are signed ad hoc and
> not notarized. The files for Windows are not signed.

## What it does

| Part | C functions |
| --- | --- |
| Record the program (its window, a monitor, a region; its sound, the computer's or none) | `wipper_recorder_*`, `wipper_audio_sender_*` |
| A timelapse of the work in the program, over many sessions | `wipper_recorder_start_timelapse`, `..._stop_timelapse`, `..._timelapse_status` |
| All timelapses: list, check, export as one video | `wipper_timelapses`, `wipper_timelapse_check`, `wipper_timelapse_export`, `wipper_export_*` |
| Receive Wipper's sound (from a Wipper plugin, or another program that records with the SDK) | `wipper_instances`, `wipper_receiver_*` |
| A DAW that operates the Wipper plugins in it (Wipper has to be installed) | `wipper_host_*` |
| Start the Engine early | `wipper_engine_start`, `wipper_engine_running` |

## What to ship with your program

These files of the downloaded zip go into your program:

| File | Where |
| --- | --- |
| The SDK's library from `lib` (`wipper_sdk.dll` / `libwipper_sdk.dylib`); not for Rust | Beside the program / `Contents/Frameworks` |
| The Engine from `lib` (`wipper-engine.exe` / `wipper-engine`) | Beside the SDK's library or the program |
| `THIRD-PARTY-NOTICES.txt`, `ENGINE-THIRD-PARTY-NOTICES.txt` (for Rust also `LICENSE`) | With your program's licences |

```text
Windows                          macOS
My App\                          My App.app/Contents/
  My App.exe                       MacOS/My App
  wipper_sdk.dll                   Helpers/wipper-engine
  wipper-engine.exe                Frameworks/libwipper_sdk.dylib
```

**State the version of the Wipper SDK in your program where its users can find it** (a condition of the
[terms of use](TERMS.md#terms-of-use-of-the-wipper-sdk)). One place is enough: an about screen, the manual, the product
page.

```text
This product uses Wipper SDK 1.1.3.
```

- The Engine is looked for beside the SDK's library, then beside the program. In a macOS bundle it may be in `MacOS`,
  `Helpers` or `Frameworks` of `Contents`. The current folder and `PATH` are not searched.
- **When the user has Wipper installed**, the newer of your program's Engine and the installed one is started: your
  program's when they are the same version, or when the installed one needs a Visual C++ runtime that the computer lacks.
  One recording Engine runs at a time, for all programs and Wipper together (the timelapses' Engine is a process of its
  own, also one). One that already runs is used, whatever its version.
- **Windows**: both files have the C runtime built in and need no Visual C++ redistributable. The Engine is built from
  the source of Wipper 1.1.3, with the runtime included. The N editions of Windows need the Media Feature Pack.
- **Windows**: neither file is signed. You may sign them with your program.
- **macOS**: sign the Engine and the SDK's library with your program's Developer ID (with the hardened runtime), then
  sign and notarize the whole program. The Engine has to be executable (`chmod +x`).
- **Screen recording on macOS**: the system asks the user to allow it for the program that started the Engine, not for
  the Engine. The program may have to be restarted afterwards. To record a microphone too, put
  `NSMicrophoneUsageDescription` into the program's `Info.plist`, and sign the program and the Engine with
  `com.apple.security.device.audio-input`.

## Updating the Engine

The SDK starts the newest Engine: your program's or the installed Wipper's. So users can update the Engine without a new
version of your program, in one of two ways:

- **Install or update Wipper** (Windows, macOS): the newer Engine is used from its next start on.
- **Replace the program's Engine** (Windows):
  1. Quit every program that uses the Engine (a DAW with Wipper too) and wait a few seconds. Task Manager should no longer
     show `wipper-engine.exe`.
  2. Copy `wipper-engine.exe` from `lib` of a newer zip in [Releases](https://github.com/Ztraqto/Wipper-SDK/releases)
     over the file of the same name in the program's folder. In `Program Files` this needs administrator rights.

On macOS, replacing a file inside a signed `.app` breaks its signature. Install Wipper there, or have the developer update
the program.

For developers: naming the Engine's place with `wipper_recorder_set_engine_path` and the like, or in the environment
variable `WIPPER_ENGINE`, switches the choice of the newest off. Leave both unset in what you ship.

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
  change the user's settings. Only the mouse pointer (`cursor`) is off at 0: give -1 to keep the user's setting.
- `keyframe_seconds` of `WipperQuality` is the longest from one key frame to the next, in seconds, and `constant_rate`
  (`WIPPER_CONSTANT_RATE_ON` / `WIPPER_CONSTANT_RATE_OFF`) sets a constant frame rate (since SDK 1.1.3). A program built
  with an earlier header works with the new library without being built again.
- To record the program's own sound, make a `wipper_audio_sender_new` and call `wipper_audio_sender_write` from the
  audio thread: it neither blocks nor allocates. No other call is for the audio thread.
- To record the picture alone, set the audio source to `WIPPER_AUDIO_NONE` (since SDK 1.1.3). The video has no sound
  track, the user's microphone is not recorded either, and no silence has to be sent. It needs an Engine of 1.1.3 or
  newer: when an older one is already running, the recording does not start and `status.error` says why.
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
wipper-sdk = { git = "https://github.com/Ztraqto/Wipper-SDK", tag = "v1.1.3" }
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
- The Engine is in `lib` of the zips in [Releases](https://github.com/Ztraqto/Wipper-SDK/releases). Put it beside the
  built program (`target/debug`). While developing, the environment variable `WIPPER_ENGINE` can name it instead.
- Rust 1.99 or newer. The crate is not on crates.io. It uses the public
  [Ferritron](https://github.com/Ztraqto/Ferritron) (Apache-2.0) for its shared memory.
- `crates/wipper-protocol` is what the SDK and Wipper agree on. It changes with Wipper: use `wipper-sdk`, not it.
- [examples/record.rs](examples/record.rs) is a whole program: `cargo run --example record` (the Engine goes into
  `target/debug/examples`).

## DAWs

Only this part needs the Wipper plugin on the user's computer. After `wipper_host_register`, the Wipper plugins in the
DAW record the window the DAW named, and `wipper_host_send` operates them. The timelapse actions
(`WIPPER_ACTION_TIMELAPSE_*`) need Wipper **1.1.2 or newer**: an older one ignores them.

## Building a C program

Windows (MSVC). Put `wipper_sdk.dll` and `wipper-engine.exe` from `lib` beside the built program.

```bat
cl /utf-8 /I include examples\record.c lib\wipper_sdk.dll.lib
```

macOS. Put the library into the program's `Contents/Frameworks` and the Engine into `Contents/Helpers`:

```sh
clang -I include examples/record.c lib/libwipper_sdk.dylib -Wl,-rpath,@executable_path/../Frameworks -o record
```

To try the example outside a bundle, use `-Wl,-rpath,@executable_path/lib` instead
(`lib` has both files).

To build the library itself: `cargo rustc --release --lib --crate-type cdylib`.
