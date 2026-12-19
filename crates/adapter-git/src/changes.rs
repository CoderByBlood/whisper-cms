//! The files that differ between two commits (specs/015-redirects research R3).

use std::collections::{BTreeMap, HashSet};

use application::repository::GitError;
use domain::repository::{BlobId, CommitId, FileChange, RepositoryPath};
use gix::bstr::{BStr, BString, ByteSlice as _};
use gix::objs::tree::{EntryKind, EntryRef};

use crate::branches::object_id;
use crate::damaged;

/// What an entry of one of the two trees is: a folder, a file, or, for a link, a submodule, and
/// a name that is not there, nothing.
#[derive(Clone, Copy, Default)]
struct Side {
    folder: Option<gix::ObjectId>,
    file: Option<gix::ObjectId>,
}

impl Side {
    fn of(entry: &EntryRef<'_>) -> Self {
        let id = Some(entry.oid.to_owned());
        match entry.mode.kind() {
            EntryKind::Tree => Self {
                folder: id,
                file: None,
            },
            EntryKind::Blob | EntryKind::BlobExecutable => Self {
                folder: None,
                file: id,
            },
            EntryKind::Link | EntryKind::Commit => Self::default(),
        }
    }
}

/// The names whose entries differ between the trees `before` and `after`, with both entries. Most
/// entries of a large folder are equal, so only those that differ are copied.
fn differing(
    repository: &gix::Repository,
    before: Option<gix::ObjectId>,
    after: Option<gix::ObjectId>,
) -> Result<BTreeMap<BString, (Side, Side)>, GitError> {
    let read = |id: Option<gix::ObjectId>| {
        id.map(|id| repository.find_tree(id).map_err(damaged))
            .transpose()
    };
    let (old, new) = (read(before)?, read(after)?);
    let (old, new) = (entries(old.as_ref())?, entries(new.as_ref())?);
    let (was, is): (HashSet<_>, HashSet<_>) = (old.iter().collect(), new.iter().collect());
    let mut found: BTreeMap<BString, (Side, Side)> = BTreeMap::new();
    for entry in old.iter().filter(|entry| !is.contains(entry)) {
        found.entry(entry.filename.to_owned()).or_default().0 = Side::of(entry);
    }
    for entry in new.iter().filter(|entry| !was.contains(entry)) {
        found.entry(entry.filename.to_owned()).or_default().1 = Side::of(entry);
    }
    Ok(found)
}

/// The entries of `tree`; none for a folder that is not there.
fn entries<'a>(tree: Option<&'a gix::Tree<'_>>) -> Result<Vec<EntryRef<'a>>, GitError> {
    tree.map_or_else(
        || Ok(Vec::new()),
        |tree| {
            tree.decode()
                .map(|decoded| decoded.entries)
                .map_err(damaged)
        },
    )
}

/// Whether the path `inner` is `outer` or inside it.
fn inside(inner: &str, outer: &str) -> bool {
    outer.is_empty()
        || inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The path of `name` in `folder`, when it can be part of a site.
fn path(folder: &RepositoryPath, name: &BStr) -> Option<RepositoryPath> {
    name.to_str().ok().and_then(|name| folder.join(name).ok())
}

/// The blob `id` names.
pub fn blob_id(id: gix::ObjectId) -> BlobId {
    let mut bytes = [0; 20];
    bytes.copy_from_slice(id.as_slice());
    BlobId::from_bytes(bytes)
}

/// The tree of `commit`.
fn tree(repository: &gix::Repository, commit: &CommitId) -> Result<gix::ObjectId, GitError> {
    repository
        .find_commit(object_id(commit))
        .and_then(|commit| commit.tree_id())
        .map(gix::Id::detach)
        .map_err(damaged)
}

/// The files under `under` whose bytes differ between `before` and `commit`, sorted by path. Only
/// folders that differ and that hold or are under one of `under` are read.
pub fn changed_files(
    repository: &gix::Repository,
    commit: &CommitId,
    before: Option<&CommitId>,
    under: &[RepositoryPath],
) -> Result<Vec<FileChange>, GitError> {
    let before = before.map(|before| tree(repository, before)).transpose()?;
    let mut found = Vec::new();
    let mut pending = vec![(
        RepositoryPath::root(),
        before,
        Some(tree(repository, commit)?),
    )];
    while let Some((folder, before, after)) = pending.pop() {
        if before == after {
            continue;
        }
        for (name, (was, is)) in differing(repository, before, after)? {
            let Some(path) = path(&folder, name.as_bstr()) else {
                continue;
            };
            let asked = |asked: &RepositoryPath| inside(path.as_str(), asked.as_str());
            let leads = |asked: &RepositoryPath| inside(asked.as_str(), path.as_str());
            let wanted = under.iter().any(asked);
            if wanted && was.file != is.file {
                found.push(FileChange {
                    path: path.clone(),
                    was: was.file.map(blob_id),
                    is: is.file.map(blob_id),
                });
            }
            if wanted || under.iter().any(leads) {
                pending.push((path, was.folder, is.folder));
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}
