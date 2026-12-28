//! What all notes share: one small file with a version, which is replaced whole.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use application::note::NoteError;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The version of what is in a file. A later one migrates forward only.
const SCHEMA: u32 = 1;

/// A file that only its owner can read.
#[derive(Clone, Debug)]
pub struct Note {
    folder: PathBuf,
    /// Its name.
    file: &'static str,
    /// What an operator who opens it has to know.
    about: &'static str,
}

/// The file with `T`.
#[derive(Serialize)]
struct Written<'a, T> {
    schema: u32,
    #[serde(flatten)]
    noted: &'a T,
}

/// What every version of the file has.
#[derive(Deserialize)]
struct Version {
    schema: u32,
}

/// That a file is not what was written, for this `reason`.
pub fn damaged(reason: impl std::error::Error) -> NoteError {
    NoteError::Damaged {
        reason: reason.to_string(),
    }
}

impl Note {
    /// The note `file` in `folder`, which is made when something is written. It says what it is `about`.
    pub const fn new(folder: PathBuf, file: &'static str, about: &'static str) -> Self {
        Self {
            folder,
            file,
            about,
        }
    }

    /// What was written last, if anything was.
    pub fn read<T: DeserializeOwned>(&self) -> Result<Option<T>, NoteError> {
        match fs::read(self.folder.join(self.file)) {
            Ok(bytes) => { String::from_utf8(bytes).map_err(damaged) }
                .and_then(|text| parsed(&text))
                .map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(NoteError::Unusable {
                reason: error.to_string(),
            }),
        }
    }

    /// Writes `noted` instead of what is there.
    pub fn write<T: Serialize>(&self, noted: &T) -> Result<(), NoteError> {
        let written = Written {
            schema: SCHEMA,
            noted,
        };
        { toml::to_string(&written).map_err(io::Error::other) }
            .and_then(|text| {
                self.replace(&format!(
                    "# WhisperCMS writes this: {}.\n{text}",
                    self.about
                ))
            })
            .map_err(|error| NoteError::Unusable {
                reason: format!("{}: {error}", self.folder.display()),
            })
    }

    /// Writes `text` under another name, waits until the disk has it, and gives it the right name.
    fn replace(&self, text: &str) -> io::Result<()> {
        let unfinished = self.folder.join(format!("{}.new", self.file));
        private_folder(&self.folder)
            .and_then(|()| private_file(&unfinished))
            .and_then(|mut file| { file.write_all(text.as_bytes()) }.and_then(|()| file.sync_all()))
            .and_then(|()| fs::rename(&unfinished, self.folder.join(self.file)))
            .and_then(|()| sync_folder(&self.folder))
    }
}

/// What the `text` of a file says.
fn parsed<T: DeserializeOwned>(text: &str) -> Result<T, NoteError> {
    let version: Version = toml::from_str(text).map_err(damaged)?;
    if version.schema > SCHEMA {
        return Err(NoteError::Newer {
            found: version.schema,
            known: SCHEMA,
        });
    }
    toml::from_str(text).map_err(damaged)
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
