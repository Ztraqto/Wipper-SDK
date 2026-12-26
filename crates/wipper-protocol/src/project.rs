//! The DAW project a recording belongs to (1.1.0, docs/timelapse-1.1.0.md): the name the user gave
//! it in Wipper, which its files begin with. The name and the id are kept in the plugin's state,
//! with the DAW's project. A project the user gave no name has the date Wipper was first used in it
//! (`2026-12-23`).
//!
//! All projects record to the folder of the settings itself. Builds of 1.1.0 before its release made
//! a folder for each (`<name>/.wipper/project.json`): [`folders`] still finds those.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub id: String,
    /// As the user typed it, or [`since`](Self::since) while they gave it none.
    pub name: String,
    /// The local date Wipper was first used in it ("2026-12-23"; "": not known).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub since: String,
}

/// Today's local date, "2026-12-23".
pub fn today() -> String {
    #[cfg(windows)]
    {
        let mut t = windows_sys::Win32::Foundation::SYSTEMTIME::default();
        // SAFETY: it only writes the structure.
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
    }
    #[cfg(unix)]
    {
        // SAFETY: null asks for the return value alone.
        let now = unsafe { libc::time(std::ptr::null_mut()) };
        // SAFETY: numbers and a pointer, for which zero (null) is a value.
        let mut t = unsafe { std::mem::zeroed::<libc::tm>() };
        // SAFETY: it reads `now` and writes `t`, both live during the call.
        unsafe { libc::localtime_r(&now, &mut t) };
        format!(
            "{:04}-{:02}-{:02}",
            t.tm_year + 1900,
            t.tm_mon + 1,
            t.tm_mday
        )
    }
}

impl Project {
    pub fn new(name: &str) -> Project {
        Project {
            id: format!("{:016x}{:016x}", crate::new_id(), crate::new_id()),
            name: name.trim().to_string(),
            since: today(),
        }
    }

    /// One the user gave no name: today's date.
    pub fn dated() -> Project {
        Project::new("").renamed("")
    }

    /// The same project with another name; "" is the date it began.
    pub fn renamed(self, name: &str) -> Project {
        let since = if self.since.is_empty() {
            today()
        } else {
            self.since
        };
        let name = if name.trim().is_empty() {
            since.clone()
        } else {
            name.trim().to_string()
        };
        Project {
            id: self.id,
            name,
            since,
        }
    }

    /// Whether its name is only the date.
    pub fn is_dated(&self) -> bool {
        self.name == self.since
    }

    pub fn from_json(json: &str) -> Option<Project> {
        serde_json::from_str(json)
            .ok()
            .filter(|p: &Project| !p.id.is_empty())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Whether it is a project of a DAW (the standalone app has none).
    pub fn named(&self) -> bool {
        !self.id.is_empty() && !self.name.trim().is_empty()
    }

    /// The name, without what a file's name cannot have.
    pub fn file_name(&self) -> String {
        let clean = |c: char| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        };
        let name: String = self.name.trim().chars().map(clean).take(80).collect();
        // Windows drops spaces and dots at a folder's end. A dot in front hides it on a Mac.
        let name = name.trim_end_matches([' ', '.']);
        let name = name
            .strip_prefix('.')
            .map_or_else(|| name.to_string(), |rest| format!("_{rest}"));
        // The names of devices are no folders on Windows, whatever follows their dot.
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        let port = |p: &str| {
            stem.strip_prefix(p)
                .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
        };
        if name.is_empty()
            || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || port("COM")
            || port("LPT")
        {
            return format!("_{name}");
        }
        name
    }
}

fn marker(folder: &Path) -> PathBuf {
    folder.join(".wipper").join("project.json")
}

/// The folders in `main` an earlier build of 1.1.0 made for projects, by name: not every file
/// system lists them in an order, and of two with the same file name the first is moved.
pub fn folders(main: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(main) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| marker(p).is_file())
        .collect();
    folders.sort();
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_has_nothing_a_file_system_refuses() {
        let folder = |n: &str| Project::new(n).file_name();
        assert_eq!(folder("  My Song "), "My Song");
        assert_eq!(folder("a/b:c?. ."), "a_b_c_");
        assert_eq!(folder("../../x"), "_._.._x");
        for device in ["CON", "nul", "Com1", "LPT9.mix", "aux .x"] {
            assert_eq!(folder(device), format!("_{device}"));
        }
        assert_eq!(
            (
                folder("Console"),
                folder("COM10"),
                folder("..."),
                folder(".")
            ),
            ("Console".into(), "COM10".into(), "_".into(), "_".into())
        );
        assert_eq!(folder("新しい曲"), "新しい曲");
        assert_eq!(folder(&"長".repeat(200)).chars().count(), 80);
    }

    #[test]
    fn a_project_without_a_name_has_its_first_date_until_it_gets_one() {
        let p = Project {
            since: "2026-12-23".into(),
            ..Project::new("")
        }
        .renamed("");
        assert!(p.is_dated() && p.named() && Project::dated().name == today());
        let id = p.id.clone();
        let song = p.renamed(" Song ");
        assert!(!song.is_dated() && song.id == id && song.name == "Song");
        // The name taken away: the first date again, whatever today is.
        assert_eq!(song.renamed(" ").name, "2026-12-23");
        assert!(
            !Project::default().named()
                && !Project {
                    id: String::new(),
                    name: "Song".into(),
                    ..Project::default()
                }
                .named()
        );
    }
}
