use super::*;
use std::time::{Duration, Instant};

#[test]
fn quality_changes_only_what_it_sets() {
    let (mut video, mut audio) = (
        wipper_protocol::request::Video::default(),
        wipper_protocol::request::Audio::default(),
    );
    let (keep_video, keep_audio) = (video.clone(), audio.clone());
    Quality {
        fps: Some(60),
        container: Some("mkv".into()),
        audio_kbps: Some(320),
        cursor: Some(false),
        ..Quality::default()
    }
    .apply(&mut video, &mut audio);
    assert_eq!(
        (
            video.fps,
            video.container.as_str(),
            video.cursor,
            audio.kbps
        ),
        (60, "mkv", false, 320)
    );
    assert_eq!(
        (video.max_width, video.codec.as_str(), audio.codec.as_str()),
        (
            keep_video.max_width,
            keep_video.codec.as_str(),
            keep_audio.codec.as_str()
        )
    );
}

#[test]
fn a_recorder_needs_a_name_and_its_sound() {
    assert_eq!(
        Recorder::new(" ").err().map(|e| e.kind),
        Some(ErrorKind::InvalidArgument)
    );
    let recorder = Recorder::new("SDK test").unwrap();
    let error = recorder.start().unwrap_err();
    assert_eq!(error.kind, ErrorKind::InvalidArgument, "{error}");
    assert_eq!(recorder.stop().unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(recorder.status().state, RecorderState::Idle);
}

#[test]
fn sound_goes_from_a_sender_to_a_receiver() {
    let recorder = Recorder::new("SDK sound test").unwrap();
    let mut sender = recorder.audio_sender(48_000.0, 2).unwrap();
    assert_eq!(
        recorder.audio_sender(48_000.0, 2).err().map(|e| e.kind),
        Some(ErrorKind::Busy),
        "one sender per recorder"
    );
    assert!(recorder.audio_sender(48_000.0, MAX_CHANNELS + 1).is_err());
    let listed = receiver::instances();
    assert!(listed.iter().any(|i| i.key == recorder.key()
        && i.name == "SDK sound test"
        && i.pid == std::process::id()));

    let mut receiver = receiver::Receiver::open(recorder.key()).unwrap();
    let (left, right) = ([0.25f32; 64], [-0.5f32; 64]);
    assert!(!sender.write(&[&left]), "one channel short");
    assert!(sender.write(&[&left, &right]));
    let until = Instant::now() + Duration::from_secs(2);
    let block = loop {
        if let Some(block) = receiver.read().unwrap() {
            break (
                block.channels,
                block.frames,
                block.position,
                block.channel(0).unwrap().to_vec(),
                block.channel(1).unwrap().to_vec(),
            );
        }
        assert!(Instant::now() < until, "no block arrived");
        receiver.wait(Duration::from_millis(50));
    };
    assert_eq!(
        block,
        (2, 64, 64, left.to_vec(), right.to_vec()),
        "the skipped block still counts in the position"
    );
    drop(sender);
    assert!(
        !receiver::instances()
            .iter()
            .any(|i| i.key == recorder.key()),
        "gone from the catalog"
    );
}

#[test]
fn c_strings_are_cut_at_a_character() {
    let mut buffer = [1 as std::ffi::c_char; 5];
    ffi::copy_text(&mut buffer, "abあ");
    assert_eq!(
        buffer.map(|c| c as u8),
        [b'a', b'b', 0, 1, 1],
        "あ needs 3 bytes; 2 are left"
    );
    ffi::copy_text(&mut buffer, "ab");
    assert_eq!(
        buffer[..3].iter().map(|c| *c as u8).collect::<Vec<_>>(),
        b"ab\0"
    );
}
