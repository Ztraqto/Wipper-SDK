//! The Wipper Engine (`wipper-engine`), the process that captures and encodes, as a background
//! child process of the program: no window, no console, its standard streams closed. It serves
//! every Wipper source of the user's session (one Engine per session) and quits by itself a few
//! seconds after the last one stops publishing its presence, once its files are closed.
//!
//! The SDK's release packages have the Engine, and a program ships it beside the SDK's library or
//! beside itself. As one Engine serves the whole session, the newest one is started, the program's
//! or the installed Wipper's ([`find`]); one that already runs is used, whatever its version.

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

/// What an Engine's version stands right after: the mark since 1.1.3; from 1.0.0 to 1.1.2 one of the
/// other two, by the order in which the compiler laid them out. An Engine is packed into the SDK's
/// release only when it can be read here (`the_packed_engine_tells_its_version`).
const VERSION_FOLLOWS: [&[u8]; 3] = [
    wipper_protocol::engine::VERSION_MARK.as_bytes(),
    b"transportpreview",
    b"Engine ",
];

/// What the Engines of Wipper's installer need up to 1.1.2 (the SDK's has it built in): a part of
/// Microsoft's Visual C++ Redistributable, not of Windows.
const RUNTIME: &str = "VCRUNTIME140.dll";

pub(crate) type Version = [u32; 3];

/// The Engine that [`start`] starts: `WIPPER_ENGINE` when it is set (development), else the newest
/// of the program's own and the installed Wipper's that can start here; the program's own when they
/// are as new.
///
/// The program's own is beside the SDK's library or beside the program, in a macOS app or another
/// bundle also in its `Contents/MacOS`, `Helpers` or `Frameworks`. The current directory and
/// `PATH` are not searched.
pub fn find() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("WIPPER_ENGINE")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(path);
    }
    let program = std::env::current_exe().ok();
    // Started through a link: the files are where it leads. (Windows would add `\\?\` to the path.)
    #[cfg(unix)]
    let program = program.map(|p| p.canonicalize().unwrap_or(p));
    let binaries = [ferritron_core::module::path(), program];
    newest(shipped(binaries), installed(), lacks_runtime)
}

/// The first of the newest that can start here; when none can, of all. An installed Engine whose
/// version cannot be read counts as the newest (a later Wipper's), a shipped one as the oldest.
fn newest(
    shipped: Vec<PathBuf>,
    installed: Vec<PathBuf>,
    cannot_start: impl Fn(&Path, &[u8]) -> bool,
) -> Option<PathBuf> {
    let cannot_start = &cannot_start;
    let ranked = |engines: Vec<PathBuf>, unknown: Version| {
        engines.into_iter().filter_map(move |path| {
            let bytes = std::fs::read(&path).ok()?;
            let starts = !cannot_start(&path, &bytes);
            Some(((starts, version(&bytes).unwrap_or(unknown)), path))
        })
    };
    ranked(shipped, [0; 3])
        .chain(ranked(installed, [u32::MAX; 3]))
        .reduce(|best, next| if next.0 > best.0 { next } else { best })
        .map(|(_, path)| path)
}

/// Whether the Engine at `path` needs the [`RUNTIME`] and Windows would not find it: instead of
/// starting, it would show an error message.
fn lacks_runtime(path: &Path, engine: &[u8]) -> bool {
    let system = std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32"));
    let path_variable = std::env::var_os("PATH").unwrap_or_default();
    let elsewhere = std::env::split_paths(&path_variable);
    let beside = path.parent().map(Path::to_path_buf);
    let mut folders = beside.into_iter().chain(system).chain(elsewhere);
    places(engine, RUNTIME.as_bytes()).next().is_some()
        && !folders.any(|folder| folder.join(RUNTIME).is_file())
}

fn version(engine: &[u8]) -> Option<Version> {
    VERSION_FOLLOWS
        .iter()
        .find_map(|text| places(engine, text).find_map(|at| leading_version(&engine[at..])))
}

/// Where `text` ends in `bytes`, each time.
fn places<'a>(bytes: &'a [u8], text: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    bytes
        .windows(text.len())
        .enumerate()
        .filter(move |(_, window)| *window == text)
        .map(|(at, _)| at + text.len())
}

/// "1.1.2" at the start of `bytes`; other text may follow at once.
pub(crate) fn leading_version(bytes: &[u8]) -> Option<Version> {
    let mut rest = bytes;
    let mut version = [0; 3];
    for (i, number) in version.iter_mut().enumerate() {
        if i > 0 {
            rest = rest.strip_prefix(b".")?;
        }
        let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        *number = std::str::from_utf8(&rest[..digits]).ok()?.parse().ok()?;
        rest = &rest[digits..];
    }
    Some(version)
}

/// Where the program's own Engine may be, for its `binaries` (the SDK's library, the program).
fn shipped(binaries: [Option<PathBuf>; 2]) -> Vec<PathBuf> {
    let mut engines = Vec::new();
    // A relative path would mean the current directory.
    for binary in binaries.into_iter().flatten().filter(|b| b.is_absolute()) {
        let Some(dir) = binary.parent() else {
            continue;
        };
        engines.push(dir.join(EXE));
        if let Some(contents) = dir.parent().filter(|d| d.ends_with("Contents")) {
            engines.extend(["MacOS", "Helpers", "Frameworks"].map(|d| contents.join(d).join(EXE)));
        }
    }
    engines
}

/// Where Wipper's installer puts the Engine: the app folder and the plugin bundles. The user
/// chooses which of them are installed.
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
                .join("VST3")
                .join("Ztraqto Audio")
                .join("Wipper")
                .join("Wipper.vst3")
                .join("Contents")
                .join("x86_64-win")
                .join(EXE),
        );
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

/// Where Wipper's installer puts the Engine: the plugin bundles.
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

fn cannot_start(engine: &Path, why: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorKind::Engine,
        format!("cannot start {}: {why}", engine.display()),
    )
}

fn spawn(path: Option<&Path>, task: Option<&str>) -> Result<u32> {
    let path = match path {
        Some(path) => path.to_path_buf(),
        None => find().ok_or_else(|| {
            Error::new(
                ErrorKind::Engine,
                format!(
                    "no Wipper Engine: {EXE} is neither beside the SDK's library nor beside the \
                     program, and Wipper is not installed"
                ),
            )
        })?,
    };
    let bytes = std::fs::read(&path).map_err(|e| cannot_start(&path, e))?;
    if lacks_runtime(&path, &bytes) {
        let missing = "is missing (the Microsoft Visual C++ Redistributable, x64)";
        return Err(cannot_start(&path, format!("{RUNTIME} {missing}")));
    }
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
    let mut child = command.spawn().map_err(|e| cannot_start(&path, e))?;
    let pid = child.id();
    // The Engine runs either way: without the thread its exit status is only collected when this
    // program exits.
    let _waiting = std::thread::Builder::new()
        .name("wipper-engine-wait".into())
        .spawn(move || child.wait());
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for one test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("wipper-sdk-engine-{name}-{}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        /// An Engine that tells `version` as a released one does.
        fn engine(&self, dir: &str, version: &str) -> PathBuf {
            let path = self.0.join(dir).join(EXE);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text =
                format!("Engine \u{1a} transportpreview\0 transportpreview{version}no Wipper");
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_newest_engine_is_taken_and_the_shipped_one_when_as_new() {
        let dir = Folder::new("newest");
        let of = |installed, shipped| {
            let installed = dir.engine("installed", installed);
            let shipped = dir.engine("shipped", shipped);
            let found = newest(vec![shipped], vec![installed.clone()], |_, _| false).unwrap();
            if found == installed {
                "installed"
            } else {
                "shipped"
            }
        };
        assert_eq!(of("1.1.2", "1.1.0"), "installed");
        assert_eq!(of("1.1.0", "1.1.2"), "shipped");
        assert_eq!(of("1.1.2", "1.1.2"), "shipped");
        assert_eq!(of("1.9.0", "1.10.0"), "shipped", "numbers, not text");
        assert_eq!(of("1.1.3", "1.1.4"), "shipped", "replaced by the user");
        assert_eq!(of("?", "1.1.2"), "installed");
        assert_eq!(of("1.1.0", "?"), "installed");
        assert_eq!(of("?", "?"), "installed");
    }

    #[test]
    fn the_mark_tells_the_version_whatever_else_stands_in_the_file() {
        let engine = b"Engine 9.9.9 transportpreview8.8.8 wipper-engine-version:1.1.3\0";
        assert_eq!(version(engine), Some([1, 1, 3]));
    }

    #[test]
    fn one_engine_is_enough_whatever_its_version() {
        let dir = Folder::new("one");
        let missing = vec![dir.0.join("none").join(EXE), dir.0.clone()];
        let engine = dir.engine("there", "?");
        let taken = Some(engine.clone());
        assert_eq!(
            newest(vec![engine.clone()], missing.clone(), |_, _| false),
            taken
        );
        assert_eq!(newest(missing.clone(), vec![engine], |_, _| false), taken);
        assert_eq!(newest(missing, vec![], |_, _| false), None);
    }

    #[test]
    fn the_newest_of_several_installed_engines_counts() {
        let dir = Folder::new("several");
        let old = dir.engine("old", "1.1.0");
        let new = dir.engine("new", "1.1.2");
        let same = dir.engine("same", "1.1.2");
        assert_eq!(
            newest(vec![], vec![old, new.clone(), same], |_, _| false),
            Some(new)
        );
    }

    #[test]
    fn an_engine_that_cannot_start_is_taken_only_when_there_is_no_other() {
        let dir = Folder::new("runtime");
        let shipped = dir.engine("shipped", "1.1.2");
        let newer = dir.engine("installed", "9.0.0");
        let without = |path: &Path, _: &[u8]| path.starts_with(dir.0.join("installed"));
        let both = newest(vec![shipped.clone()], vec![newer.clone()], without);
        assert_eq!(both, Some(shipped));
        assert_eq!(newest(vec![], vec![newer.clone()], without), Some(newer));
    }

    #[test]
    fn an_engine_may_need_the_runtime() {
        let dir = Folder::new("needs");
        let engine = dir.engine("installed", "1.1.2");
        assert!(!lacks_runtime(&engine, b"KERNEL32.dll"));
        std::fs::write(engine.with_file_name(RUNTIME), "").unwrap();
        assert!(!lacks_runtime(&engine, RUNTIME.as_bytes()), "beside it");
    }

    #[test]
    fn a_version_is_three_numbers() {
        assert_eq!(leading_version(b"1.1.2"), Some([1, 1, 2]));
        assert_eq!(leading_version(b"1.0.0f1"), Some([1, 0, 0]));
        assert_eq!(leading_version(b"10.20.30 started"), Some([10, 20, 30]));
        for none in ["", "1.1", "1.1.", ".1.1", "one", "99999999999.0.0"] {
            assert_eq!(leading_version(none.as_bytes()), None, "{none:?}");
        }
    }

    #[test]
    fn the_programs_own_engine_is_beside_the_library_then_beside_the_program() {
        let root = std::env::temp_dir();
        let (library, program) = (root.join("sdk").join("lib"), root.join("program"));
        assert_eq!(
            shipped([Some(library), Some(program)]),
            [root.join("sdk").join(EXE), root.join(EXE)]
        );
        // Not the current directory.
        assert!(shipped([Some("lib".into()), None]).is_empty());
    }

    #[test]
    fn a_bundle_may_have_the_engine_in_three_folders() {
        let contents = std::env::temp_dir().join("My App.app").join("Contents");
        let places = ["MacOS", "Helpers", "Frameworks"].map(|d| contents.join(d).join(EXE));
        for binary in ["MacOS/My App", "Frameworks/libwipper_sdk.dylib"] {
            let found = shipped([Some(contents.join(binary)), None]);
            assert!(places.iter().all(|p| found.contains(p)), "{found:?}");
        }
    }

    /// `WIPPER_SDK_ENGINES`: the Engines, as in `PATH`; `WIPPER_SDK_ENGINE_VERSION`: "1.1.2".
    #[test]
    #[ignore = "for the Engines of a release package, when it is made"]
    fn the_packed_engine_tells_its_version() {
        let expected = std::env::var("WIPPER_SDK_ENGINE_VERSION").unwrap();
        let expected = leading_version(expected.as_bytes()).unwrap();
        let engines = std::env::var_os("WIPPER_SDK_ENGINES").unwrap();
        for engine in std::env::split_paths(&engines) {
            let bytes = std::fs::read(&engine).unwrap();
            assert_eq!(version(&bytes), Some(expected), "{}", engine.display());
        }
    }
}
