//! Records the main monitor and the computer's sound for ten seconds. `wipper-engine` of the SDK's
//! release package goes beside the built example (`target/debug/examples`), or `WIPPER_ENGINE` names it;
//! an installed Wipper will do too.

use std::thread::sleep;
use std::time::Duration;
use wipper_sdk::{AudioSource, Recorder, RecorderState, Status, Target};

/// Waits while the recorder is in `state`, up to 30 seconds.
fn while_in(recorder: &Recorder, state: RecorderState) -> Status {
    let mut status = recorder.status();
    for _ in 0..300 {
        if status.state != state {
            break;
        }
        sleep(Duration::from_millis(100));
        status = recorder.status();
    }
    status
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let recorder = Recorder::new("Wipper SDK example")?;
    recorder.set_target(Target::Monitor(0));
    recorder.set_audio_source(AudioSource::System);
    recorder.start()?;
    let status = while_in(&recorder, RecorderState::Starting);
    if status.state != RecorderState::Recording {
        return Err(format!("cannot record: {}", status.error).into());
    }
    println!("recording");
    sleep(Duration::from_secs(10));
    recorder.stop()?;
    while_in(&recorder, RecorderState::Recording);
    let status = while_in(&recorder, RecorderState::Saving);
    if !status.error.is_empty() {
        return Err(format!("not saved: {}", status.error).into());
    }
    println!("saved {}", status.file);
    Ok(())
}
