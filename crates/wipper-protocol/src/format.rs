//! The file formats Wipper records (0.3.0): which containers there are, and which video and sound
//! codecs each one holds. The editor offers only what fits the container chosen, and the Engine
//! puts right a request that does not fit (a settings file edited by hand) with [`fix`].
//!
//! | container | video            | sound                   |
//! |-----------|------------------|-------------------------|
//! | MP4       | H.264, HEVC, AV1 | AAC, Opus, FLAC         |
//! | MOV       | H.264, HEVC      | AAC, PCM (24 / 32f)     |
//! | MKV       | H.264, HEVC, AV1 | AAC, Opus, FLAC, PCM (24 / 32f) |
//! | WebM      | AV1              | Opus                    |
//! | GIF       | (GIF)            | (none)                  |
//!
//! PCM is not offered in MP4: Windows' own players do not read PCM in MP4 (`ipcm`), and a file
//! that plays as noise is what the FLAC bug of 0.2.1 was. FLAC and Opus are not offered in MOV
//! (QuickTime does not read them).

use crate::request::{Audio, Layer, Request, Target, Video};

/// FFmpeg writes its own file, and diagnostic WAV captures ignore the video settings.
pub fn gif_output(video: &Video, audio: &Audio, encoder: &str) -> bool {
    video.container == "gif" && audio.codec != "wav" && encoder != "ffmpeg"
}

/// `Audio::source` of a recording of the picture alone (since 1.1.3): the file has no sound track.
/// An Engine before 1.1.3 takes it for "plugin".
pub const NO_SOUND: &str = "none";

/// Whether the picture alone is recorded, whatever the other sound settings say.
pub fn no_sound(audio: &Audio) -> bool {
    audio.source == NO_SOUND
}

/// The SDK supplies H.264 regardless of the selected native codec.
pub fn sdk_incompatible(video: &Video, audio: &Audio, encoder: &str) -> bool {
    encoder.starts_with("sdk:")
        && audio.codec != "wav"
        && video.container != "gif"
        && (video.codec != "h264" || !video_codecs(&video.container).contains(&"h264"))
}

/// Validate the selected encoder and its input routes before reserving a recording.
pub fn check_picture(request: &Request) -> Result<(), &'static str> {
    if no_sound(&request.audio) {
        if request.audio.codec == "wav" {
            return Err(
                "A WAV file holds only sound, and no sound is chosen. Choose a sound source or another format.",
            );
        }
        if !has_picture(&request.layers, &request.target) {
            return Err("There is nothing to record: no picture and no sound are chosen.");
        }
    }
    if sdk_incompatible(&request.video, &request.audio, &request.encoder)
        && has_picture(&request.layers, &request.target)
    {
        return Err(
            "SDK encoders output H.264. Choose H.264 with MP4, MOV or MKV, or change encoder.",
        );
    }
    if gif_output(&request.video, &request.audio, &request.encoder)
        && !has_picture(&request.layers, &request.target)
    {
        return Err("GIF needs a visible video source. Show a source or choose another format.");
    }
    Ok(())
}

/// What an FFmpeg recording does differently from the request's sound settings, for the log.
/// FFmpeg writes one track (every routed source goes to it) and is not normalized, as in 0.3.x
/// (README); refusing such a recording stopped settings that recorded before.
pub fn ffmpeg_audio_note(request: &Request) -> Option<&'static str> {
    if request.encoder != "ffmpeg" || request.audio.codec == "wav" || no_sound(&request.audio) {
        return None;
    }
    let audio = &request.audio;
    let off_track_1 = |mask: u8| mask != 0 && mask & 1 == 0;
    let window_off_track_1 = request.layers.iter().any(|layer| {
        layer.visible
            && matches!(layer.target, Target::Window { .. })
            && off_track_1(layer.audio_tracks)
    });
    let routes = audio.tracks != 1
        || off_track_1(audio.daw_tracks)
        || (audio.mic && off_track_1(audio.mic_tracks))
        || window_off_track_1;
    match (routes, normalize_on(audio.normalize_lufs)) {
        (true, true) => {
            Some("FFmpeg writes one audio track with every source and does not normalize")
        }
        (true, false) => Some("FFmpeg writes one audio track with every source"),
        (false, true) => Some("FFmpeg does not normalize"),
        (false, false) => None,
    }
}

/// An empty profile has no picture. Older requests may supply a single fallback target.
pub fn has_picture(layers: &[Layer], fallback: &Target) -> bool {
    let picture = |target: &Target| !matches!(target, Target::None | Target::Cursor);
    if layers.is_empty() {
        return picture(fallback);
    }
    layers
        .iter()
        .any(|layer| layer.visible && picture(&layer.target))
}

/// The containers, in the order the editor lists them.
pub const CONTAINERS: [&str; 5] = ["mp4", "mov", "mkv", "webm", "gif"];
/// The video codecs.
pub const VIDEO_CODECS: [&str; 3] = ["h264", "hevc", "av1"];
/// The sound codecs a container may hold (with the bitrates the editor lists for each).
/// "pcm" is 24-bit integer, "pcm_f32" 32-bit float.
pub const AUDIO_CODECS: [&str; 5] = ["aac", "opus", "flac", "pcm", "pcm_f32"];

/// The sound codecs that give back exactly what was written.
pub fn lossless(codec: &str) -> bool {
    matches!(codec, "wav" | "flac" | "pcm" | "pcm_f32")
}

/// The most sound tracks a file has (as OBS: track 1 to 6 there, 8 here).
pub const MAX_TRACKS: u32 = 8;

/// The sound tracks a request's file has: 1 ..= [`MAX_TRACKS`] (1 for a GIF, which has none, and
/// for the sound alone into a WAV file).
pub fn track_count(audio: &Audio, container: &str) -> u32 {
    if audio.codec == "wav" || container == "gif" {
        1
    } else {
        audio.tracks.clamp(1, MAX_TRACKS)
    }
}

/// The tracks a source's mask puts it on, among the file's `count` tracks (0-based).
pub fn tracks_of(mask: u8, count: u32) -> impl Iterator<Item = usize> {
    (0..count.min(MAX_TRACKS) as usize).filter(move |t| mask & (1 << t) != 0)
}

/// The peak guard's ceiling (linear): 0 dBFS. The owner's rule (0.3.0): the limiter or the
/// clipper acts only when the sound goes over 0 dB, so a mix under it is recorded exactly.
pub const GUARD_CEILING: f32 = 1.0;

/// The sample rates the user can choose: 0 = automatic.
pub const SAMPLE_RATES: [u32; 3] = [0, 44_100, 48_000];

/// The Opus encoder accepts only 48 kHz stereo.
pub const OPUS_RATE: u32 = 48_000;

/// The normalization "up to the peak" (0.3.0, the user's request): the sound is raised until its
/// highest (true) peak reaches the ceiling ([`ceiling`]: -0.01 dBFS for FLAC / PCM / WAV).
/// Stored in `Audio::normalize_lufs` as this value (no LUFS target is positive).
pub const NORMALIZE_PEAK: f32 = 1.0;

/// The normalization's choices: 0 = off, [`NORMALIZE_PEAK`], or a loudness target (LUFS):
/// streaming services (-14), Apple Music / podcasts (-16), broadcast (EBU R 128, -23).
pub const NORMALIZE_TARGETS: [f32; 5] = [0.0, NORMALIZE_PEAK, -14.0, -16.0, -23.0];

/// Whether `normalize_lufs` asks for a normalization.
pub fn normalize_on(normalize_lufs: f32) -> bool {
    normalize_lufs == NORMALIZE_PEAK || normalize_lufs < 0.0
}

/// The most a loudness target raises the sound (dB). A quiet recording (a long silence with a
/// little noise) is not blown up into a loud one: past this, the sound stays quieter than the
/// target.
pub const NORMALIZE_MAX_BOOST_DB: f32 = 12.0;

/// The loudest the normalization up to the peak makes a recording (integrated, LUFS): about as
/// loud as a loud commercial master. A recording whose peaks are close to its average (a hum, a
/// steady tone, noise) would otherwise become a full-scale blast; it stops here instead.
pub const NORMALIZE_MAX_LUFS: f32 = -9.0;

/// The DAW's delay (`Audio::daw_delay_ms`): estimated from the DAW's blocks (one block: with ASIO
/// the host's block is usually the driver's buffer, what the output adds).
pub const DAW_DELAY_AUTO: i32 = -1;
/// The most a delay may be (ms).
pub const DAW_DELAY_MAX_MS: i32 = 1000;
/// The choices the editor lists: off, automatic, then milliseconds (others can be typed).
pub const DAW_DELAYS: [i32; 7] = [0, DAW_DELAY_AUTO, 5, 10, 20, 50, 100];

/// The delay (ns) to take into account for a DAW at `rate` Hz whose longest block so far is
/// `block` frames; 0 when off or not understood.
pub fn daw_delay_ns(setting: i32, rate: f64, block: usize) -> u64 {
    match setting {
        DAW_DELAY_AUTO if rate > 0.0 && rate.is_finite() => {
            (block.min(16_384) as f64 / rate * 1e9) as u64
        }
        ms if ms > 0 => ms.min(DAW_DELAY_MAX_MS) as u64 * 1_000_000,
        _ => 0,
    }
}

/// The most the picture may be moved against the DAW's sound (`Audio::picture_delay_ms`, ms,
/// either way).
pub const PICTURE_DELAY_MAX_MS: i32 = 2000;
/// The choices the editor lists (others can be typed, negative too).
pub const PICTURE_DELAYS: [i32; 5] = [0, 100, 200, 300, 500];

/// How much later (positive) or earlier (negative) the DAW's sound goes in the file than it
/// reached the plugin (ns): the DAW's delay (`daw_delay_ns`, later) less the picture's delay
/// (`Audio::picture_delay_ms`, earlier).
pub fn daw_sound_shift_ns(daw_delay_ns: u64, picture_delay_ms: i32) -> i64 {
    let picture =
        i64::from(picture_delay_ms.clamp(-PICTURE_DELAY_MAX_MS, PICTURE_DELAY_MAX_MS)) * 1_000_000;
    daw_delay_ns as i64 - picture
}

/// The peak guards: "limiter" (default) and "clipper".
pub const PEAK_GUARDS: [&str; 2] = ["limiter", "clipper"];

/// A GIF is at most this many frames a second, and this size (it is made from the recording
/// when it ends).
pub const GIF_MAX_FPS: u32 = 15;

pub fn max_fps(container: &str) -> u32 {
    if container == "gif" { GIF_MAX_FPS } else { 120 }
}
pub const GIF_MAX_WIDTH: u32 = 640;
pub const GIF_MAX_HEIGHT: u32 = 480;

/// The video codecs `container` holds (empty: GIF, which is its own picture format).
pub fn video_codecs(container: &str) -> &'static [&'static str] {
    match container {
        "mov" => &["h264", "hevc"],
        "webm" => &["av1"],
        "gif" => &[],
        _ => &VIDEO_CODECS,
    }
}

/// The sound codecs `container` holds (empty: GIF, which has no sound).
pub fn audio_codecs(container: &str) -> &'static [&'static str] {
    match container {
        "mov" => &["aac", "pcm", "pcm_f32"],
        "mkv" => &AUDIO_CODECS,
        "webm" => &["opus"],
        "gif" => &[],
        _ => &["aac", "opus", "flac"],
    }
}

/// The file name extension of a container.
pub fn extension(container: &str) -> &'static str {
    match container {
        "mov" => "mov",
        "mkv" => "mkv",
        "webm" => "webm",
        "gif" => "gif",
        _ => "mp4",
    }
}

/// Puts right a combination the container cannot hold: an unknown container is MP4, a codec it
/// cannot hold becomes its first one (the sound's bitrate with it). The "wav" sound (the sound
/// alone, a WAV file) is left as it is. Returns whether anything changed.
pub fn fix(video: &mut Video, audio: &mut Audio) -> bool {
    let before = (
        video.container.clone(),
        video.codec.clone(),
        audio.codec.clone(),
        audio.kbps,
        audio.sample_rate,
        video.fps,
    );
    if !CONTAINERS.contains(&video.container.as_str()) {
        video.container = "mp4".into();
    }
    video.fps = video.fps.clamp(1, max_fps(&video.container));
    let vc = video_codecs(&video.container);
    if !vc.is_empty() && !vc.contains(&video.codec.as_str()) {
        video.codec = vc[0].into();
    }
    if video.container == "gif" && !VIDEO_CODECS.contains(&video.codec.as_str()) {
        video.codec = "h264".into();
    }
    let ac = audio_codecs(&video.container);
    if audio.codec != "wav" && !ac.is_empty() && !ac.contains(&audio.codec.as_str()) {
        audio.codec = ac[0].into();
        audio.kbps = default_kbps(&audio.codec);
    }
    if audio.codec == "opus" && video.container != "gif" {
        audio.sample_rate = OPUS_RATE;
    } else if !SAMPLE_RATES.contains(&audio.sample_rate) {
        audio.sample_rate = 0;
    }
    audio.tracks = audio.tracks.clamp(1, MAX_TRACKS);
    if audio.daw_delay_ms != DAW_DELAY_AUTO {
        audio.daw_delay_ms = audio.daw_delay_ms.clamp(0, DAW_DELAY_MAX_MS);
    }
    audio.picture_delay_ms = audio
        .picture_delay_ms
        .clamp(-PICTURE_DELAY_MAX_MS, PICTURE_DELAY_MAX_MS);
    before
        != (
            video.container.clone(),
            video.codec.clone(),
            audio.codec.clone(),
            audio.kbps,
            audio.sample_rate,
            video.fps,
        )
}

/// The bitrate a codec gets when it is chosen for the container (0: lossless).
pub fn default_kbps(codec: &str) -> u32 {
    match codec {
        "aac" => 192,
        "opus" => 256,
        _ => 0,
    }
}

/// Bitrate used by the recording encoder, including imported values absent from the menu.
pub fn recording_kbps(audio: &Audio) -> u32 {
    match audio.codec.as_str() {
        "aac" => [96u32, 128, 160, 192]
            .into_iter()
            .min_by_key(|rate| rate.abs_diff(audio.kbps))
            .expect("non-empty AAC rate table"),
        "opus" => audio.kbps.max(32),
        _ => 0,
    }
}

/// The rate the file's sound is recorded at, for a DAW (or device) at `input` Hz: Opus is 48 kHz;
/// a chosen rate (44.1 or 48 kHz) is used as it is; automatic keeps the DAW's rate for the
/// lossless codecs and takes 44.1 or 48 kHz (the nearest family) for AAC.
pub fn sample_rate(codec: &str, chosen: u32, input: u32) -> u32 {
    if codec == "opus" {
        return OPUS_RATE;
    }
    if SAMPLE_RATES.contains(&chosen) && chosen != 0 {
        return chosen;
    }
    match codec {
        c if lossless(c) && input > 0 => input,
        _ => match input {
            44_100 | 48_000 => input,
            r if r % 44_100 == 0 || r == 22_050 || r == 11_025 => 44_100,
            _ => 48_000,
        },
    }
}

/// The normalization's peak target (dBFS) for `codec` (the peak guard itself is at 0 dBFS,
/// [`GUARD_CEILING`]): lossy codecs (AAC, Opus) at -1 dBFS,
/// because their decoded wave can overshoot the input by a fraction of a dB (EBU R 128 / AES
/// recommend -1 dBTP: closer to 0 would clip in the player); lossless ones (FLAC, PCM, WAV) at
/// -0.01 dBFS (they come back exactly as written; 24 bits resolve it).
pub fn ceiling_db(codec: &str) -> f32 {
    if lossless(codec) { -0.01 } else { -1.0 }
}

/// [`ceiling_db`], linear.
pub fn ceiling(codec: &str) -> f32 {
    10f32.powf(ceiling_db(codec) / 20.0)
}

/// The size of a GIF made from a picture of `w` x `h`, inside the user's largest size and
/// [`GIF_MAX_WIDTH`] x [`GIF_MAX_HEIGHT`], even sizes.
pub fn gif_size(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let (w, h) = (w.max(2), h.max(2));
    let mw = max_w.clamp(2, GIF_MAX_WIDTH);
    let mh = max_h.clamp(2, GIF_MAX_HEIGHT);
    let scale = (f64::from(mw) / f64::from(w))
        .min(f64::from(mh) / f64::from(h))
        .min(1.0);
    let even = |v: f64| ((v.round() as u32) & !1).max(2);
    (even(f64::from(w) * scale), even(f64::from(h) * scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_records_other_routes_and_normalization_with_a_note() {
        let mut request = Request {
            encoder: "ffmpeg".into(),
            ..Request::default()
        };
        assert_eq!(ffmpeg_audio_note(&request), None);
        let routed = Some("FFmpeg writes one audio track with every source");
        request.audio.tracks = 2;
        assert_eq!(
            (check_picture(&request), ffmpeg_audio_note(&request)),
            (Ok(()), routed)
        );
        request.audio.tracks = 1;
        request.audio.daw_tracks = 2;
        assert_eq!(ffmpeg_audio_note(&request), routed);
        request.audio.daw_tracks = 0;
        request.audio.mic = true;
        request.audio.mic_tracks = 4;
        assert_eq!(
            (check_picture(&request), ffmpeg_audio_note(&request)),
            (Ok(()), routed)
        );
        request.audio.mic = false;
        assert_eq!(ffmpeg_audio_note(&request), None);
        request.layers.push(Layer {
            target: Target::Window { hwnd: 1 },
            visible: true,
            audio_tracks: 2,
            ..Default::default()
        });
        assert_eq!(ffmpeg_audio_note(&request), routed);
        request.layers[0].visible = false;
        assert_eq!(ffmpeg_audio_note(&request), None);
        request.audio.normalize_lufs = NORMALIZE_PEAK;
        assert_eq!(
            (check_picture(&request), ffmpeg_audio_note(&request)),
            (Ok(()), Some("FFmpeg does not normalize"))
        );
        request.encoder = "mf".into();
        assert_eq!(ffmpeg_audio_note(&request), None);
        assert_eq!(
            request.audio.mic_tracks, 4,
            "the settings are not rewritten"
        );
    }

    #[test]
    fn sdk_requires_a_container_and_codec_for_h264() {
        let mut request = Request {
            target: Target::Daw,
            encoder: "sdk:test.dll".into(),
            ..Request::default()
        };
        request.video.container = "webm".into();
        request.video.codec = "av1".into();
        assert!(check_picture(&request).is_err());
        request.video.container = "mkv".into();
        assert!(check_picture(&request).is_err());
        request.video.codec = "h264".into();
        assert!(check_picture(&request).is_ok());
    }

    #[test]
    fn gif_needs_an_actual_picture_including_after_target_resolution() {
        let mut request = Request::default();
        request.video.container = "gif".into();
        request.target = Target::None;
        assert!(check_picture(&request).is_err());
        request.target = Target::Daw;
        assert!(check_picture(&request).is_ok());
        request.layers = vec![
            Layer {
                target: Target::Cursor,
                ..Default::default()
            },
            Layer {
                target: Target::Daw,
                visible: false,
                ..Default::default()
            },
        ];
        assert!(check_picture(&request).is_err());
        request.layers[1].visible = true;
        assert!(check_picture(&request).is_ok());
        request.layers[1].target = Target::None;
        assert!(check_picture(&request).is_err());
        request.encoder = "ffmpeg".into();
        assert!(check_picture(&request).is_ok());
    }

    #[test]
    fn no_sound_needs_a_picture_and_a_file_that_holds_one() {
        let mut request = Request {
            target: Target::Daw,
            ..Request::default()
        };
        assert!(!no_sound(&request.audio));
        request.audio.source = NO_SOUND.into();
        for (encoder, container) in [("mf", "mp4"), ("ffmpeg", "mp4"), ("mf", "gif")] {
            request.encoder = encoder.into();
            request.video.container = container.into();
            assert_eq!(check_picture(&request), Ok(()), "{encoder}, {container}");
        }
        request.audio.codec = "wav".into();
        assert!(check_picture(&request).is_err());
        request.audio.codec = "aac".into();
        request.target = Target::None;
        assert!(check_picture(&request).is_err());
        request.layers = vec![Layer {
            target: Target::Daw,
            visible: false,
            ..Default::default()
        }];
        assert!(check_picture(&request).is_err());
        request.layers[0].visible = true;
        assert!(check_picture(&request).is_ok());
        request.encoder = "ffmpeg".into();
        request.audio.tracks = 2;
        assert_eq!(ffmpeg_audio_note(&request), None);
    }

    #[test]
    fn combinations_are_put_right() {
        let (mut v, mut a) = (Video::default(), Audio::default());
        assert!(!fix(&mut v, &mut a), "the defaults fit: MP4, H.264, AAC");
        v.container = "webm".into();
        assert!(fix(&mut v, &mut a));
        assert_eq!(
            (v.codec.as_str(), a.codec.as_str(), a.kbps),
            ("av1", "opus", 256)
        );
        assert_eq!(a.sample_rate, OPUS_RATE);
        a.sample_rate = 44_100;
        assert!(fix(&mut v, &mut a));
        assert_eq!(a.sample_rate, sample_rate("opus", 44_100, 44_100));
        v.container = "mov".into();
        a.codec = "flac".into();
        fix(&mut v, &mut a);
        assert_eq!((v.codec.as_str(), a.codec.as_str()), ("h264", "aac"));
        v.container = "mp4".into();
        a.codec = "pcm".into();
        fix(&mut v, &mut a);
        assert_eq!(a.codec, "aac", "no PCM in MP4");
        v.container = "mov".into();
        a.codec = "pcm_f32".into();
        fix(&mut v, &mut a);
        assert_eq!(a.codec, "pcm_f32", "32-bit float PCM in MOV");
        v.container = "avi".into();
        a.sample_rate = 96_000;
        fix(&mut v, &mut a);
        assert_eq!((v.container.as_str(), a.sample_rate), ("mp4", 0));
        // The sound alone (WAV) stays.
        a.codec = "wav".into();
        fix(&mut v, &mut a);
        assert_eq!(a.codec, "wav");
    }

    #[test]
    fn rates_ceilings_and_gif_sizes() {
        assert_eq!(sample_rate("aac", 0, 96_000), 48_000);
        assert_eq!(sample_rate("aac", 0, 88_200), 44_100);
        assert_eq!(sample_rate("flac", 0, 96_000), 96_000);
        assert_eq!(sample_rate("flac", 44_100, 96_000), 44_100);
        assert_eq!(sample_rate("opus", 44_100, 44_100), 48_000);
        assert_eq!(sample_rate("pcm", 48_000, 44_100), 48_000);
        assert!(ceiling("aac") < ceiling("flac") && ceiling("flac") < 1.0);
        assert_eq!(ceiling_db("pcm"), -0.01);
        assert_eq!(ceiling_db("pcm_f32"), -0.01);
        assert_eq!(sample_rate("pcm_f32", 0, 96_000), 96_000);
        let mut a = Audio::default();
        assert_eq!(track_count(&a, "mp4"), 1);
        a.tracks = 20;
        assert_eq!(track_count(&a, "mkv"), MAX_TRACKS);
        assert_eq!(track_count(&a, "gif"), 1);
        assert_eq!(tracks_of(0b101, 8).collect::<Vec<_>>(), vec![0, 2]);
        assert_eq!(
            tracks_of(0b101, 2).collect::<Vec<_>>(),
            vec![0],
            "only the file's tracks"
        );
        assert_eq!(daw_delay_ns(0, 48_000.0, 512), 0);
        assert_eq!(
            daw_delay_ns(DAW_DELAY_AUTO, 48_000.0, 480),
            10_000_000,
            "one 480-frame block at 48 kHz"
        );
        assert_eq!(daw_delay_ns(20, 48_000.0, 480), 20_000_000);
        assert_eq!(
            daw_delay_ns(99_999, 48_000.0, 480),
            1_000_000_000,
            "at most a second"
        );
        assert_eq!(daw_delay_ns(-7, 48_000.0, 480), 0);
        assert_eq!(daw_sound_shift_ns(4_000_000, 0), 4_000_000);
        assert_eq!(
            daw_sound_shift_ns(4_000_000, 500),
            -496_000_000,
            "the picture later: the sound earlier"
        );
        assert_eq!(daw_sound_shift_ns(0, -30), 30_000_000);
        assert_eq!(
            daw_sound_shift_ns(0, 99_999),
            -2_000_000_000,
            "at most two seconds"
        );
        assert!(
            normalize_on(NORMALIZE_PEAK)
                && normalize_on(-14.0)
                && !normalize_on(0.0)
                && !normalize_on(f32::NAN)
                && !normalize_on(5.0)
        );
        assert_eq!(gif_size(1920, 1080, 1920, 1080), (640, 360));
        assert_eq!(gif_size(320, 200, 1920, 1080), (320, 200));
        assert_eq!(gif_size(1080, 1920, 1920, 1080), (270, 480));
    }
}
