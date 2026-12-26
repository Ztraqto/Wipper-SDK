//! The catalog of live Wipper instances, for readers outside Wipper: the OBS source "Wipper Audio"
//! (docs/tech-selection.md, 7.1) lists them and reads the chosen one's MegaLink channel.
//!
//! One small text file per instance in [`dir`] (`<key>.txt`), written by the plugin when the
//! instance is activated and when its track name becomes known, removed when the instance goes
//! away. A crash leaves the file: readers skip entries whose process is gone or whose channel has
//! no writer, and the next plugin to write the catalog removes them.
//!
//! The format is `name=value` lines in UTF-8 (easy to read from C):
//!
//! ```text
//! wipper-catalog=1
//! namespace=com.ztraqto.wipper
//! channel=audio-0000123400000001
//! key=0000123400000001
//! pid=4660
//! sample_rate=48000
//! name=Master
//! ```

use std::path::PathBuf;

pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Entry {
    pub key: u64,
    /// The process of the instance (the DAW).
    pub pid: u32,
    /// The MegaLink namespace and channel of its audio.
    pub namespace: String,
    pub channel: String,
    pub sample_rate: f64,
    /// The track's name in the DAW, when the host told it ("" otherwise).
    pub name: String,
}

impl Entry {
    pub fn new(key: u64, sample_rate: f64, name: &str) -> Entry {
        Entry {
            key,
            pid: std::process::id(),
            namespace: super::NAMESPACE.to_string(),
            channel: super::audio_channel(key),
            sample_rate,
            name: name.to_string(),
        }
    }

    pub fn to_text(&self) -> String {
        // A name is one line.
        let name: String = self
            .name
            .chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .collect();
        format!(
            "wipper-catalog={FORMAT}\nnamespace={}\nchannel={}\nkey={:016x}\npid={}\nsample_rate={}\nname={}\n",
            self.namespace, self.channel, self.key, self.pid, self.sample_rate, name
        )
    }

    pub fn from_text(text: &str) -> Option<Entry> {
        let mut e = Entry::default();
        let mut format = None;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k {
                "wipper-catalog" => format = v.trim().parse::<u32>().ok(),
                "namespace" => e.namespace = v.to_string(),
                "channel" => e.channel = v.to_string(),
                "key" => e.key = u64::from_str_radix(v.trim(), 16).ok()?,
                "pid" => e.pid = v.trim().parse().ok()?,
                "sample_rate" => e.sample_rate = v.trim().parse().unwrap_or(0.0),
                "name" => e.name = v.to_string(),
                _ => {}
            }
        }
        (format == Some(FORMAT) && !e.channel.is_empty()).then_some(e)
    }
}

/// `%LOCALAPPDATA%\Wipper\catalog` (macOS: in `~/Library/Application Support`), with the
/// development suffix.
pub fn dir() -> PathBuf {
    crate::paths::local()
        .join("Wipper")
        .join(format!("catalog{}", super::suffix()))
}

pub fn path(key: u64) -> PathBuf {
    dir().join(format!("{key:016x}.txt"))
}

/// Writes (or rewrites) an instance's entry, atomically. Entries of processes that are gone are
/// removed on the way (`alive` tells whether a process runs).
pub fn write(entry: &Entry, alive: impl Fn(u32) -> bool) -> std::io::Result<()> {
    std::fs::create_dir_all(dir())?;
    let path = path(entry.key);
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, entry.to_text())?;
    std::fs::rename(&tmp, &path)?;
    for (file, e) in list_files() {
        if e.pid != entry.pid && !alive(e.pid) {
            // This entry is written: one of another process that cannot be removed now is no
            // failure of it. The next write tries again.
            let _stays = crate::request::remove_if_present(&file);
        }
    }
    Ok(())
}

/// Removes an instance's entry; none there is fine.
pub fn remove(key: u64) -> std::io::Result<()> {
    crate::request::remove_if_present(&path(key))
}

fn list_files() -> Vec<(PathBuf, Entry)> {
    let Ok(dir) = std::fs::read_dir(dir()) else {
        return Vec::new();
    };
    dir.flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .filter_map(|p| {
            Some((
                p.clone(),
                Entry::from_text(&std::fs::read_to_string(&p).ok()?)?,
            ))
        })
        .collect()
}

/// Every entry in the catalog (also those of processes that may be gone).
pub fn list() -> Vec<Entry> {
    let mut v: Vec<Entry> = list_files().into_iter().map(|(_, e)| e).collect();
    v.sort_by_key(|e| e.key);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_round_trip_and_names_stay_on_one_line() {
        let e = Entry {
            key: 0x1234_0000_0001,
            pid: 4660,
            namespace: "ns".into(),
            channel: "audio-x".into(),
            sample_rate: 44_100.0,
            name: "Mix\nBus = 2".into(),
        };
        let back = Entry::from_text(&e.to_text()).unwrap();
        assert_eq!(
            back,
            Entry {
                name: "Mix Bus = 2".into(),
                ..e
            }
        );
        assert_eq!(
            Entry::from_text("wipper-catalog=2\nchannel=x\n"),
            None,
            "another format"
        );
        assert_eq!(Entry::from_text("name=x\n"), None);
    }
}
