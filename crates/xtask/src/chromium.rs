//! The one Chromium that checks pages (specs/032-default-theme/research.md R14): a named build, fetched
//! once for each user and kept outside the repository, so that no other branch or feature fetches it again.
//! It is not installed, and changes no other browser.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::commands::printed;
use crate::runner::ToolRunner;

/// The build that is used. To change it, put the SHA-256 of its archives into [`ARCHIVES`].
pub const CHROMIUM_BUILD: &str = "1782365";

/// Where the Chromium project publishes its builds.
const SOURCE: &str = "https://storage.googleapis.com/chromium-browser-snapshots";

/// Names an installed Chromium to use instead, for systems that the project publishes no build for.
const VARIABLE: &str = "WHISPER_CHROMIUM";

/// The archive of a system.
struct Archive {
    /// The names that Rust has for the system and its processor.
    system: (&'static str, &'static str),
    /// What its folder in the cache is called.
    folder: &'static str,
    /// Where it is below [`SOURCE`], with the build between.
    path: (&'static str, &'static str),
    sha256: &'static str,
    /// The program within the archive.
    program: &'static str,
}

const MAC_PROGRAM: &str = "chrome-mac/Chromium.app/Contents/MacOS/Chromium";

const ARCHIVES: [Archive; 3] = [
    Archive {
        system: ("macos", "aarch64"),
        folder: "mac-arm64",
        path: ("Mac_Arm", "chrome-mac.zip"),
        sha256: "7b4e04dcb8020a25ca6ea38e98e2c247c0cee4fef99a511fc4fb8ba46e308f28",
        program: MAC_PROGRAM,
    },
    Archive {
        system: ("macos", "x86_64"),
        folder: "mac-x64",
        path: ("Mac", "chrome-mac.zip"),
        sha256: "addad9344ab595ff81d3e3a0f08a5f039435021aa1ffdec52329cbe48152d869",
        program: MAC_PROGRAM,
    },
    Archive {
        system: ("linux", "x86_64"),
        folder: "linux-x64",
        path: ("Linux_x64", "chrome-linux.zip"),
        sha256: "f0704c1ae4f70b50443d9b3aaa7f7c4552a79ae203d733de7348848a7a4a75e9",
        program: "chrome-linux/chrome",
    },
];

/// The machine that Chromium runs on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    /// The system, as [`std::env::consts::OS`] names it.
    pub system: String,
    /// The processor, as [`std::env::consts::ARCH`] names it.
    pub processor: String,
    /// The installed Chromium to use, of `WHISPER_CHROMIUM`.
    pub chromium: Option<PathBuf>,
    /// The folder in which the user's programs keep what they can fetch again.
    pub cache: Option<PathBuf>,
}

impl Machine {
    /// The machine that has the environment `variable` reads, with `system` and `processor`.
    #[must_use]
    pub fn new(system: &str, processor: &str, variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let path = |name: &str| {
            let value = variable(name).filter(|value| !value.is_empty());
            value.map(PathBuf::from)
        };
        let cache = if system == "macos" {
            path("HOME").map(|home| home.join("Library/Caches"))
        } else {
            path("XDG_CACHE_HOME").or_else(|| path("HOME").map(|home| home.join(".cache")))
        };
        Self {
            system: system.to_owned(),
            processor: processor.to_owned(),
            chromium: path(VARIABLE),
            cache,
        }
    }

    /// This machine.
    #[must_use]
    pub fn this() -> Self {
        Self::new(std::env::consts::OS, std::env::consts::ARCH, |name| {
            std::env::var_os(name)
        })
    }
}

/// The program of Chromium on `machine`: the one that it names, else the pinned build, which is fetched
/// unless it is there.
///
/// # Errors
///
/// What to do on a machine for which there is none, or why it could not be fetched. Nothing is kept of an
/// archive that is not whole or not the one that was pinned.
pub fn chromium<R: ToolRunner>(machine: &Machine, runner: &R) -> Result<PathBuf, String> {
    if let Some(named) = &machine.chromium {
        let there = named.is_file().then(|| named.clone());
        return there.ok_or_else(|| format!("{VARIABLE} names no file: {}", named.display()));
    }
    let system = (machine.system.as_str(), machine.processor.as_str());
    let known = ARCHIVES.iter().find(|archive| archive.system == system);
    let (Some(archive), Some(cache)) = (known, &machine.cache) else {
        return Err(format!(
            "there is no Chromium to fetch for {} on {}, or no folder to keep it in; install Chromium, \
             for example with `apt-get install chromium`, and name its program in {VARIABLE}",
            system.0, system.1
        ));
    };
    let builds = cache.join("whispercms-dev/chromium").join(CHROMIUM_BUILD);
    let folder = builds.join(archive.folder);
    let program = folder.join(archive.program);
    if program.is_file() {
        return Ok(program);
    }
    // Under another name until all of it is there: a fetch that was stopped leaves no half of a Chromium.
    let partial = builds.join(format!("{}.{}", archive.folder, std::process::id()));
    let fetched = fs::create_dir_all(&partial)
        .map_err(|error| failed(&partial, &error))
        .and_then(|()| fetch(archive, &partial, runner))
        .and_then(|()| {
            // Another run may have been first.
            let moved = fs::rename(partial.join("whole"), &folder);
            moved
                .or_else(|error| program.is_file().then_some(()).ok_or(error))
                .map_err(|error| failed(&folder, &error))
        });
    // What is left of it is of no use, and is not in the way.
    let _ = fs::remove_dir_all(&partial);
    fetched.map(|()| program)
}

fn failed(path: &Path, error: &io::Error) -> String {
    format!("{}: {error}", path.display())
}

/// Fetches `archive` into the folder `partial`, checks it, and unpacks it to `whole` there.
fn fetch<R: ToolRunner>(archive: &Archive, partial: &Path, runner: &R) -> Result<(), String> {
    let (below, name) = archive.path;
    let from = format!("{SOURCE}/{below}/{CHROMIUM_BUILD}/{name}");
    let run = |program: &str, args: &[&str]| {
        printed(runner.run(program, args, partial))
            .map_err(|said| format!("`{program} {}` failed:\n{said}", args.join(" ")))
    };
    let quiet = ["--fail", "--location", "--silent", "--show-error"];
    let to = ["--retry", "2", "--output", "archive.zip", &from];
    run("curl", &[&quiet[..], &to].concat())?;
    let sum = run("shasum", &["-a", "256", "archive.zip"])?;
    let sum = sum.split_whitespace().next().unwrap_or_default();
    if sum != archive.sha256 {
        return Err(format!(
            "{from} is not the archive that was pinned: its SHA-256 is {sum}, not {}",
            archive.sha256
        ));
    }
    run("unzip", &["-q", "archive.zip", "-d", "whole"])?;
    let whole = partial.join("whole").join(archive.program).is_file();
    let missing = || format!("{from} has no {}", archive.program);
    whole.then_some(()).ok_or_else(missing)
}
