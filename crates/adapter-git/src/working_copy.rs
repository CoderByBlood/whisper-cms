//! Writing the working copy from a commit's tree, without filters, attributes, hooks, or links
//! (research R6).
//!
//! The index is the record of what the working copy holds: an update compares it with the target
//! commit's tree, deletes the files that left, writes the files that are new or changed, each
//! through a temporary file and a rename, and then rebuilds the index from the tree. Before it
//! changes any file it records the target in `.git/whisper/checkout`, and removes the record only
//! once the index is written, so an interrupted update is finished by the next one. The commit
//! the working copy holds is kept in `.git/whisper/working-copy`.
//!
//! The index also has the size and the times of each file that an update found to be its blob, as Git's
//! own has. The next update reads only the files of which these differ
//! (specs/039-live-content-updates research R19).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use application::repository::{GitError, WorkingFiles};
use domain::repository::{
    CommitId, IntegrityProblem, RepositoryPath, UncommittedChange, WorkingCopyUpdate,
};
use gix::bstr::{BString, ByteSlice};
use gix::index::entry::{Mode, Stat, stat};
use gix::index::fs::Metadata;

use crate::branches::{checked_out, object_id};
use crate::locked::Locked;
use crate::references::open;
use crate::{GixRepository, damaged, io_error};

/// A tracked path's blob and mode.
type Entries = BTreeMap<BString, (gix::ObjectId, Mode)>;

/// The size and the times that tracked paths had when their content was their blob.
type Stats = BTreeMap<BString, Stat>;

/// The record of an update in progress.
fn record(clone: &GixRepository) -> PathBuf {
    clone.repository.git_dir().join("whisper").join("checkout")
}

/// The file naming the commit the working copy holds.
fn held(clone: &GixRepository) -> PathBuf {
    clone
        .repository
        .git_dir()
        .join("whisper")
        .join("working-copy")
}

/// The commit a record file names, if it exists and names one.
fn read_commit(path: &Path) -> Option<CommitId> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| CommitId::parse(text.trim()).ok())
}

/// The target of an interrupted update, if one was interrupted.
pub fn unfinished(clone: &GixRepository) -> Option<CommitId> {
    read_commit(&record(clone))
}

/// The tracked entries of `index`, without submodules.
fn entries(index: &gix::index::State) -> Entries {
    index
        .entries()
        .iter()
        .filter(|entry| entry.mode != Mode::COMMIT)
        .map(|entry| (entry.path(index).to_owned(), (entry.id, entry.mode)))
        .collect()
}

/// What `index` says of its files, without those that changed in the second in which it was written or
/// later: they can have changed again since, and look the same.
fn stats(index: &gix::index::File) -> Stats {
    let written = index.timestamp();
    { index.entries().iter() }
        .filter(|entry| !entry.stat.is_racy(written, stat::Options::default()))
        .map(|entry| (entry.path(index).to_owned(), entry.stat))
        .collect()
}

/// The size and the times of the file at `disk` now.
fn stat_of(disk: &Path) -> Option<Stat> {
    let metadata = Metadata::from_path_no_follow(disk).ok();
    metadata.and_then(|metadata| Stat::from_fs(&metadata).ok())
}

/// The path of the tracked path `path` in the working copy.
fn on_disk(clone: &GixRepository, path: &BString) -> PathBuf {
    path.split_str("/").fold(clone.path.clone(), |disk, part| {
        disk.join(part.to_str_lossy().as_ref())
    })
}

/// How the tracked files are on disk.
#[derive(Default)]
struct Found {
    /// Those whose content is not their blob.
    changed: Vec<String>,
    missing: Vec<String>,
    /// The others, as they were before their content was looked at.
    same: Stats,
}

/// How the `tracked` files are on disk. Those that are still as `known` says are not read.
fn differences(clone: &GixRepository, tracked: &Entries, known: &Stats) -> Found {
    let exactly = stat::Options {
        use_nsec: true,
        ..stat::Options::default()
    };
    let mut found = Found::default();
    for (path, (id, _)) in tracked {
        let disk = on_disk(clone, path);
        // Before the content: a change in between makes it differ from this.
        let now = stat_of(&disk);
        let is_known = now
            .zip(known.get(path))
            .is_some_and(|(now, known)| known.matches(&now, exactly));
        let name = || path.to_str_lossy().into_owned();
        if !is_known {
            match fs::read(&disk) {
                Ok(bytes) if blob_id(&bytes) == Some(*id) => {}
                Ok(_) => {
                    found.changed.push(name());
                    continue;
                }
                Err(_) => {
                    found.missing.push(name());
                    continue;
                }
            }
        }
        found.same.extend(now.map(|now| (path.clone(), now)));
    }
    found
}

/// The id of a blob holding `bytes`.
fn blob_id(bytes: &[u8]) -> Option<gix::ObjectId> {
    gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::objs::Kind::Blob, bytes).ok()
}

/// Whether the repository path `name` is under one of `under` and no part of it starts with `.`.
fn watched(name: &str, under: &[RepositoryPath]) -> bool {
    let under_one = under.iter().any(|path| {
        let path = path.as_str();
        path.is_empty()
            || name == path
            || name
                .strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
    });
    under_one && !name.split('/').any(|part| part.starts_with('.'))
}

/// The files on disk at or below the repository path `name`, as repository paths. Links count as
/// files and are never followed; a path whose kind cannot be read counts as absent, and a folder
/// that cannot be listed is an error.
fn on_disk_below(clone: &GixRepository, name: &str) -> Result<Vec<String>, GitError> {
    let disk = on_disk(clone, &BString::from(name));
    match fs::symlink_metadata(&disk) {
        Ok(metadata) if metadata.is_dir() => {
            fs::read_dir(&disk)
                .map_err(io_error(&disk))
                .and_then(|listed| {
                    // `name` is a repository path, never empty, so each child is below it.
                    listed
                        .flatten()
                        .map(|entry| {
                            let child = format!("{name}/{}", entry.file_name().to_string_lossy());
                            on_disk_below(clone, &child)
                        })
                        .collect::<Result<Vec<_>, _>>()
                        .map(|below| below.into_iter().flatten().collect())
                })
        }
        Ok(_) => Ok(vec![name.to_owned()]),
        Err(_) => Ok(Vec::new()),
    }
}

/// The uncommitted changes under `under` (specs/010-content-index research R5).
pub fn uncommitted(
    clone: &GixRepository,
    under: &[RepositoryPath],
) -> Result<Vec<UncommittedChange>, GitError> {
    let index = clone.repository.index_or_empty().map_err(damaged)?;
    let tracked = entries(&index);
    let Found {
        changed, missing, ..
    } = differences(clone, &tracked, &Stats::new());
    under
        .iter()
        .map(|path| on_disk_below(clone, path.as_str()))
        .collect::<Result<Vec<_>, _>>()
        .map(|found| {
            let added = found
                .into_iter()
                .flatten()
                .filter(|name| !tracked.contains_key(&BString::from(name.as_str())))
                .map(|path| UncommittedChange::Added { path });
            let mut all: Vec<UncommittedChange> = changed
                .into_iter()
                .map(|path| UncommittedChange::Changed { path })
                .chain(
                    missing
                        .into_iter()
                        .map(|path| UncommittedChange::Missing { path }),
                )
                .chain(added)
                .filter(|change| watched(change.path(), under))
                .collect();
            all.sort();
            all.dedup();
            all
        })
}

/// The working copy's problems: changed and missing tracked files, and an interrupted update
/// (FR-008).
pub fn problems(
    clone: &GixRepository,
    files: WorkingFiles,
) -> Result<Vec<IntegrityProblem>, GitError> {
    clone
        .repository
        .index_or_empty()
        .map_err(damaged)
        .map(|index| {
            let known = match files {
                WorkingFiles::Read => Stats::new(),
                WorkingFiles::AsRecorded => stats(&index),
            };
            let Found {
                changed, missing, ..
            } = differences(clone, &entries(&index), &known);
            changed
                .into_iter()
                .map(|path| IntegrityProblem::ChangedFile { path })
                .chain(
                    missing
                        .into_iter()
                        .map(|path| IntegrityProblem::MissingFile { path }),
                )
                .chain(
                    unfinished(clone).map(|target| IntegrityProblem::UnfinishedUpdate { target }),
                )
                .collect()
        })
}

/// Moves the working copy to the checked-out branch's commit (FR-006, FR-007).
pub fn update(clone: &GixRepository) -> Result<WorkingCopyUpdate, GitError> {
    checked_out(&clone.repository).and_then(|checked| {
        checked.map_or(Ok(WorkingCopyUpdate::Unchanged), |checked| {
            update_to(clone, checked.commit)
        })
    })
}

/// Waits until no other program changes the working copy, such as `whisper pull` beside a running server, and keeps
/// others from it until this is dropped.
fn alone(clone: &GixRepository) -> Result<Locked, GitError> {
    let path = record(clone).with_extension("lock");
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| open(&path))
        .and_then(Locked::wait_for)
        .map_err(io_error(&path))
}

/// Moves the working copy to `target`.
fn update_to(clone: &GixRepository, target: CommitId) -> Result<WorkingCopyUpdate, GitError> {
    // Nobody waits or writes when there is nothing to do.
    if planned(clone, &target)?.is_none() {
        return Ok(WorkingCopyUpdate::Unchanged);
    }
    alone(clone).and_then(|_alone| {
        // Whoever was first may have done it.
        planned(clone, &target).and_then(|plan| {
            plan.map_or(Ok(WorkingCopyUpdate::Unchanged), |plan| {
                carry_out(clone, target, plan)
            })
        })
    })
}

/// What an update has to do.
struct Plan {
    /// Whether an earlier one was interrupted.
    interrupted: bool,
    /// What the working copy has.
    before: Entries,
    /// What is known about these files.
    known: Stats,
    /// What it is to have.
    after: Entries,
    /// The same, as the index is written.
    index: gix::index::File,
}

/// Forgets which commit the working copy holds if that is `commit`, to which the checked-out branch is about to be
/// moved. Until the next update nothing then says that the working copy is as it should be.
pub fn forget(clone: &GixRepository, commit: &CommitId) -> Result<(), GitError> {
    let path = held(clone);
    let known = read_commit(&path).filter(|known| known == commit);
    known.map_or(Ok(()), |_| fs::remove_file(&path).map_err(io_error(&path)))
}

/// What is to be done until the working copy has `target`; `None` if it was already brought to it. If it is different by
/// now, somebody else is changing it: Git, for one, writes the files and its index before it moves the branch.
fn planned(clone: &GixRepository, target: &CommitId) -> Result<Option<Plan>, GitError> {
    let repository = &clone.repository;
    let interrupted = unfinished(clone).is_some();
    if !interrupted && read_commit(&held(clone)).as_ref() == Some(target) {
        return Ok(None);
    }
    let old = repository.index_or_empty().map_err(damaged)?;
    let index = repository
        .find_commit(object_id(target))
        .and_then(|commit| commit.tree_id())
        .map_err(damaged)
        .and_then(|tree| repository.index_from_tree(&tree).map_err(damaged))?;
    Ok(Some(Plan {
        interrupted,
        before: entries(&old),
        known: stats(&old),
        after: entries(&index),
        index,
    }))
}

/// Moves the working copy to `target`, as `plan` says.
fn carry_out(
    clone: &GixRepository,
    target: CommitId,
    plan: Plan,
) -> Result<WorkingCopyUpdate, GitError> {
    let Plan {
        interrupted,
        before,
        known,
        after,
        mut index,
    } = plan;
    let Found {
        changed,
        missing,
        same,
    } = differences(clone, &before, &known);
    if !interrupted && (!changed.is_empty() || !missing.is_empty()) {
        let mut paths: Vec<String> = changed.into_iter().chain(missing).collect();
        paths.sort();
        return Err(GitError::WorkingCopyChanged { paths });
    }
    let from = read_commit(&held(clone));
    write_text(&record(clone), target.as_str())?;
    for path in before.keys().filter(|path| !after.contains_key(*path)) {
        remove(clone, path)?;
    }
    let mut written = 0;
    for (path, (id, mode)) in &after {
        if before.get(path) != Some(&(*id, *mode)) {
            if clone.options.interrupt_after == Some(written) {
                return Err(GitError::Io {
                    path: on_disk(clone, path),
                    reason: "the update was interrupted".to_owned(),
                });
            }
            write_blob(clone, path, *id, *mode)?;
            written += 1;
        }
    }
    // A file that was just written is not in it, and is read by the next update: what is seen of it now could be of
    // somebody else's change.
    for (entry, path) in index.entries_mut_with_paths() {
        let is_kept = before.get(path) == Some(&(entry.id, entry.mode));
        entry.stat = { same.get(path).copied() }
            .filter(|_| is_kept)
            .unwrap_or_default();
    }
    write_index(&clone.repository, &index)
        .and_then(|()| write_text(&held(clone), target.as_str()))
        .and_then(|()| fs::remove_file(record(clone)).map_err(io_error(&record(clone))))
        .map(|()| {
            if interrupted {
                WorkingCopyUpdate::Finished { to: target }
            } else {
                WorkingCopyUpdate::Updated { from, to: target }
            }
        })
}

/// Replaces the repository's index with `index` through a temporary file and a rename.
fn write_index(repository: &gix::Repository, index: &gix::index::File) -> Result<(), GitError> {
    let path = repository.index_path();
    let temporary = path.with_extension("whisper");
    fs::File::create(&temporary)
        .map_err(io_error(&temporary))
        .and_then(|file| {
            index
                .write_to(
                    std::io::BufWriter::new(file),
                    gix::index::write::Options::default(),
                )
                .map_err(io_error(&temporary))
        })
        .and_then(|_| fs::rename(&temporary, &path).map_err(io_error(&path)))
}

/// Writes `text` to `path`, creating its directory.
pub fn write_text(path: &Path, text: &str) -> Result<(), GitError> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, text))
        .map_err(io_error(path))
}

/// Deletes the tracked file `path`, and the directories it leaves empty.
fn remove(clone: &GixRepository, path: &BString) -> Result<(), GitError> {
    let disk = on_disk(clone, path);
    match fs::remove_file(&disk) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(io_error(&disk)(error)),
        _ => {
            let mut directory = disk.parent();
            while let Some(parent) = directory.filter(|parent| *parent != clone.path) {
                if fs::remove_dir(parent).is_err() {
                    break;
                }
                directory = parent.parent();
            }
            Ok(())
        }
    }
}

/// Writes the blob `id` to the tracked file `path` through a temporary file and a rename, with
/// the executable bit on Unix when `mode` says so. A link is written as a file holding its
/// target.
fn write_blob(
    clone: &GixRepository,
    path: &BString,
    id: gix::ObjectId,
    mode: Mode,
) -> Result<(), GitError> {
    let disk = on_disk(clone, path);
    let temporary = disk.with_file_name(format!(
        ".{}.whisper",
        disk.file_name()
            .map_or_default(|name| name.to_string_lossy())
    ));
    clone
        .repository
        .find_blob(id)
        .map_err(damaged)
        .and_then(|blob| {
            disk.parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&temporary, &blob.data))
                .and_then(|()| permissions(&temporary, mode))
                .and_then(|()| {
                    // A directory in the way goes only if it is empty: untracked files in it
                    // stop the update rather than being lost.
                    if disk.is_dir() {
                        fs::remove_dir(&disk)
                    } else {
                        Ok(())
                    }
                })
                .and_then(|()| fs::rename(&temporary, &disk))
                .map_err(io_error(&disk))
        })
}

/// Sets the mode of a written file: 0755 for executables, 0644 otherwise.
#[cfg(unix)]
fn permissions(path: &Path, mode: Mode) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let bits = if mode == Mode::FILE_EXECUTABLE {
        0o755
    } else {
        0o644
    };
    fs::set_permissions(path, fs::Permissions::from_mode(bits))
}

/// Windows has no executable bit.
#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "has the Unix version's signature, which can fail"
)]
fn permissions(_: &Path, _: Mode) -> std::io::Result<()> {
    Ok(())
}
