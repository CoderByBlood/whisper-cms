//! Changing references so that being killed meanwhile does not stop the next change.
//!
//! `gix`, like Git, makes the file `<reference>.lock` while it changes a reference, and whoever is
//! killed then leaves it, so that every later change is refused. Such a file does not say whose it
//! is, and another program, such as the administrator's `git`, may be using it right now. So what is
//! about to be changed is recorded first, in a file of `.git/whisper/references` that the operating
//! system keeps locked for as long as this process lives. A record that is not locked and names
//! something is that of a process that was killed, and only the lock files of what it names are
//! removed; and none while another process is changing references, which may have made them since.

use std::fs::{self, File};
use std::io::{self, Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};

use application::repository::GitError;

use crate::{GixRepository, io_error};

/// What any change of references may lock besides them.
const PACKED: &str = "packed-refs";

/// Runs `change`, which changes the references `names` of `clone`, with a record of them, after
/// removing the lock files that killed processes left.
pub fn changing<T>(
    clone: &GixRepository,
    names: impl Iterator<Item = String>,
    change: impl FnOnce() -> Result<T, GitError>,
) -> Result<T, GitError> {
    let git = clone.repository.git_dir();
    let folder = git.join("whisper").join("references");
    let names = names.fold(format!("{PACKED}\n"), |names, name| names + &name + "\n");
    let record = begin(git, &folder, &names).map_err(io_error(&folder))?;
    let changed = change();
    // A record that stays names no lock file that is there, so it does no harm.
    let _ = record.set_len(0);
    changed
}

/// Writes `names` to a record in `folder` that is locked until it is closed. One process at a time
/// does this, for no longer than it takes.
fn begin(git: &Path, folder: &Path, names: &str) -> io::Result<File> {
    let gate = fs::create_dir_all(folder)
        .and_then(|()| open(&folder.join("lock")))
        .and_then(|gate| gate.lock().map(|()| gate));
    gate.and_then(|_gate| {
        free_record(git, folder).and_then(|mut record| {
            record
                .write_all(names.as_bytes())
                .and_then(|()| record.sync_all())
                .map(|()| record)
        })
    })
}

/// An empty record that this process has locked.
fn free_record(git: &Path, folder: &Path) -> io::Result<File> {
    let path = |number: usize| folder.join(number.to_string());
    let existing: Vec<PathBuf> = (0..usize::MAX)
        .map(path)
        .take_while(|path| path.exists())
        .collect();
    let free: Vec<File> = existing
        .iter()
        .filter_map(|path| locked(path).ok())
        .collect();
    let alone = free.len() == existing.len();
    free.into_iter()
        .map(|record| emptied(git, record, alone))
        // All are looked at, so that nothing stays of any killed process.
        .collect::<io::Result<Vec<_>>>()
        .and_then(|records| {
            let record = records.into_iter().flatten().next();
            record.map_or_else(|| locked(&path(existing.len())), Ok)
        })
}

/// `record` without what it names, whose lock files are removed; `None` if it names something and
/// this process is not `alone`.
fn emptied(git: &Path, mut record: File, alone: bool) -> io::Result<Option<File>> {
    let mut names = String::new();
    record.read_to_string(&mut names).and_then(|_| {
        if names.is_empty() {
            return Ok(Some(record));
        }
        if !alone {
            return Ok(None);
        }
        // Nothing was changed yet if the last name was not written whole.
        let mut whole = names
            .split_inclusive('\n')
            .filter_map(|line| line.strip_suffix('\n'));
        whole
            .try_for_each(|name| remove(&git.join(format!("{name}.lock"))))
            .and_then(|()| record.set_len(0))
            .and_then(|()| record.rewind())
            .map(|()| Some(record))
    })
}

/// Removes the file at `path`, if there is one.
fn remove(path: &Path) -> io::Result<()> {
    fs::remove_file(path).or_else(|error| {
        Some(error)
            .filter(|error| error.kind() != io::ErrorKind::NotFound)
            .map_or(Ok(()), Err)
    })
}

/// The file at `path`, made if need be.
pub fn open(path: &Path) -> io::Result<File> {
    File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
}

/// The file at `path`, locked by this process; an error if another has it.
fn locked(path: &Path) -> io::Result<File> {
    open(path).and_then(|file| file.try_lock().map(|()| file).map_err(io::Error::from))
}
