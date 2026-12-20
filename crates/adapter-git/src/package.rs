//! Placing extension packages in a site repository's working copy
//! (specs/020-extension-packages research R11, R12).
//!
//! Everything is prepared in `.git/whisper/install`, where no other program looks:
//!
//! - `lock` is locked while an install is at work. The operating system ends the lock with the
//!   process.
//! - `new` is the package that is being written. It takes its place by one rename.
//! - `old` is the package that gave way to it. `record` names its place, from before the rename that
//!   takes it away until after the one that puts the new package there. If an install stops between
//!   the two, the next one finds the place empty, and puts the old package back.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use application::extensions::{CheckError, PackagePlace, PlaceError};
use domain::extension::{EXTENSIONS_DIRECTORY, PackagePath};
use domain::repository::RepositoryPath;

use crate::GixRepository;

/// The files beside the packages that make Git keep every file of them, unchanged, and the lines
/// each has to end with: the last line that matches a path decides.
const RULES: [(&str, &[&str]); 2] = [
    (
        ".gitattributes",
        &["* -text -ident -filter !eol !working-tree-encoding"],
    ),
    (
        ".gitignore",
        &["!*", ".*", "!.gitattributes", "!.gitignore"],
    ),
];

impl PackagePlace for GixRepository {
    fn place(
        &self,
        at: &RepositoryPath,
        files: impl Iterator<Item = Result<(PackagePath, Vec<u8>), CheckError>>,
        replace: bool,
    ) -> Result<(), PlaceError> {
        let workshop = Workshop::open(self)?;
        workshop.recover()?;
        if !replace && fs::symlink_metadata(workshop.target(at)).is_ok() {
            return Err(PlaceError::Occupied);
        }
        workshop.write(files).and_then(|()| workshop.stop_at(1))?;
        let mut undo = Undo::default();
        workshop.put(at, &mut undo).inspect_err(|_| {
            if self.options.interrupt_after.is_none() {
                // What cannot be put back now, the next install puts back.
                let _ = workshop.recover();
                undo.run();
            }
        })
    }

    fn recover(&self) -> Result<bool, PlaceError> {
        // Nothing is made in a repository in which no package was ever placed.
        if Workshop::of(self).folder.exists() {
            Workshop::open(self)?.recover()
        } else {
            Ok(false)
        }
    }

    fn unfinished(&self) -> Result<Option<RepositoryPath>, PlaceError> {
        Workshop::of(self).waiting()
    }
}

/// The folder in which packages are prepared.
#[derive(Debug)]
struct Workshop<'a> {
    clone: &'a GixRepository,
    folder: PathBuf,
    /// Keeps the lock as long as this is there.
    _lock: Option<File>,
}

impl<'a> Workshop<'a> {
    /// The folder of `clone`, without entering it.
    fn of(clone: &'a GixRepository) -> Self {
        Self {
            clone,
            folder: clone.repository.git_dir().join("whisper").join("install"),
            _lock: None,
        }
    }

    /// The folder of `clone`, for this install alone.
    fn open(clone: &'a GixRepository) -> Result<Self, PlaceError> {
        let workshop = Self::of(clone);
        fs::create_dir_all(&workshop.folder).map_err(failed(&workshop.folder))?;
        let path = workshop.folder.join("lock");
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .and_then(|file| file.try_lock().map(|()| file).map_err(io::Error::from))
            .map_err(failed(&path))?;
        Ok(Self {
            _lock: Some(lock),
            ..workshop
        })
    }

    fn new_package(&self) -> PathBuf {
        self.folder.join("new")
    }

    fn old_package(&self) -> PathBuf {
        self.folder.join("old")
    }

    fn record(&self) -> PathBuf {
        self.folder.join("record")
    }

    /// Where the package at `at` is in the working copy.
    fn target(&self, at: &RepositoryPath) -> PathBuf {
        let parts = at.as_str().split('/');
        parts.fold(self.clone.path.clone(), |path, part| path.join(part))
    }

    /// Ends an install after `step` of its steps, as a crash would, when a test asked for that.
    fn stop_at(&self, step: usize) -> Result<(), PlaceError> {
        if self.clone.options.interrupt_after == Some(step) {
            return Err(PlaceError::Io {
                path: self.folder.clone(),
                reason: format!("stopped after step {step}"),
            });
        }
        Ok(())
    }

    /// The place of a package that was taken away and whose place is empty.
    fn waiting(&self) -> Result<Option<RepositoryPath>, PlaceError> {
        let record = self.record();
        if !self.old_package().exists() || !record.exists() {
            return Ok(None);
        }
        let text = fs::read_to_string(&record).map_err(failed(&record))?;
        RepositoryPath::new(text.trim_end())
            .map(|at| Some(at).filter(|at| fs::symlink_metadata(self.target(at)).is_err()))
            .map_err(|_| PlaceError::Io {
                path: record,
                reason: format!(
                    "an install was interrupted, and this does not say of which extension; move \
                     `{}` to its place, and delete this file",
                    self.old_package().display()
                ),
            })
    }

    /// As [`PackagePlace::recover`].
    fn recover(&self) -> Result<bool, PlaceError> {
        let waiting = self.waiting()?;
        if let Some(at) = &waiting {
            let target = self.target(at);
            target
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::rename(self.old_package(), &target))
                .map_err(failed(&target))?;
        }
        remove(&self.record())
            .and_then(|()| remove(&self.old_package()))
            .and_then(|()| remove(&self.new_package()))
            .map(|()| waiting.is_some())
    }

    /// Writes `files` to the new package.
    fn write(
        &self,
        mut files: impl Iterator<Item = Result<(PackagePath, Vec<u8>), CheckError>>,
    ) -> Result<(), PlaceError> {
        let folder = self.new_package();
        let mut write = |file: Result<(PackagePath, Vec<u8>), CheckError>| {
            let (path, bytes) = file.map_err(PlaceError::Source)?;
            let path = path
                .as_str()
                .split('/')
                .fold(folder.clone(), |path, part| path.join(part));
            path.parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&path, &bytes))
                .map_err(failed(&path))
        };
        let written = fs::create_dir(&folder)
            .map_err(failed(&folder))
            .and_then(|()| files.try_for_each(&mut write));
        if written.is_err() {
            let _ = fs::remove_dir_all(&folder);
        }
        written
    }

    /// Moves the new package to `at`, with the rules for Git beside it, and notes in `undo` what
    /// has to be taken back if it fails.
    fn put(&self, at: &RepositoryPath, undo: &mut Undo) -> Result<(), PlaceError> {
        let target = self.target(at);
        let extensions = self.clone.path.join(EXTENSIONS_DIRECTORY);
        undo.create(&extensions)?;
        for (name, lines) in RULES {
            undo.end_with(&extensions.join(name), lines)?;
        }
        target
            .parent()
            .map_or(Ok(()), |parent| undo.create(parent))?;
        self.stop_at(2)?;
        if fs::symlink_metadata(&target).is_ok() {
            let record = self.record();
            File::create(&record)
                .and_then(|mut file| {
                    file.write_all(format!("{at}\n").as_bytes())
                        .and_then(|()| file.sync_all())
                })
                .map_err(failed(&record))
                .and_then(|()| self.stop_at(3))
                .and_then(|()| fs::rename(&target, self.old_package()).map_err(failed(&target)))
                .and_then(|()| self.stop_at(4))?;
        }
        fs::rename(self.new_package(), &target)
            .map_err(failed(&target))
            .and_then(|()| self.stop_at(5))?;
        // The new package is in its place. What cannot be cleared away now, the next install does.
        let _ = self.recover();
        Ok(())
    }
}

/// What an install changed in the working copy before the package was in its place.
#[derive(Debug, Default)]
struct Undo {
    folders: Vec<PathBuf>,
    files: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Undo {
    /// Creates `folder`, unless it is there.
    fn create(&mut self, folder: &Path) -> Result<(), PlaceError> {
        not_a_link(folder)?;
        if !folder.is_dir() {
            fs::create_dir(folder).map_err(failed(folder))?;
            self.folders.push(folder.to_path_buf());
        }
        Ok(())
    }

    /// Makes the file at `path` end with `lines`, keeping what is in it.
    fn end_with(&mut self, path: &Path, lines: &[&str]) -> Result<(), PlaceError> {
        not_a_link(path)?;
        let before = match fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(failed(path)(error)),
        };
        let mut bytes = before.clone().unwrap_or_default();
        let last = bytes
            .trim_ascii_end()
            .rsplit(|byte| *byte == b'\n')
            .map(<[u8]>::trim_ascii_end);
        if last
            .take(lines.len())
            .eq(lines.iter().rev().map(|line| line.as_bytes()))
        {
            return Ok(());
        }
        if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            bytes.push(b'\n');
        }
        bytes.extend(
            lines
                .iter()
                .flat_map(|line| [line.as_bytes(), b"\n"].concat()),
        );
        self.files.push((path.to_path_buf(), before));
        fs::write(path, bytes).map_err(failed(path))
    }

    /// Takes everything back, as far as that is possible.
    fn run(self) {
        for (path, before) in self.files {
            let _ = match before {
                Some(bytes) => fs::write(&path, bytes),
                None => fs::remove_file(&path),
            };
        }
        for folder in self.folders.iter().rev() {
            let _ = fs::remove_dir(folder);
        }
    }
}

/// Refuses a link at `path`, through which something outside the working copy would be written.
fn not_a_link(path: &Path) -> Result<(), PlaceError> {
    if path.is_symlink() {
        return Err(PlaceError::Io {
            path: path.to_path_buf(),
            reason: "it is a link, which is not followed".to_owned(),
        });
    }
    Ok(())
}

/// Removes the folder or file at `path`, if there is one.
fn remove(path: &Path) -> Result<(), PlaceError> {
    fs::remove_dir_all(path)
        .or_else(|_| fs::remove_file(path))
        .or_else(|error| {
            Some(error)
                .filter(|error| error.kind() != io::ErrorKind::NotFound)
                .map_or(Ok(()), Err)
        })
        .map_err(failed(path))
}

/// The error of the file system at `path`, for `map_err`: a lock that another process has says that
/// its install is at work.
fn failed(path: &Path) -> impl FnOnce(io::Error) -> PlaceError {
    let path = path.to_path_buf();
    move |error| match error.kind() {
        io::ErrorKind::WouldBlock => PlaceError::Busy,
        _ => PlaceError::Io {
            path,
            reason: error.to_string(),
        },
    }
}
