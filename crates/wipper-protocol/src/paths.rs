//! The folders Wipper keeps its files in, per operating system.
//!
//! | | Windows | macOS |
//! |---|---|---|
//! | settings, plugins, passwords ([`roaming`]) | `%APPDATA%` | `~/Library/Application Support` |
//! | requests, catalog ([`local`]) | `%LOCALAPPDATA%` | `~/Library/Application Support` |
//! | recordings ([`videos`]) | `%USERPROFILE%\Videos` | `~/Movies` |
//!
//! Each caller adds `Wipper` (and its own folder) to these.

use std::path::PathBuf;

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// Where the user's own settings go.
pub fn roaming() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = home().map(|h| h.join("Library").join("Application Support"));
    base.unwrap_or_else(std::env::temp_dir)
}

/// Where this computer's working files go.
pub fn local() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = home().map(|h| h.join("Library").join("Application Support"));
    base.unwrap_or_else(std::env::temp_dir)
}

/// The user's videos folder.
pub fn videos() -> PathBuf {
    let home = home().unwrap_or_default();
    if cfg!(target_os = "macos") {
        home.join("Movies")
    } else {
        home.join("Videos")
    }
}

/// Unix: the file the Engine holds an exclusive `flock` on while it runs (the named mutex of
/// Windows, `mutex`), one per user (the temporary folder is the user's own on macOS).
pub fn lock(mutex: &str) -> PathBuf {
    let name: String = mutex
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    std::env::temp_dir().join(format!("{name}.lock"))
}
