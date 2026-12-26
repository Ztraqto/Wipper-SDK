//! What a recording needs of the user's Wipper settings (`%APPDATA%\\Wipper\\settings.json`), to
//! read only. Wipper writes the quality in use into `preset`, `video` and `audio` each time it
//! saves, so the profiles and presets behind them are not needed here.

use crate::request::{Audio, Layer, Target, Video};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Defaults {
    /// The key of the quality preset in use ("standard", "custom"...).
    pub preset: String,
    pub video: Video,
    pub audio: Audio,
    /// Where files go ("" = Videos\Wipper): see [`main_dir`].
    pub out_dir: String,
    /// The second folder ("" = none): see [`second_dir`].
    pub out_dir2: String,
    /// The folders before, the last one first.
    pub past_dirs: Vec<String>,
    /// The encoder: "mf" (Media Foundation), "ffmpeg", or `sdk:<path of the DLL>`.
    pub encoder: String,
    /// For "ffmpeg": the program, and the arguments for the codecs (between the inputs and the
    /// output file).
    pub ffmpeg_path: String,
    pub ffmpeg_args: String,
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults {
            preset: "standard".into(),
            video: Video::default(),
            audio: Audio::default(),
            out_dir: String::new(),
            out_dir2: String::new(),
            past_dirs: Vec::new(),
            encoder: "mf".into(),
            ffmpeg_path: "ffmpeg".into(),
            ffmpeg_args:
                "-c:v libx264 -preset veryfast -crf 20 -pix_fmt yuv420p -c:a aac -b:a 192k".into(),
        }
    }
}

/// The user's settings. Without a settings file (Wipper never started) they are the defaults; one
/// that cannot be read is an error: a recording must not use the defaults merely because of that.
pub fn load() -> std::io::Result<Defaults> {
    match std::fs::read(path()) {
        Ok(bytes) => from_json(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Defaults::default()),
        Err(e) => Err(e),
    }
}

/// [`Defaults`] from what the settings file holds.
pub fn from_json(bytes: &[u8]) -> std::io::Result<Defaults> {
    let mut d: Defaults = serde_json::from_slice(bytes)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    // A combination the container cannot hold (a file edited by hand) is put right.
    crate::format::fix(&mut d.video, &mut d.audio);
    Ok(d)
}

/// The folder of the user's settings.
pub fn dir() -> PathBuf {
    crate::paths::roaming().join("Wipper")
}

/// The settings file.
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("WIPPER_SETTINGS") {
        return p.into();
    }
    dir().join(format!("settings{}.json", crate::suffix()))
}

/// The main folder recordings go to, with `out_dir` as in the settings.
pub fn main_dir(out_dir: &str) -> PathBuf {
    if !out_dir.is_empty() {
        return PathBuf::from(out_dir);
    }
    if let Some(dir) = std::env::var_os("WIPPER_OUT_DIR") {
        return dir.into();
    }
    crate::paths::videos().join("Wipper")
}

/// The second folder, when one is set.
pub fn second_dir(out_dir2: &str) -> Option<PathBuf> {
    (!out_dir2.trim().is_empty()).then(|| PathBuf::from(out_dir2.trim()))
}

/// Every folder recordings may be in (the main one first, those of before last).
pub fn out_dirs(out_dir: &str, out_dir2: &str, past_dirs: &[String]) -> Vec<PathBuf> {
    let mut v = vec![main_dir(out_dir)];
    for dir in second_dir(out_dir2)
        .into_iter()
        .chain(past_dirs.iter().map(PathBuf::from))
    {
        let same = |a: &PathBuf| {
            *a == dir || matches!((a.canonicalize(), dir.canonicalize()), (Ok(a), Ok(b)) if a == b)
        };
        if !v.iter().any(same) {
            v.push(dir);
        }
    }
    v
}

/// The mouse pointer source, visible.
pub fn cursor_layer() -> Layer {
    Layer {
        target: Target::Cursor,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_file_is_an_error_and_missing_fields_take_their_defaults() {
        assert!(from_json(b"{").is_err());
        assert_eq!(from_json(b"{}").unwrap(), Defaults::default());
        let d = from_json(
            br#"{"video":{"container":"webm","codec":"h264"},"profiles":[{"name":"A"}]}"#,
        )
        .unwrap();
        assert_eq!(
            (d.video.codec.as_str(), d.audio.codec.as_str()),
            ("av1", "opus"),
            "what WebM holds"
        );
    }
}
