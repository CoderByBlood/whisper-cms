//! A temporary home and working directory for the `validate` and `init` process tests, so no test
//! reads or writes the real user's files.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use adapter_config::{Platform, default_settings_path};
use tempfile::TempDir;

use crate::process::command;

/// A temporary directory holding `home/` (`HOME`, `APPDATA`, and `XDG_CONFIG_HOME` point into
/// it) and `work/`, the working directory of each command.
pub struct Sandbox {
    /// Kept so the directory is removed when the sandbox is dropped.
    _temporary: TempDir,
    /// The directory's canonical path, as the working directory reports it (on macOS, temporary
    /// directories are reached through a link).
    root: PathBuf,
}

impl Sandbox {
    /// A new, empty sandbox.
    pub fn new() -> std::io::Result<Self> {
        let temporary = tempfile::tempdir()?;
        // Canonical paths on Windows take the `\\?\` form, which the working directory does not.
        let root = if cfg!(windows) {
            temporary.path().to_path_buf()
        } else {
            std::fs::canonicalize(temporary.path())?
        };
        std::fs::create_dir(root.join("home"))?;
        std::fs::create_dir(root.join("work"))?;
        Ok(Self {
            _temporary: temporary,
            root,
        })
    }

    /// The temporary home directory.
    pub fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// The working directory.
    pub fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    /// The location variables, all inside the sandbox.
    fn locations(&self) -> Vec<(&'static str, String)> {
        let home = self.home();
        vec![
            ("HOME", home.display().to_string()),
            ("APPDATA", home.join("AppData").display().to_string()),
            ("XDG_CONFIG_HOME", home.join("config").display().to_string()),
            (
                "GIT_CONFIG_GLOBAL",
                home.join(".gitconfig").display().to_string(),
            ),
        ]
    }

    /// The default settings file for these locations.
    pub fn default_settings(&self) -> Option<PathBuf> {
        let locations = self.locations();
        default_settings_path(Platform::current(), |name| {
            locations
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        })
    }

    /// Runs `whisper args` in the working directory with the sandbox's locations and `env`.
    pub fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Output, String> {
        self.run_with(args, env, true)
    }

    /// Runs `whisper args` in the working directory with only `env`: no home at all.
    pub fn run_homeless(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Output, String> {
        self.run_with(args, env, false)
    }

    fn run_with(
        &self,
        args: &[&str],
        env: &[(&str, &str)],
        with_home: bool,
    ) -> Result<Output, String> {
        let locations = self.locations();
        let mut all: Vec<(&str, &str)> = if with_home {
            locations.iter().map(|(k, v)| (*k, v.as_str())).collect()
        } else {
            Vec::new()
        };
        all.extend(env.iter().copied());
        command(args, &all)
            .current_dir(self.work())
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())
    }
}

/// `path` as text, for command arguments.
pub fn arg(path: &Path) -> String {
    path.display().to_string()
}
