//! What a server has to remember that is not in Git: so far only up to where its plugins were told of changed content
//! (specs/039-live-content-updates research R14). It is authoritative, one record, and has one writer, so it is a small
//! file. Feature 57 takes it over into its own engine, and nothing else may be put here until then.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use application::live::{Told, ToldError, ToldStore};
use domain::configuration::EnvironmentName;
use domain::repository::CommitId;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// The version of what is in the file. A later one migrates forward only.
const SCHEMA: u32 = 1;

/// The file, and the name that it has until it is whole.
const FILE: &str = "told.toml";
const UNFINISHED: &str = "told.toml.new";

/// What an operator who opens the file has to know.
const ABOUT: &str = "# WhisperCMS writes this: up to where the plugins of this server were told of changed content.\n";

/// The note of one server, in a file that only its owner can read. To back it up, copy its folder; to restore it, put the
/// copy back while no server runs. Without it, plugins are not told what changed while the server did not run.
#[derive(Clone, Debug)]
pub struct FileTold {
    folder: PathBuf,
}

/// The file.
#[derive(Serialize, Deserialize)]
struct Written {
    schema: u32,
    environment: String,
    commit: String,
    moment: String,
}

/// What every version of the file has.
#[derive(Deserialize)]
struct Version {
    schema: u32,
}

impl FileTold {
    /// The note in `folder`, which is made when something is written.
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// Writes `text` under another name, waits until the disk has it, and gives it the right name.
    fn replace(&self, text: &str) -> io::Result<()> {
        let unfinished = self.folder.join(UNFINISHED);
        private_folder(&self.folder)
            .and_then(|()| private_file(&unfinished))
            .and_then(|mut file| { file.write_all(text.as_bytes()) }.and_then(|()| file.sync_all()))
            .and_then(|()| fs::rename(&unfinished, self.folder.join(FILE)))
            .and_then(|()| sync_folder(&self.folder))
    }
}

fn damaged(reason: impl std::error::Error) -> ToldError {
    ToldError::Damaged {
        reason: reason.to_string(),
    }
}

/// What the `text` of the file says.
fn told(text: &str) -> Result<Told, ToldError> {
    let version: Version = toml::from_str(text).map_err(damaged)?;
    if version.schema > SCHEMA {
        return Err(ToldError::Newer {
            found: version.schema,
            known: SCHEMA,
        });
    }
    let written: Written = toml::from_str(text).map_err(damaged)?;
    let environment = EnvironmentName::new(&written.environment).map_err(damaged)?;
    let commit = CommitId::parse(&written.commit).map_err(damaged)?;
    let moment: Timestamp = written.moment.parse().map_err(damaged)?;
    Ok(Told {
        environment,
        commit,
        moment,
    })
}

impl ToldStore for FileTold {
    fn read(&self) -> Result<Option<Told>, ToldError> {
        match fs::read(self.folder.join(FILE)) {
            Ok(bytes) => { String::from_utf8(bytes).map_err(damaged) }
                .and_then(|text| told(&text))
                .map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(ToldError::Unusable {
                reason: error.to_string(),
            }),
        }
    }

    fn write(&self, told: &Told) -> Result<(), ToldError> {
        let written = Written {
            schema: SCHEMA,
            environment: told.environment.to_string(),
            commit: told.commit.to_string(),
            moment: told.moment.to_string(),
        };
        { toml::to_string(&written).map_err(io::Error::other) }
            .and_then(|text| self.replace(&format!("{ABOUT}{text}")))
            .map_err(|error| ToldError::Unusable {
                reason: format!("{}: {error}", self.folder.display()),
            })
    }
}

/// Makes `folder` and its parents; only its owner can open it.
#[cfg(unix)]
fn private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::create_dir_all(folder)
        .and_then(|()| fs::set_permissions(folder, fs::Permissions::from_mode(0o700)))
}

/// Makes `folder` and its parents, with the access rights of the site directory.
#[cfg(not(unix))]
fn private_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

/// An empty file at `path`, whatever an end in the middle left there, that only its owner can read.
fn private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Waits until the disk has the new name in `folder`.
#[cfg(unix)]
fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder).and_then(|folder| folder.sync_all())
}

/// Windows makes a new name durable without this, and cannot open a folder as a file.
#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the same signature as the Unix function it stands in for"
)]
fn sync_folder(_: &Path) -> io::Result<()> {
    Ok(())
}
