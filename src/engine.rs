//! The Wipper Engine (`wipper-engine`), the process that captures and encodes, as a background
//! child process of the program: no window, no console, its standard streams closed. It serves
//! every Wipper source of the user's session (one Engine per session) and quits by itself a few
//! seconds after the last one stops publishing its presence, once its files are closed.

use crate::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const EXE: &str = if cfg!(windows) {
    "wipper-engine.exe"
} else {
    "wipper-engine"
};

/// Whether an Engine runs in this session (any program's).
pub fn running() -> bool {
    wipper_protocol::engine::running()
}

/// Where Wipper's installer put the Engine: `WIPPER_ENGINE` first (development), then the app
/// folder and the plugin bundles, which all carry a copy.
pub fn find() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("WIPPER_ENGINE")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(path);
    }
    installed().into_iter().find(|p| p.is_file())
}

#[cfg(windows)]
fn installed() -> Vec<PathBuf> {
    let common = |var: &str| std::env::var_os(var).map(PathBuf::from);
    let mut candidates = Vec::new();
    if let Some(files) = common("ProgramW6432").or_else(|| common("ProgramFiles")) {
        candidates.push(files.join("Ztraqto Audio").join("Wipper").join(EXE));
    }
    if let Some(shared) = common("CommonProgramW6432").or_else(|| common("CommonProgramFiles")) {
        candidates.push(
            shared
                .join("CLAP")
                .join("Ztraqto Audio")
                .join("Wipper")
                .join(EXE),
        );
        candidates.push(shared.join("LV2").join("Wipper.lv2").join(EXE));
    }
    candidates
}

#[cfg(not(windows))]
fn installed() -> Vec<PathBuf> {
    let plugins = Path::new("/Library/Audio/Plug-Ins");
    let in_bundle = |bundle: PathBuf| bundle.join("Contents").join("MacOS").join(EXE);
    vec![
        in_bundle(plugins.join("Components").join("Wipper.component")),
        in_bundle(
            plugins
                .join("VST3")
                .join("Ztraqto Audio")
                .join("Wipper")
                .join("Wipper.vst3"),
        ),
        in_bundle(
            plugins
                .join("CLAP")
                .join("Ztraqto Audio")
                .join("Wipper")
                .join("Wipper.clap"),
        ),
        plugins.join("LV2").join("Wipper.lv2").join(EXE),
    ]
}

/// Starts the Engine as a child process, unless one runs already (`Ok(None)`); `path` = None:
/// [`find`]. Returns the child's process id. A thread waits for the child, so it leaves no zombie.
///
/// On macOS the system asks the user to allow screen recording for the program that started the
/// Engine.
pub fn start(path: Option<&Path>) -> Result<Option<u32>> {
    if running() {
        return Ok(None);
    }
    spawn(path, None).map(Some)
}

/// Starts the timelapse's Engine, a process of its own, unless one runs already.
pub(crate) fn start_timelapse(path: Option<&Path>) -> Result<()> {
    if wipper_protocol::timelapse::running() {
        return Ok(());
    }
    spawn(path, Some("timelapse")).map(|_| ())
}

fn spawn(path: Option<&Path>, task: Option<&str>) -> Result<u32> {
    let path = match path {
        Some(path) => path.to_path_buf(),
        None => find().ok_or_else(|| {
            Error::new(
                ErrorKind::Engine,
                "the Wipper Engine is not installed (install Wipper)",
            )
        })?,
    };
    let mut command = Command::new(&path);
    command
        .args(task)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = path.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|e| {
        Error::new(
            ErrorKind::Engine,
            format!("cannot start {}: {e}", path.display()),
        )
    })?;
    let pid = child.id();
    // The Engine runs either way: without the thread its exit status is only collected when this
    // program exits.
    let _waiting = std::thread::Builder::new()
        .name("wipper-engine-wait".into())
        .spawn(move || child.wait());
    Ok(pid)
}
