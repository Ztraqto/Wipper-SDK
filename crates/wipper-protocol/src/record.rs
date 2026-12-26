//! The production record of a timelapse (制作記録ファイル, 1.1.0, docs/timelapse-1.1.0.md chapter 10):
//! `<project>.wipper-timelapse.json` next to the segments (`Timelapse/.tldata`; the exported
//! videos are in `Timelapse` itself, [`exports_dir`]). It says what was recorded when, with
//! each file's SHA-256, and every entry holds the hash of the one before it.
//!
//! What it shows: that a segment was taken out, put in, moved or changed after it was recorded.
//! What it does not: that the whole record was not made anew. It is a record of the production,
//! not a proof (nothing leaves the computer in 1.1.0; [`Record::timestamps`] is kept for one that
//! comes from outside later).
//!
//! The file is meant to be handed to others: it holds no user name, no full path and no other
//! window's name.

use crate::project::Project;
use crate::timelapse::{DATA, FOLDER};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};

pub const ENDING: &str = ".wipper-timelapse.json";
const FORMAT: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub format: u32,
    pub wipper: String,
    pub project: Project,
    pub timelapse: String,
    pub entries: Vec<Entry>,
    /// For time stamps from outside (none in 1.1.0).
    pub timestamps: Vec<serde_json::Value>,
}

/// A segment, or a video exported of the segments. Whole numbers only: the text of an entry is
/// what its hash is of, and a fraction may be written in more than one way.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// "segment" or "export".
    pub kind: String,
    pub wipper: String,
    /// The file's name in this folder (an export: or in the one above).
    pub file: String,
    /// From when to when it was recorded (UTC, `2026-12-23T05:04:03.021Z`), and the computer's
    /// time zone (minutes east of UTC).
    pub started: String,
    pub ended: String,
    pub utc_offset_minutes: i32,
    pub started_ms: u64,
    pub ended_ms: u64,
    /// How long it plays.
    pub length_ms: u64,
    /// The time between two pictures of a fast segment (ms); 0: in full length. The segments of one
    /// timelapse may differ.
    pub interval_ms: u32,
    /// Fast: the pictures taken, and the time without one because nothing changed or the DAW could
    /// not be seen.
    pub frames: u64,
    pub still_ms: u64,
    pub hidden_ms: u64,
    /// The time nobody worked in the DAW (recorded all the same), and where that is in the file
    /// (from, to; ms of its playing time). An export: how much of that was left out.
    pub idle_ms: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub idle: Vec<[u64; 2]>,
    pub settings: String,
    /// Why it ended (`timelapse::end`): the reason for the gap until the next segment.
    pub end: String,
    /// An export: the segments it was made of, how many times as fast its full-length ones are,
    /// and how many cards say when the recording stopped and went on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub made_of: Vec<String>,
    pub speed: u32,
    pub cards: u32,
    /// An export the user saved in another folder: it is not looked for in this one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub elsewhere: bool,
    pub bytes: u64,
    pub sha256: String,
    /// The hash of the entry before this one (the first: of the ids of the project and timelapse),
    /// and of this one without this field.
    pub previous: String,
    pub hash: String,
}

/// What does not agree with the record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The file is not there.
    Missing(String),
    /// The file is not the one that was recorded.
    Changed(String),
    /// The entry (its file) does not follow the one before it, or was changed.
    Chain(String),
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of a file (read in parts).
pub fn file_sha256(path: &Path) -> io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&buf[..n]),
        }
    }
}

/// A shorter gap between two segments is a change of the settings, not a stop.
const STOP_MS: u64 = 10_000;

/// When the recording stopped and went on between two segments that follow each other.
pub fn stop_between(before: &Entry, after: &Entry) -> Option<(u64, u64)> {
    (after.started_ms >= before.ended_ms.saturating_add(STOP_MS))
        .then_some((before.ended_ms, after.started_ms))
}

/// `ms` since 1970 on a clock on the wall `offset` minutes east of UTC: `2026-12-23T14:04:03.021Z`.
pub fn local(ms: u64, offset: i32) -> String {
    utc(ms.saturating_add_signed(i64::from(offset) * 60_000))
}

/// A time zone as `UTC+9` or `UTC-3:30`.
pub fn zone(offset: i32) -> String {
    let (h, m) = (offset.abs() / 60, offset.abs() % 60);
    match (offset.signum(), m) {
        (0, _) => "UTC".into(),
        (s, 0) => format!("UTC{}{h}", if s < 0 { '-' } else { '+' }),
        (s, _) => format!("UTC{}{h}:{m:02}", if s < 0 { '-' } else { '+' }),
    }
}

/// A day that begins at a stop of the recording: with the segment at `at` it goes on on a later
/// date than the last such day (at first: the first segment's). `day` counts the dates something
/// was recorded on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Day {
    pub at: usize,
    pub day: usize,
    pub date: String,
    pub utc_offset_minutes: i32,
}

pub fn days(segments: &[&Entry]) -> Vec<Day> {
    let date = |ms: u64, offset: i32| local(ms, offset)[..10].to_string();
    let mut dates: Vec<String> = Vec::new();
    let mut now = String::new();
    let mut found = Vec::new();
    for (at, e) in segments.iter().enumerate() {
        let begins = date(e.started_ms, e.utc_offset_minutes);
        if !dates.contains(&begins) {
            dates.push(begins.clone());
        }
        if at == 0 {
            now = begins;
        } else if begins > now && stop_between(segments[at - 1], e).is_some() {
            found.push(Day {
                at,
                day: dates.len(),
                date: begins.clone(),
                utc_offset_minutes: e.utc_offset_minutes,
            });
            now = begins;
        }
        // Work past midnight counts for both days.
        let ends = date(e.ended_ms.max(e.started_ms), e.utc_offset_minutes);
        if !dates.contains(&ends) {
            dates.push(ends);
        }
    }
    found
}

impl Entry {
    pub fn fast(&self) -> bool {
        self.interval_ms > 0
    }

    fn own_hash(&self) -> String {
        let text = serde_json::to_vec(&Entry {
            hash: String::new(),
            ..self.clone()
        })
        .expect("an entry is numbers and text");
        hex(&Sha256::digest(text))
    }
}

/// `ms` since 1970 as `2026-12-23T05:04:03.021Z`.
pub fn utc(ms: u64) -> String {
    let (days, ms_of_day) = ((ms / 86_400_000) as i64, ms % 86_400_000);
    // Days since 1970 to a date (the civil calendar, in eras of 400 years from March 1, 0000).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (s, milli) = (ms_of_day / 1_000, ms_of_day % 1_000);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{milli:03}Z",
        s / 3_600,
        s / 60 % 60,
        s % 60
    )
}

impl Record {
    pub fn new(project: &Project, timelapse: &str) -> Record {
        Record {
            format: FORMAT,
            wipper: crate::VERSION_SHOWN.into(),
            project: project.clone(),
            timelapse: timelapse.into(),
            ..Record::default()
        }
    }

    pub fn load(path: &Path) -> io::Result<Record> {
        let record: Record =
            serde_json::from_slice(&std::fs::read(path)?).map_err(io::Error::other)?;
        if record.format > FORMAT {
            return Err(io::Error::other(format!(
                "{} was written by a newer Wipper",
                path.display()
            )));
        }
        Ok(record)
    }

    /// The start of the chain: the project's name is not in it (it can be changed).
    fn root(&self) -> String {
        hex(&Sha256::digest(format!(
            "wipper-timelapse {} {}",
            self.project.id, self.timelapse
        )))
    }

    /// Adds `entry` at the end of the chain.
    pub fn push(&mut self, mut entry: Entry) {
        entry.wipper = crate::VERSION_SHOWN.into();
        entry.started = utc(entry.started_ms);
        entry.ended = utc(entry.ended_ms);
        entry.previous = self
            .entries
            .last()
            .map_or_else(|| self.root(), |e| e.hash.clone());
        entry.hash = entry.own_hash();
        self.entries.push(entry);
    }

    pub fn segments(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.kind == "segment")
    }

    /// How many times the recording stopped and went on.
    pub fn stops(&self) -> usize {
        self.segments()
            .zip(self.segments().skip(1))
            .filter(|(a, b)| stop_between(a, b).is_some())
            .count()
    }

    /// What does not agree in the chain, and (`files`: the record's folder) in the files.
    pub fn check(&self, files: Option<&Path>) -> Vec<Trouble> {
        let mut found = Vec::new();
        let mut previous = self.root();
        for e in &self.entries {
            if e.previous != previous || e.hash != e.own_hash() {
                found.push(Trouble::Chain(e.file.clone()));
            }
            previous.clone_from(&e.hash);
            let Some(folder) = files.filter(|_| !e.elsewhere) else {
                continue;
            };
            let path = file_of(folder, e);
            // A record from someone else names a file of its folder, nothing else.
            if Path::new(&e.file)
                .file_name()
                .is_none_or(|n| n != e.file.as_str())
                || !path.is_file()
            {
                found.push(Trouble::Missing(e.file.clone()));
            } else if file_sha256(&path).ok().as_deref() != Some(e.sha256.as_str()) {
                found.push(Trouble::Changed(e.file.clone()));
            }
        }
        found
    }
}

/// Where the videos made of the segments in `folder` go: out of [`DATA`].
pub fn exports_dir(folder: &Path) -> &Path {
    if folder.file_name().is_some_and(|n| n == DATA) {
        folder.parent().unwrap_or(folder)
    } else {
        folder
    }
}

fn file_of(folder: &Path, e: &Entry) -> PathBuf {
    let beside = folder.join(&e.file);
    if e.kind == "export" && !beside.is_file() {
        exports_dir(folder).join(&e.file)
    } else {
        beside
    }
}

/// Where the segments and records of the timelapses in `main` are.
pub fn data_dir(main: &Path) -> PathBuf {
    main.join(FOLDER).join(DATA)
}

/// The folders records in `main` may be in: [`data_dir`], and those of the projects' folders of
/// earlier builds of 1.1.0.
pub fn data_dirs(main: &Path) -> Vec<PathBuf> {
    let old = crate::project::folders(main)
        .into_iter()
        .map(|p| p.join(FOLDER))
        .filter(|p| p.is_dir());
    std::iter::once(data_dir(main)).chain(old).collect()
}

/// Moves the timelapses of the projects' folders of earlier builds of 1.1.0 to where they are now.
/// Nothing may be written in them meanwhile. A timelapse one of whose names is taken there, or
/// whose files are in use, stays as it is; one that was moved in part (a crash) is moved on.
/// Returns what stayed or is not whole, and why.
pub fn tidy(main: &Path) -> Vec<(PathBuf, io::Error)> {
    let to = data_dir(main);
    let mut stayed = Vec::new();
    for folder in data_dirs(main).into_iter().skip(1) {
        for (path, record) in records(&folder) {
            if let Err(e) = move_record(&folder, &path, &record, &to) {
                stayed.push((path, e));
            }
        }
        // What is left when it is empty: the marks of the files that were there. A folder that
        // cannot be removed (something was put in it, or it is open) harms nothing.
        let marks = folder.join(".wipper").join("history");
        if std::fs::read_dir(&folder).is_ok_and(|e| e.flatten().all(|e| e.file_name() == ".wipper"))
        {
            for mark in std::fs::read_dir(&marks).into_iter().flatten().flatten() {
                let _stays = std::fs::remove_dir(mark.path());
            }
            for dir in [marks.as_path(), &folder.join(".wipper"), &folder] {
                let _stays = std::fs::remove_dir(dir);
            }
        }
    }
    stayed
}

fn move_record(folder: &Path, path: &Path, record: &Record, to: &Path) -> io::Result<()> {
    let taken = |p: &Path| {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is there", p.display()),
        )
    };
    let new = to.join(path.file_name().unwrap_or_default());
    if new.exists() || find(to, &record.timelapse).is_some() {
        return Err(taken(&new));
    }
    let mut moves = Vec::new();
    for e in record.entries.iter().filter(|e| {
        !e.elsewhere
            && Path::new(&e.file)
                .file_name()
                .is_some_and(|n| n == e.file.as_str())
    }) {
        let from = folder.join(&e.file);
        let to = if e.kind == "export" {
            exports_dir(to)
        } else {
            to
        }
        .join(&e.file);
        match (from.is_file(), std::fs::metadata(&to)) {
            (true, Err(_)) => moves.push((from, to)),
            // Moved before.
            (false, Ok(m)) if m.len() == e.bytes => {}
            (_, Ok(_)) => return Err(taken(&to)),
            (false, Err(_)) => {}
        }
    }
    std::fs::create_dir_all(to)?;
    moves.push((path.to_path_buf(), new));
    for (n, (from, to)) in moves.iter().enumerate() {
        if let Err(e) = std::fs::rename(from, to) {
            // What cannot go back is where it was to go: the next [`tidy`] moves the rest on.
            let left: String = moves[..n]
                .iter()
                .rev()
                .filter_map(|(from, to)| {
                    std::fs::rename(to, from)
                        .err()
                        .map(|e| format!("; {} was moved and cannot go back: {e}", to.display()))
                })
                .collect();
            return Err(io::Error::new(
                e.kind(),
                format!("{}: {e}{left}", from.display()),
            ));
        }
    }
    for (_, video) in moves
        .iter()
        .filter(|(_, v)| v.parent() == Some(exports_dir(to)))
    {
        // The history lists what is marked.
        if let Some(stamp) = video.to_str().and_then(crate::engine::FileStamp::read) {
            stamp.remember(video).map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!(
                        "moved, but {} is not marked for the history: {e}",
                        video.display()
                    ),
                )
            })?;
        }
    }
    Ok(())
}

/// The records in a folder of segments, the newest first.
pub fn records(folder: &Path) -> Vec<(PathBuf, Record)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut list: Vec<(PathBuf, Record)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with(ENDING))
        .filter_map(|p| Record::load(&p).ok().map(|r| (p, r)))
        .collect();
    list.sort_by_key(|(_, r)| std::cmp::Reverse(r.entries.last().map_or(0, |e| e.ended_ms)));
    list
}

/// The record of timelapse `id` in `folder`.
pub fn find(folder: &Path, id: &str) -> Option<(PathBuf, Record)> {
    records(folder).into_iter().find(|(_, r)| r.timelapse == id)
}

/// Adds `entry` (its file is in `folder`; the hash and size are read from it here) to the record
/// of the timelapse, which is made when there is none.
pub fn append(folder: &Path, project: &Project, id: &str, entry: Entry) -> io::Result<PathBuf> {
    let file = folder.join(&entry.file);
    append_file(folder, project, id, entry, &file)
}

/// The same for a file that may be in another folder.
pub fn append_file(
    folder: &Path,
    project: &Project,
    id: &str,
    mut entry: Entry,
    file: &Path,
) -> io::Result<PathBuf> {
    entry.sha256 = file_sha256(file)?;
    entry.bytes = std::fs::metadata(file)?.len();
    entry.elsewhere = !file
        .parent()
        .is_some_and(|p| p == folder || p == exports_dir(folder));
    let (path, mut record) = match find(folder, id) {
        Some(found) => found,
        None => {
            let name = project.file_name();
            let free = (1u32..)
                .map(|n| {
                    folder.join(if n == 1 {
                        format!("{name}{ENDING}")
                    } else {
                        format!("{name} ({n}){ENDING}")
                    })
                })
                .find(|p| !p.exists())
                .unwrap_or_else(|| folder.join(ENDING));
            (free, Record::new(project, id))
        }
    };
    if !project.name.is_empty() {
        record.project.name.clone_from(&project.name);
    }
    record.push(entry);
    crate::timelapse::write_json(&path, &record)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The video is moved, but the history would not list it: that is told, not lost.
    #[test]
    fn a_moved_video_that_cannot_be_marked_is_reported() {
        let main = std::env::temp_dir().join(format!("wipper-mark-{:016x}", crate::new_id()));
        let old = main.join("Song").join(FOLDER);
        std::fs::create_dir_all(main.join("Song/.wipper")).unwrap();
        std::fs::write(main.join("Song/.wipper/project.json"), "{}").unwrap();
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("a.mp4"), "video").unwrap();
        let entry = Entry {
            kind: "export".into(),
            file: "a.mp4".into(),
            ..Entry::default()
        };
        append(&old, &Project::new("Song"), "t", entry).unwrap();
        let videos = exports_dir(&data_dir(&main)).to_path_buf();
        std::fs::create_dir_all(&videos).unwrap();
        // A file where the folder of the marks goes.
        std::fs::write(videos.join(".wipper"), "").unwrap();

        let told = tidy(&main);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].1.to_string().contains("not marked"), "{told:?}");
        assert!(videos.join("a.mp4").is_file());
        std::fs::remove_dir_all(main).unwrap();
    }

    #[test]
    fn times_are_written_in_utc() {
        assert_eq!(utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(utc(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(utc(1_798_002_245_021), "2026-12-23T05:04:05.021Z");
    }

    #[test]
    fn a_day_begins_at_the_first_stop_after_midnight() {
        assert_eq!(
            [540, 0, -210, 345].map(zone),
            ["UTC+9", "UTC", "UTC-3:30", "UTC+5:45"]
        );
        // Hours after a midnight in Japan.
        let midnight = 1_798_038_000_000u64;
        assert_eq!(local(midnight, 540), "2026-12-24T00:00:00.000Z");
        let of = |hours: &[(f64, f64)]| {
            let ms = |h: f64| midnight + (h * 3_600_000.0) as u64;
            let list: Vec<Entry> = hours
                .iter()
                .map(|(a, b)| Entry {
                    started_ms: ms(*a),
                    ended_ms: ms(*b),
                    utc_offset_minutes: 540,
                    ..Entry::default()
                })
                .collect();
            days(&list.iter().collect::<Vec<_>>())
                .into_iter()
                .map(|d| (d.at, d.day, d.date[8..].to_string()))
                .collect::<Vec<_>>()
        };
        let d = |at: usize, day: usize, date: &str| (at, day, date.to_string());
        assert_eq!(of(&[]), []);
        assert_eq!(
            of(&[(1.0, 2.0), (3.0, 4.0), (22.0, 23.0)]),
            [],
            "one day, however often it stopped"
        );
        assert_eq!(
            of(&[(1.0, 2.0), (30.0, 31.0), (32.0, 33.0), (80.0, 81.0)]),
            [d(1, 2, "25"), d(3, 3, "27")]
        );
        // Through midnight: at the stop after it, once.
        assert_eq!(
            of(&[(22.0, 25.0), (25.5, 26.0), (27.0, 28.0)]),
            [d(1, 2, "25")]
        );
        // A new segment without a stop is none.
        assert_eq!(
            of(&[(22.0, 25.0), (25.0, 26.0), (27.0, 28.0)]),
            [d(2, 2, "25")]
        );
        assert_eq!(
            of(&[(22.0, 25.0), (50.0, 51.0)]),
            [d(1, 3, "26")],
            "the day in between was worked on"
        );
    }

    /// Builds of 1.1.0 before its release had a folder for each project.
    #[test]
    fn the_timelapses_of_projects_folders_are_moved_together() {
        let main = std::env::temp_dir().join(format!("wipper-tidy-{:016x}", crate::new_id()));
        let old = |name: &str| {
            let dir = main.join(name).join(FOLDER);
            std::fs::create_dir_all(main.join(name).join(".wipper")).unwrap();
            std::fs::write(main.join(name).join(".wipper/project.json"), "{}").unwrap();
            std::fs::create_dir_all(dir.join(".wipper/history/mark")).unwrap();
            dir
        };
        let add = |dir: &Path, project: &Project, id: &str, kind: &str, file: &str| {
            std::fs::write(dir.join(file), format!("{id} {file}")).unwrap();
            append(
                dir,
                project,
                id,
                Entry {
                    kind: kind.into(),
                    file: file.into(),
                    ..Entry::default()
                },
            )
            .unwrap()
        };
        let (song, other) = (Project::new("Song"), Project::new("Other"));
        let (a, b) = (old("Song"), old("Zebra"));
        add(&a, &song, "t1", "segment", "1.mp4");
        add(&a, &song, "t1", "segment", "2.mp4");
        add(&a, &song, "t1", "export", "Song_Timelapse.mp4");
        // The other one has a file of the same name: it stays, whole.
        add(&b, &other, "t2", "segment", "2.mp4");
        // A crash after the first file.
        let data = data_dir(&main);
        std::fs::create_dir_all(&data).unwrap();
        std::fs::rename(a.join("1.mp4"), data.join("1.mp4")).unwrap();
        assert_eq!(tidy(&main).len(), 1);
        let (_, r) = find(&data, "t1").unwrap();
        assert_eq!(r.check(Some(&data)), []);
        assert!(data.join("2.mp4").is_file() && !a.exists());
        let video = main.join(FOLDER).join("Song_Timelapse.mp4");
        assert!(
            crate::engine::FileStamp::read(video.to_str().unwrap())
                .unwrap()
                .completed(&video)
        );
        assert_eq!(find(&b, "t2").unwrap().1.check(Some(&b)), []);
        assert_eq!(data_dirs(&main), [data.clone(), b]);
        tidy(&main);
        // An export made now is out of the data, and in the record.
        std::fs::write(main.join(FOLDER).join("new.mp4"), "x").unwrap();
        append_file(
            &data,
            &song,
            "t1",
            Entry {
                kind: "export".into(),
                file: "new.mp4".into(),
                ..Entry::default()
            },
            &main.join(FOLDER).join("new.mp4"),
        )
        .unwrap();
        let (_, r) = find(&data, "t1").unwrap();
        assert!(!r.entries[3].elsewhere && r.check(Some(&data)).is_empty());
        std::fs::remove_file(main.join(FOLDER).join("new.mp4")).unwrap();
        assert_eq!(r.check(Some(&data)), [Trouble::Missing("new.mp4".into())]);
        std::fs::remove_dir_all(main).unwrap();
    }

    #[test]
    fn what_was_taken_out_put_in_or_changed_is_found() {
        let dir = std::env::temp_dir().join(format!("wipper-record-{:016x}", crate::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let project = Project::new("My: Song");
        let mut path = PathBuf::new();
        for n in 0..4u64 {
            let file = format!("part{n}.mp4");
            std::fs::write(dir.join(&file), format!("video {n}")).unwrap();
            let e = Entry {
                kind: "segment".into(),
                file,
                started_ms: n * 10,
                ended_ms: n * 10 + 5,
                end: "closed".into(),
                ..Entry::default()
            };
            path = append(&dir, &project, "t1", e).unwrap();
        }
        assert_eq!(path.file_name().unwrap(), "My_ Song.wipper-timelapse.json");
        let whole = Record::load(&path).unwrap();
        assert_eq!(whole.entries.len(), 4);
        assert_eq!(whole.check(Some(&dir)), []);
        // Another timelapse of the project has a record of its own.
        let e = Entry {
            kind: "segment".into(),
            file: "part0.mp4".into(),
            ..Entry::default()
        };
        let other = append(&dir, &project, "t2", e).unwrap();
        assert_eq!(
            other.file_name().unwrap(),
            "My_ Song (2).wipper-timelapse.json"
        );

        // One byte of a file.
        std::fs::write(dir.join("part1.mp4"), "video X").unwrap();
        assert_eq!(
            whole.check(Some(&dir)),
            [Trouble::Changed("part1.mp4".into())]
        );
        std::fs::remove_file(dir.join("part1.mp4")).unwrap();
        assert_eq!(
            whole.check(Some(&dir)),
            [Trouble::Missing("part1.mp4".into())]
        );
        // An export saved in another folder is in the chain, and not missed in this one.
        std::fs::create_dir(dir.join("else")).unwrap();
        std::fs::write(dir.join("else/out.mp4"), "out").unwrap();
        let e = Entry {
            kind: "export".into(),
            file: "out.mp4".into(),
            ..Entry::default()
        };
        append_file(&dir, &project, "t2", e, &dir.join("else/out.mp4")).unwrap();
        assert_eq!(find(&dir, "t2").unwrap().1.check(Some(&dir)), []);
        // Only a real stop is one: not the moment between two settings.
        assert_eq!(whole.stops(), 0);
        let mut r = whole.clone();
        r.entries[2].started_ms = r.entries[1].ended_ms + STOP_MS;
        assert_eq!(
            (r.stops(), stop_between(&r.entries[1], &r.entries[2])),
            (1, Some((15, 15 + STOP_MS)))
        );
        // An entry taken out, moved, or with another time; another project's chain.
        let mut r = whole.clone();
        r.entries.remove(1);
        assert_eq!(r.check(None), [Trouble::Chain("part2.mp4".into())]);
        let mut r = whole.clone();
        r.entries.swap(1, 2);
        assert!(!r.check(None).is_empty());
        let mut r = whole.clone();
        r.entries[3].ended_ms += 1;
        assert_eq!(r.check(None), [Trouble::Chain("part3.mp4".into())]);
        let mut r = whole.clone();
        r.project.id = "other".into();
        assert_eq!(r.check(None), [Trouble::Chain("part0.mp4".into())]);
        // The project's name can be changed.
        let mut r = whole.clone();
        r.project.name = "New".into();
        assert_eq!(r.check(None), []);
        // A record cannot name a file outside its folder.
        let mut r = Record::new(&project, "t3");
        r.push(Entry {
            file: "../part0.mp4".into(),
            ..Entry::default()
        });
        assert_eq!(
            r.check(Some(&dir)),
            [Trouble::Missing("../part0.mp4".into())]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
