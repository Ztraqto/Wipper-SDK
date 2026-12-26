//! A control operation identifies both the request being acknowledged and the take it acts on.
//! Creating IDs and reading or writing snapshots must stay off the audio thread.

use crate::{Op, join_key, new_id, request, split_key};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

/// DirectLink command carrying the instance, request and recording identities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub id: u64,
    pub key: u64,
    pub op: Op,
    /// A new Start names itself. A watchdog Start explicitly names the interrupted take.
    /// Stop, Pause and Resume require that same take. A Fit never names a recording.
    pub take: u64,
}

const VALUES: usize = 14;

impl Operation {
    /// Pass zero for a fresh Start or a Fit, and the displayed take for transport or recovery.
    pub fn new(key: u64, op: Op, take: u64) -> Self {
        let id = new_id();
        Self {
            id,
            key,
            op,
            take: if op == Op::Start && take == 0 {
                id
            } else {
                take
            },
        }
    }

    /// Recovery is the only Start targeting a take created by an earlier request.
    pub fn recovering(self) -> bool {
        self.op == Op::Start && self.take != self.id
    }

    /// Encode each 64-bit identifier as four exact 16-bit words.
    pub fn to_values(self) -> [f32; VALUES] {
        let mut v = [0.0; VALUES];
        // An older Engine must ignore an operation it cannot target or acknowledge.
        v[0] = -1.0;
        v[1] = self.op as u32 as f32;
        v[2..6].copy_from_slice(&split_key(self.key));
        v[6..10].copy_from_slice(&split_key(self.id));
        v[10..14].copy_from_slice(&split_key(self.take));
        v
    }

    /// Reject malformed packets, including IDs or opcodes that do not round-trip exactly.
    pub fn from_values(v: &[f32]) -> Option<Self> {
        if v.len() != VALUES || v[0] != -1.0 {
            return None;
        }
        let op = Op::from_value(v[1])?;
        let command = Self {
            key: join_key(&v[2..6]),
            id: join_key(&v[6..10]),
            op,
            take: join_key(&v[10..14]),
        };
        (command.id != 0
            && (command.take == 0) == (op == Op::Fit)
            && command.to_values().as_slice() == v)
            .then_some(command)
    }

    fn path(self) -> PathBuf {
        request::dir().join(format!("{:016x}.{:016x}.operation.json", self.key, self.id))
    }

    /// The sender only publishes after the entire snapshot has been closed. A preview, a
    /// second job, or an earlier request can never overwrite this operation's snapshot.
    pub fn write<T: Serialize>(self, payload: &T) -> io::Result<()> {
        let bytes = serde_json::to_vec(&(self, payload)).map_err(io::Error::other)?;
        std::fs::create_dir_all(request::dir())?;
        request::write_new(&self.path(), &bytes, None)
    }

    /// Claim the snapshot once, including across an Engine restart. An instance disappearing
    /// or timing out can cancel a request up to the point the Engine claims it.
    pub fn claim<T: serde::de::DeserializeOwned>(self) -> Result<T, String> {
        let path = self.path();
        let bytes = std::fs::read(&path).map_err(|e| format!("cannot read the request: {e}"))?;
        let (sent, payload): (Self, T) =
            serde_json::from_slice(&bytes).map_err(|e| format!("invalid request: {e}"))?;
        if sent != self {
            return Err("the request belongs to another operation".into());
        }
        std::fs::remove_file(path).map_err(|e| format!("cannot claim the request: {e}"))?;
        Ok(payload)
    }

    /// An already claimed snapshot needs no cleanup. Other removal failures leave it on disk.
    pub fn cancel(self) -> io::Result<()> {
        if !matches!(self.op, Op::Start | Op::Fit) {
            return Ok(());
        }
        request::remove_if_present(&self.path())
    }
}

/// A reply acknowledges a request even when the Engine could not apply it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Applied = 1,
    Busy = 2,
    Stale = 3,
    Failed = 4,
}

/// The full operation distinguishes overlapping commands and retries on the shared port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reply {
    pub command: Operation,
    pub verdict: Verdict,
}

pub(super) const REPLY_VALUES: usize = VALUES + 1;

impl Reply {
    pub(super) fn write(self, v: &mut [f32]) {
        v[..VALUES].copy_from_slice(&self.command.to_values());
        v[VALUES] = self.verdict as u32 as f32;
    }

    pub(super) fn read(v: &[f32]) -> Option<Self> {
        let command = Operation::from_values(v.get(..VALUES)?)?;
        let verdict = match *v.get(VALUES)? as u32 {
            1 => Verdict::Applied,
            2 => Verdict::Busy,
            3 => Verdict::Stale,
            4 => Verdict::Failed,
            _ => return None,
        };
        Some(Self { command, verdict })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Status};

    #[test]
    fn commands_and_replies_retain_the_full_identity() {
        let start = Operation {
            id: u64::MAX,
            key: 0xfedc_ba98_7654_3210,
            op: Op::Start,
            take: u64::MAX,
        };
        let stop = Operation {
            id: 1,
            op: Op::Stop,
            ..start
        };
        let other = Operation { key: 2, ..stop };
        assert_eq!(Command::from_values(&start.to_values()), None);
        assert_eq!(Operation::from_values(&start.to_values()), Some(start));
        assert_eq!(
            Operation::from_values(&Operation { take: 0, ..stop }.to_values()),
            None
        );
        let mut status = Status {
            take: start.take,
            ..Default::default()
        };
        for command in [start, stop, other] {
            status.reply(Reply {
                command,
                verdict: if command == other {
                    Verdict::Stale
                } else {
                    Verdict::Applied
                },
            });
        }
        let back = Status::from_values(&status.to_values()).unwrap();
        assert_eq!(back, status);
        assert_eq!(back.verdict(stop), Some(Verdict::Applied));
        assert_eq!(back.verdict(other), Some(Verdict::Stale));
        assert_eq!(
            back.verdict(Operation {
                op: Op::Pause,
                ..stop
            }),
            None
        );
        assert_eq!(back.verdict(Operation { take: 7, ..stop }), None);
        assert!(Operation::new(start.key, Op::Start, start.take).recovering());
        assert!(!Operation::new(start.key, Op::Start, 0).recovering());
    }

    #[test]
    fn snapshots_are_independent_single_use_and_cancellable() {
        let a = Operation::new(new_id(), Op::Start, 0);
        let b = Operation::new(a.key, Op::Start, 0);
        a.write(&"first").unwrap();
        b.write(&"second").unwrap();
        assert!(a.write(&"replace").is_err());
        assert!(Operation { take: 4, ..a }.claim::<String>().is_err());
        assert_eq!(a.claim::<String>().unwrap(), "first");
        assert!(a.claim::<String>().is_err());
        // The Engine may already have claimed the snapshot when its sender times out.
        a.cancel().unwrap();
        b.cancel().unwrap();
        assert!(b.claim::<String>().is_err());
    }
}
