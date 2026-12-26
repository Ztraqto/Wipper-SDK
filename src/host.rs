//! A DAW (or any program that hosts Wipper plugins) that supports Wipper: it registers itself,
//! and the Wipper plugin in its process records its main window and takes its commands.

use crate::receiver::Instance;
use crate::timelapse::{self, TimelapseStatus};
use crate::{Error, ErrorKind, Result};
use ferritron_core::directlink::{DirectLink, Port};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wipper_protocol::host::{self as link, HostCommand};

pub use link::Action;

/// A command waits this long for the plugin (it reads every 100 ms) before the next may replace it.
const ACK_WAIT: Duration = Duration::from_millis(link::COMMAND_FRESH_MS);

struct Ports {
    command: Port,
    ack: Port,
}

/// The registration of this process. Dropping it unregisters.
pub struct Host {
    entry: link::Host,
    ports: Ports,
    /// The last command sent and when, until the plugin acknowledges it.
    sent: Mutex<Option<(u32, Instant)>>,
}

impl Host {
    /// `window`: the main window (Windows: HWND; macOS: CGWindowID); 0 = let Wipper find it.
    pub fn register(name: &str, version: &str, window: i64) -> Result<Self> {
        if name.trim().is_empty() {
            return Err(Error::new(
                ErrorKind::InvalidArgument,
                "the program's name is empty",
            ));
        }
        let pid = std::process::id();
        let channel = DirectLink::open(wipper_protocol::NAMESPACE, &link::channel(pid))?;
        let port = |name| {
            channel.port(name).ok_or_else(|| {
                Error::new(ErrorKind::Io, format!("no free DirectLink port for {name}"))
            })
        };
        let ports = Ports {
            command: port(link::PORT_COMMAND)?,
            ack: port(link::PORT_ACK)?,
        };
        let entry = link::Host {
            format: link::FORMAT,
            pid,
            name: name.trim().into(),
            version: version.trim().into(),
            window,
        };
        link::write(&entry)?;
        Ok(Self {
            entry,
            ports,
            sent: Mutex::new(None),
        })
    }

    /// The main window changed (0 = let Wipper find it).
    pub fn set_window(&mut self, window: i64) -> Result<()> {
        self.entry.window = window;
        Ok(link::write(&self.entry)?)
    }

    /// The Wipper instances in this process (one per Wipper plugin the program hosts).
    pub fn instances(&self) -> Vec<Instance> {
        crate::receiver::instances()
            .into_iter()
            .filter(|i| i.pid == self.entry.pid)
            .collect()
    }

    /// Asks the Wipper instance `key` of this process to act as its own button would. The
    /// plugin acts within about 100 ms; a second command waits until it took the first (Busy).
    /// The timelapse's actions need a Wipper newer than 1.1.0; an older plugin ignores them.
    pub fn send(&self, key: u64, action: Action) -> Result<()> {
        if !self.instances().iter().any(|i| i.key == key) {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("no Wipper instance {key:016x} in this program"),
            ));
        }
        let mut sent = self
            .sent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((nonce, at)) = *sent
            && at.elapsed() < ACK_WAIT
            && !self.acknowledged(nonce)
        {
            return Err(Error::new(
                ErrorKind::Busy,
                "the previous command is still on its way",
            ));
        }
        let nonce = wipper_protocol::nonce_from(ferritron_core::megalink::now_ns());
        self.ports
            .command
            .publish(&HostCommand { nonce, action, key }.to_values());
        *sent = Some((nonce, Instant::now()));
        Ok(())
    }

    /// What the timelapse of the project open in this program does ([`Action::TimelapseOn`] turns
    /// it on). It is `Off` too while Wipper asks the user whether this is the same project.
    pub fn timelapse_status(&self) -> TimelapseStatus {
        let keys: Vec<u64> = self.instances().iter().map(|i| i.key).collect();
        let mine = |key: u64| keys.contains(&key);
        let on = wipper_protocol::timelapse::jobs()
            .iter()
            .any(|j| j.ended.is_empty() && mine(j.request.key));
        timelapse::status_of(on, mine)
    }

    fn acknowledged(&self, nonce: u32) -> bool {
        let mut value = [0.0f32; 1];
        self.ports
            .ack
            .read(&mut value)
            .is_some_and(|r| r.len == 1 && value[0] as u32 == nonce)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Err(error) = link::remove(self.entry.pid) {
            eprintln!("Wipper SDK: cannot unregister: {error}");
        }
    }
}
