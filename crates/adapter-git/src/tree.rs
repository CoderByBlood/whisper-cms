//! Reading an environment's files from a commit, never from the working copy (research R9).

use std::cell::RefCell;
use std::collections::HashMap;

use application::repository::{GitError, TreeReadError};
use domain::repository::{BlobId, CommitId, EntryKind, ObjectId, RepositoryPath, TreeEntry};
use gix::bstr::BStr;
use gix::objs::tree::EntryKind as GixKind;

use crate::branches::object_id;
use crate::damaged;

/// The domain's kind of a tree entry of `kind`.
const fn entry_kind(kind: GixKind) -> EntryKind {
    match kind {
        GixKind::Tree => EntryKind::Directory,
        GixKind::Blob => EntryKind::File,
        GixKind::BlobExecutable => EntryKind::ExecutableFile,
        GixKind::Link => EntryKind::Link,
        GixKind::Commit => EntryKind::Submodule,
    }
}

/// A failure to read the repository.
pub fn git(error: impl ToString) -> TreeReadError {
    TreeReadError::Git(damaged(error))
}

/// Whether an entry's name is the one looked for.
pub fn exactly(name: &BStr, asked: &str) -> bool {
    name == asked
}

/// The object at `path` in `commit`'s tree and its kind; the root is the tree itself.
/// `same` says whether an entry's name is the one looked for. Each tree
/// on the way is decoded, so a damaged one is a failure to read, not a missing entry.
pub fn locate(
    repository: &gix::Repository,
    commit: &CommitId,
    path: &RepositoryPath,
    same: fn(&BStr, &str) -> bool,
) -> Result<(gix::ObjectId, GixKind), TreeReadError> {
    locate_in(repository, commit, path.as_str(), same)
}

/// As [`locate`], with the path as text; the root's is empty.
fn locate_in(
    repository: &gix::Repository,
    commit: &CommitId,
    path: &str,
    same: fn(&BStr, &str) -> bool,
) -> Result<(gix::ObjectId, GixKind), TreeReadError> {
    let tree = repository
        .find_commit(object_id(commit))
        .and_then(|commit| commit.tree_id())
        .map_err(git)?;
    path.split('/').filter(|name| !name.is_empty()).try_fold(
        (tree.detach(), GixKind::Tree),
        |(id, kind), name| {
            if kind != GixKind::Tree {
                return Err(TreeReadError::NotFound);
            }
            let tree = repository.find_tree(id).map_err(git)?;
            let decoded = tree.decode().map_err(git)?;
            decoded
                .entries
                .iter()
                .find(|entry| same(entry.filename, name))
                .map(|entry| (entry.oid.to_owned(), entry.mode.kind()))
                .ok_or(TreeReadError::NotFound)
        },
    )
}

/// The id of what is at `path` in `commit`, if there is something.
pub fn object(
    repository: &gix::Repository,
    commit: &CommitId,
    path: &RepositoryPath,
) -> Result<Option<ObjectId>, GitError> {
    match locate(repository, commit, path, exactly) {
        Ok((id, _)) => {
            let mut bytes = [0; 20];
            bytes.copy_from_slice(id.as_slice());
            Ok(Some(ObjectId::from_bytes(bytes)))
        }
        Err(TreeReadError::NotFound) => Ok(None),
        Err(error) => Err(damaged(error)),
    }
}

/// The entries of the directory `path` in `commit`, sorted by name.
pub fn list(
    repository: &gix::Repository,
    commit: &CommitId,
    path: &RepositoryPath,
) -> Result<Vec<TreeEntry>, TreeReadError> {
    let (id, kind) = locate(repository, commit, path, exactly)?;
    if kind != GixKind::Tree {
        return Err(TreeReadError::NotADirectory(entry_kind(kind)));
    }
    let tree = repository.find_tree(id).map_err(git)?;
    let decoded = tree.decode().map_err(git)?;
    let mut entries: Vec<TreeEntry> = decoded
        .entries
        .iter()
        .map(|entry| TreeEntry {
            name: entry.filename.to_string(),
            kind: entry_kind(entry.mode.kind()),
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

/// The entries of the directory a file was last read from. A site has most of its files in a few large
/// directories, and reads one after the other: looking each up in the tree again would take time that
/// grows with the square of their number. A commit never changes, so neither does this.
#[derive(Debug)]
pub struct LastDirectory {
    commit: CommitId,
    path: String,
    entries: HashMap<Vec<u8>, (gix::ObjectId, GixKind)>,
}

impl LastDirectory {
    /// The entries of the directory `path` in `commit`; none of what is not a directory.
    fn new(
        repository: &gix::Repository,
        commit: &CommitId,
        path: &str,
    ) -> Result<Self, TreeReadError> {
        let (id, kind) = locate_in(repository, commit, path, exactly)?;
        if kind != GixKind::Tree {
            return Err(TreeReadError::NotFound);
        }
        let tree = repository.find_tree(id).map_err(git)?;
        let decoded = tree.decode().map_err(git)?;
        // Of entries with the same name, which only a damaged tree has, the first is found.
        let entries = decoded.entries.iter().rev().map(|entry| {
            let found = (entry.oid.to_owned(), entry.mode.kind());
            (entry.filename.to_vec(), found)
        });
        Ok(Self {
            commit: commit.clone(),
            path: path.to_owned(),
            entries: entries.collect(),
        })
    }

    /// The object at `path` in `commit` and its kind, as [`locate`] finds it, with the entries that
    /// `last` has or else will have.
    fn locate(
        last: &RefCell<Option<Self>>,
        repository: &gix::Repository,
        commit: &CommitId,
        path: &RepositoryPath,
    ) -> Result<(gix::ObjectId, GixKind), TreeReadError> {
        if path.is_root() {
            return locate(repository, commit, path, exactly);
        }
        let path = path.as_str();
        let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut last = last.borrow_mut();
        let known = last
            .take()
            .filter(|known| known.commit == *commit && known.path == directory);
        let known = known.map_or_else(|| Self::new(repository, commit, directory), Ok)?;
        let found = known.entries.get(name.as_bytes()).copied();
        *last = Some(known);
        found.ok_or(TreeReadError::NotFound)
    }
}

/// The bytes of the file `path` in `commit`, refusing files over `limit` bytes from the object
/// header, before the blob is read (FR-014).
pub fn read(
    repository: &gix::Repository,
    last: &RefCell<Option<LastDirectory>>,
    commit: &CommitId,
    path: &RepositoryPath,
    limit: u64,
) -> Result<Vec<u8>, TreeReadError> {
    file(repository, last, commit, path).and_then(|id| content(repository, id, limit))
}

/// The file `path` in `commit`; what is something else is refused.
pub fn file(
    repository: &gix::Repository,
    last: &RefCell<Option<LastDirectory>>,
    commit: &CommitId,
    path: &RepositoryPath,
) -> Result<gix::ObjectId, TreeReadError> {
    let (id, kind) = LastDirectory::locate(last, repository, commit, path)?;
    if matches!(kind, GixKind::Blob | GixKind::BlobExecutable) {
        Ok(id)
    } else {
        Err(TreeReadError::NotAFile(entry_kind(kind)))
    }
}

/// The bytes of the file `blob`, refusing one over `limit` bytes as [`read`] does.
pub fn read_blob(
    repository: &gix::Repository,
    blob: &BlobId,
    limit: u64,
) -> Result<Vec<u8>, TreeReadError> {
    content(repository, gix::ObjectId::from(*blob.as_bytes()), limit)
}

/// The bytes of the blob `id`, refusing one over `limit` bytes from the object header.
fn content(
    repository: &gix::Repository,
    id: gix::ObjectId,
    limit: u64,
) -> Result<Vec<u8>, TreeReadError> {
    let size = repository.find_header(id).map_err(git)?.size();
    if size > limit {
        return Err(TreeReadError::TooLarge { size });
    }
    repository
        .find_blob(id)
        .map(|blob| blob.detach().data)
        .map_err(git)
}
