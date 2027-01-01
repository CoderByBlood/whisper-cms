//! Where the local settings file is by default, per platform (research R7).

use std::ffi::OsString;
use std::path::PathBuf;

/// The platform families with different default locations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// macOS.
    MacOs,
    /// Windows.
    Windows,
    /// Linux and other Unix-like systems.
    Other,
}

/// The platform this program was built for, chosen at compile time.
#[cfg(target_os = "macos")]
const CURRENT: Platform = Platform::MacOs;
#[cfg(windows)]
const CURRENT: Platform = Platform::Windows;
#[cfg(not(any(target_os = "macos", windows)))]
const CURRENT: Platform = Platform::Other;

impl Platform {
    /// The platform this program was built for.
    #[must_use]
    pub const fn current() -> Self {
        CURRENT
    }
}

/// The environment variable `name`, read through `var`, as a path; an empty one counts as unset.
fn path_in(var: &impl Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    var(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The folder in which `WhisperCMS` keeps the protection keys of this user's sites on `platform`, reading
/// environment variables through `var`; empty variables count as unset. `None` when the variables it needs are
/// unset, or hold a relative path (specs/088-one-key-file/research.md R1).
///
/// | Platform | Path |
/// | -------- | ---- |
/// | macOS | `$HOME/Library/Application Support/WhisperCMS/keys` |
/// | Windows | `%LOCALAPPDATA%\WhisperCMS\keys` |
/// | Other | `$XDG_DATA_HOME/whispercms/keys`, else `$HOME/.local/share/whispercms/keys` |
#[must_use]
pub fn standard_keys_folder(
    platform: Platform,
    var: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    // `has_root`, not `is_absolute`, as in [`default_settings_path`].
    let get = |name: &str| path_in(&var, name).filter(|path| path.has_root());
    match platform {
        Platform::MacOs => get("HOME").map(|home| {
            home.join("Library")
                .join("Application Support")
                .join("WhisperCMS")
        }),
        Platform::Windows => get("LOCALAPPDATA").map(|data| data.join("WhisperCMS")),
        Platform::Other => get("XDG_DATA_HOME")
            .or_else(|| get("HOME").map(|home| home.join(".local").join("share")))
            .map(|data| data.join("whispercms")),
    }
    .map(|directory| directory.join("keys"))
}

/// The default settings file on `platform`, reading environment variables through `var`; empty
/// variables count as unset. `None` when the variables it needs are unset.
///
/// | Platform | Path |
/// | -------- | ---- |
/// | macOS | `$HOME/Library/Application Support/WhisperCMS/instance.toml` |
/// | Windows | `%APPDATA%\WhisperCMS\instance.toml` |
/// | Other | `$XDG_CONFIG_HOME/whispercms/instance.toml`, else `$HOME/.config/whispercms/instance.toml` |
#[must_use]
pub fn default_settings_path(
    platform: Platform,
    var: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let get = |name: &str| path_in(&var, name);
    match platform {
        Platform::MacOs => get("HOME").map(|home| {
            home.join("Library")
                .join("Application Support")
                .join("WhisperCMS")
        }),
        Platform::Windows => get("APPDATA").map(|data| data.join("WhisperCMS")),
        // `has_root`, not `is_absolute`: a Unix path is absolute when it starts with `/`, and
        // `is_absolute` would also demand a drive letter when this runs on Windows.
        Platform::Other => get("XDG_CONFIG_HOME")
            .filter(|path| path.has_root())
            .or_else(|| get("HOME").map(|home| home.join(".config")))
            .map(|config| config.join("whispercms")),
    }
    .map(|directory| directory.join("instance.toml"))
}
