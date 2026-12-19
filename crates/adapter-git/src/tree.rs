//! Reading an environment's files from a commit, never from the working copy (research R9).

use application::repository::TreeReadError;
use domain::repository::{BlobId, CommitId, EntryKind, RepositoryPath, TreeEntry};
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
fn git(error: impl ToString) -> TreeReadError {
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
    let tree = repository
        .find_commit(object_id(commit))
        .and_then(|commit| commit.tree_id())
        .map_err(git)?;
    path.components()
        .try_fold((tree.detach(), GixKind::Tree), |(id, kind), name| {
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
        })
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

/// The bytes of the file `path` in `commit`, refusing files over `limit` bytes from the object
/// header, before the blob is read (FR-014).
pub fn read(
    repository: &gix::Repository,
    commit: &CommitId,
    path: &RepositoryPath,
    limit: u64,
) -> Result<Vec<u8>, TreeReadError> {
    let (id, kind) = locate(repository, commit, path, exactly)?;
    if !matches!(kind, GixKind::Blob | GixKind::BlobExecutable) {
        return Err(TreeReadError::NotAFile(entry_kind(kind)));
    }
    content(repository, id, limit)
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
