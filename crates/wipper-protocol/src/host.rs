//! Programs that support Wipper through the Wipper SDK (`crates/wipper-sdk`), for the Wipper
//! plugin inside them: a DAW that registers itself is recognised by name, its main window is the
//! one the plugin records, and its own buttons can operate the Wipper instances it hosts.
//!
//! - **Who** ([`Host`]): one JSON file per process in [`dir`] (`<pid>.json`), written by the SDK
//!   and removed when the program unregisters. A crash leaves the file; readers check the pid.
//! - **Commands** ([`HostCommand`]): the DirectLink channel [`channel`] of the program's process,
//!   port [`PORT_COMMAND`]. The plugin acts on a command once and publishes its nonce on
//!   [`PORT_ACK`].

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const FORMAT: u32 = 1;
pub const PORT_COMMAND: &str = "host-command";
pub const PORT_ACK: &str = "host-ack";
/// A command counts while it is this fresh (the plugin reads every 100 ms).
pub const COMMAND_FRESH_MS: u64 = 1_000;

/// A program that registered with the SDK.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Host {
    pub format: u32,
    pub pid: u32,
    /// The program's name and version, as it shows them to its users.
    pub name: String,
    pub version: String,
    /// Its main window (Windows: HWND; macOS: CGWindowID); 0 = let Wipper find it.
    pub window: i64,
}

pub fn dir() -> PathBuf {
    crate::paths::local()
        .join("Wipper")
        .join(format!("hosts{}", super::suffix()))
}

pub fn path(pid: u32) -> PathBuf {
    dir().join(format!("{pid}.json"))
}

/// Writes (or rewrites) the program's entry, atomically.
pub fn write(host: &Host) -> std::io::Result<()> {
    std::fs::create_dir_all(dir())?;
    let bytes = serde_json::to_vec(host).map_err(std::io::Error::other)?;
    let tmp = path(host.pid).with_extension(format!("{:016x}.tmp", crate::new_id()));
    crate::request::write_new(&tmp, &bytes, Some(&path(host.pid)))
}

pub fn remove(pid: u32) -> std::io::Result<()> {
    crate::request::remove_if_present(&path(pid))
}

/// The entry of process `pid`, when it registered and the entry is of this format.
pub fn read(pid: u32) -> Option<Host> {
    let host: Host = serde_json::from_slice(&std::fs::read(path(pid)).ok()?).ok()?;
    (host.format == FORMAT && host.pid == pid).then_some(host)
}

/// The DirectLink channel of a program's commands to the Wipper instances it hosts.
pub fn channel(pid: u32) -> String {
    format!("host-{pid}{}", super::suffix())
}

/// What a program asks one of its Wipper instances to do. The plugin applies it as its own
/// buttons would (a countdown, the take's identity and the retries included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Start (with the user's countdown), or stop the running take.
    Toggle = 1,
    Start = 2,
    Stop = 3,
    Pause = 4,
    Resume = 5,
    /// The timelapse of the instance's project (Wipper after 1.1.0; earlier ones ignore these).
    TimelapseToggle = 6,
    TimelapseOn = 7,
    TimelapseOff = 8,
}

impl Action {
    fn from_value(value: f32) -> Option<Self> {
        match value as u32 {
            1 => Some(Self::Toggle),
            2 => Some(Self::Start),
            3 => Some(Self::Stop),
            4 => Some(Self::Pause),
            5 => Some(Self::Resume),
            6 => Some(Self::TimelapseToggle),
            7 => Some(Self::TimelapseOn),
            8 => Some(Self::TimelapseOff),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostCommand {
    /// Below 2^24, never 0 (see [`crate::nonce_from`]).
    pub nonce: u32,
    pub action: Action,
    /// The instance (its catalog key).
    pub key: u64,
}

pub const COMMAND_VALUES: usize = 6;

impl HostCommand {
    pub fn to_values(self) -> [f32; COMMAND_VALUES] {
        let k = crate::split_key(self.key);
        [
            self.nonce as f32,
            self.action as u32 as f32,
            k[0],
            k[1],
            k[2],
            k[3],
        ]
    }

    pub fn from_values(v: &[f32]) -> Option<Self> {
        if v.len() < COMMAND_VALUES || v[0] < 1.0 {
            return None;
        }
        Some(Self {
            nonce: v[0] as u32,
            action: Action::from_value(v[1])?,
            key: crate::join_key(&v[2..6]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_round_trip_and_nothing_published_is_no_command() {
        let c = HostCommand {
            nonce: (1 << 24) - 1,
            action: Action::Pause,
            key: 0xfedc_ba98_7654_3210,
        };
        assert_eq!(HostCommand::from_values(&c.to_values()), Some(c));
        assert_eq!(HostCommand::from_values(&[0.0; COMMAND_VALUES]), None);
        assert_eq!(
            HostCommand::from_values(&[1.0, 9.0, 0.0, 0.0, 0.0, 0.0]),
            None,
            "an unknown action"
        );
    }

    #[test]
    fn entries_belong_to_their_process() {
        let host = Host {
            format: FORMAT,
            pid: u32::MAX - 7,
            name: "DAW".into(),
            version: "1.0".into(),
            window: 42,
        };
        write(&host).unwrap();
        assert_eq!(read(host.pid), Some(host.clone()));
        write(&Host {
            pid: 1,
            ..host.clone()
        })
        .unwrap();
        std::fs::rename(path(1), path(host.pid)).unwrap();
        assert_eq!(
            read(host.pid),
            None,
            "another process's entry under this pid"
        );
        remove(host.pid).unwrap();
        remove(1).unwrap();
        assert_eq!(read(host.pid), None);
    }
}
