//! What verifying signatures reads from history and records (specs/008-commit-signer-verification,
//! research R2, R3, R5, R8).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

use application::repository::{ChangedPath, CommitRecord, GitError};
use domain::configuration::BranchName;
use domain::repository::{CommitId, LineCommit, RepositoryPath, VerifiedRecord};
use gix::bstr::{BString, ByteSlice};
use gix::objs::tree::EntryKind;

use crate::branches::{commit_id, object_id};
use crate::{GixRepository, damaged, io_error};

/// Whether the repository has the commit `commit`.
pub fn holds(repository: &gix::Repository, commit: &CommitId) -> Result<bool, GitError> {
    repository
        .try_find_object(object_id(commit))
        .map(|found| found.is_some_and(|object| object.kind == gix::objs::Kind::Commit))
        .map_err(damaged)
}

/// The commits from `tip` back through first parents, ending with `until` or a commit without
/// parents.
pub fn first_parents(
    repository: &gix::Repository,
    tip: &CommitId,
    until: &CommitId,
) -> Result<Vec<CommitId>, GitError> {
    let mut line = vec![tip.clone()];
    let mut next = Some(object_id(tip));
    while let Some(id) = next.filter(|id| *id != object_id(until)) {
        let commit = repository.find_commit(id).map_err(damaged)?;
        next = commit.parent_ids().next().map(gix::Id::detach);
        line.extend(next.as_ref().map(|id| commit_id(id)));
    }
    Ok(line)
}

/// The commits of `tip`'s own line with their committer times, oldest first: from `known` on, if that is one.
pub fn line(
    repository: &gix::Repository,
    tip: &CommitId,
    known: Option<&CommitId>,
) -> Result<Vec<LineCommit>, GitError> {
    let known = known.map(object_id);
    let mut line = Vec::new();
    let mut next = Some(object_id(tip));
    while let Some(id) = next {
        let commit = repository.find_commit(id).map_err(damaged)?;
        let time = commit.time().map_err(damaged)?;
        line.push(LineCommit::new(commit_id(&id), time.seconds));
        let parent = commit.parent_ids().next().map(gix::Id::detach);
        next = parent.filter(|_| known != Some(id));
    }
    line.reverse();
    Ok(line)
}

/// Every commit that is `tip` or in its history, but is neither one of `hidden` nor in the
/// history of one. The hidden histories are walked in full: `gix`'s own walk stops by commit
/// dates, which whoever makes a commit chooses.
pub fn commits(
    repository: &gix::Repository,
    hidden: &[CommitId],
    tip: &CommitId,
) -> Result<Vec<CommitRecord>, GitError> {
    if hidden.contains(tip) {
        return Ok(Vec::new());
    }
    let mut seen = HashSet::new();
    let mut pending: Vec<gix::ObjectId> = hidden.iter().map(object_id).collect();
    while let Some(id) = pending.pop() {
        if seen.insert(id) {
            let commit = repository.find_commit(id).map_err(damaged)?;
            pending.extend(commit.parent_ids().map(gix::Id::detach));
        }
    }
    let mut found = Vec::new();
    pending.push(object_id(tip));
    while let Some(id) = pending.pop() {
        if seen.insert(id) {
            let record = record(repository, id)?;
            pending.extend(record.parents.iter().map(object_id));
            found.push(record);
        }
    }
    Ok(found)
}

/// The commit `id` as its signature is verified.
fn record(repository: &gix::Repository, id: gix::ObjectId) -> Result<CommitRecord, GitError> {
    let commit = repository.find_commit(id).map_err(damaged)?;
    let signed = commit.signature().map_err(damaged)?;
    let (signature, payload) = signed.map_or_else(
        || (None, commit.data.clone()),
        |(signature, data)| (Some(signature.to_vec()), data.to_bstring().into()),
    );
    Ok(CommitRecord {
        id: commit_id(&id),
        parents: commit
            .parent_ids()
            .map(|parent| commit_id(&parent))
            .collect(),
        signature,
        payload,
    })
}

/// The entries of one tree by name: what each is, and its id.
type Entries = BTreeMap<BString, (EntryKind, gix::ObjectId)>;

/// The entries of the tree `id`, and the names it holds that no tree should: one that contains
/// `/`, and one given twice, of which Git programs may each see another.
fn entries(
    repository: &gix::Repository,
    id: Option<gix::ObjectId>,
) -> Result<(Entries, Vec<BString>), GitError> {
    let mut entries = Entries::new();
    let mut refused = Vec::new();
    if let Some(id) = id {
        let tree = repository.find_tree(id).map_err(damaged)?;
        for entry in tree.decode().map_err(damaged)?.entries {
            let value = (entry.mode.kind(), entry.oid.to_owned());
            let twice = entries.insert(entry.filename.to_owned(), value).is_some();
            if twice || entry.filename.contains(&b'/') {
                refused.push(entry.filename.to_owned());
            }
        }
    }
    Ok((entries, refused))
}

/// The path of every file `commit` adds, removes, or changes compared with its first parent, or
/// of every file it has when it has no parent. Only trees that differ are read. An empty
/// directory counts as a file, so nothing a commit changes goes unseen.
pub fn changed_paths(
    repository: &gix::Repository,
    commit: &CommitId,
) -> Result<Vec<ChangedPath>, GitError> {
    let tree = |id: gix::ObjectId| {
        repository
            .find_commit(id)
            .and_then(|commit| commit.tree_id())
            .map(gix::Id::detach)
            .map_err(damaged)
    };
    let id = object_id(commit);
    let parent = repository
        .find_commit(id)
        .map_err(damaged)?
        .parent_ids()
        .next()
        .map(gix::Id::detach);
    let before = parent.map(tree).transpose()?;
    let mut changed = Vec::new();
    let mut pending = vec![(BString::default(), before, Some(tree(id)?))];
    while let Some((directory, before, after)) = pending.pop() {
        if before == after {
            continue;
        }
        let (old, _) = entries(repository, before)?;
        let (new, refused) = entries(repository, after)?;
        if !directory.is_empty() && old.is_empty() && new.is_empty() {
            changed.push(changed_path(&directory));
        }
        changed.extend(
            refused
                .iter()
                .map(|name| ChangedPath::Refused(text(&join(&directory, name)))),
        );
        let names: std::collections::BTreeSet<&BString> = old.keys().chain(new.keys()).collect();
        for name in names {
            let (was, is) = (old.get(name), new.get(name));
            if was == is {
                continue;
            }
            let path = join(&directory, name);
            let subtree = |entry: Option<&(EntryKind, gix::ObjectId)>| {
                entry
                    .filter(|(kind, _)| *kind == EntryKind::Tree)
                    .map(|(_, id)| *id)
            };
            let file = |entry: Option<&(EntryKind, gix::ObjectId)>| {
                entry.is_some_and(|(kind, _)| *kind != EntryKind::Tree)
            };
            if file(was) || file(is) {
                changed.push(changed_path(&path));
            }
            pending.push((path, subtree(was), subtree(is)));
        }
    }
    Ok(changed)
}

/// `name` inside `directory`.
fn join(directory: &BString, name: &BString) -> BString {
    if directory.is_empty() {
        name.clone()
    } else {
        [directory.as_slice(), name.as_slice()].join(&b'/').into()
    }
}

/// `path` as text, as far as it is text.
fn text(path: &BString) -> String {
    path.to_str_lossy().into_owned()
}

/// `path` as a changed path.
fn changed_path(path: &BString) -> ChangedPath {
    path.to_str()
        .ok()
        .and_then(|valid| RepositoryPath::new(valid).ok())
        .map_or_else(|| ChangedPath::Refused(text(path)), ChangedPath::Valid)
}

/// The file that records the verified commits.
fn verified_file(clone: &GixRepository) -> PathBuf {
    clone.repository.git_dir().join("whisper").join("verified")
}

/// The file that is there until the branches of the remote were brought into a new clone.
fn unfinished_file(clone: &GixRepository) -> PathBuf {
    clone.repository.git_dir().join("whisper").join("new")
}

/// Notes that `clone` is new.
pub fn begin(clone: &GixRepository) -> Result<(), GitError> {
    crate::working_copy::write_text(&unfinished_file(clone), "")
}

/// Whether it still is.
pub fn unfinished(clone: &GixRepository) -> bool {
    unfinished_file(clone).exists()
}

/// Notes that it is not any more.
pub fn finish(clone: &GixRepository) -> Result<(), GitError> {
    let path = unfinished_file(clone);
    if unfinished(clone) {
        fs::remove_file(&path).map_err(io_error(&path))
    } else {
        Ok(())
    }
}

/// The record of verified commits: a line `<branch> <commit>` for each branch.
pub fn verified(clone: &GixRepository) -> Result<VerifiedRecord, GitError> {
    let path = verified_file(clone);
    if !path.exists() {
        return Ok(VerifiedRecord::default());
    }
    let text = fs::read(&path).map_err(io_error(&path))?;
    String::from_utf8_lossy(&text)
        .lines()
        .try_fold(VerifiedRecord::default(), |record, line| {
            line.split_once(' ')
                .and_then(|(branch, commit)| {
                    BranchName::new(branch)
                        .ok()
                        .zip(CommitId::parse(commit).ok())
                })
                .map(|(branch, commit)| record.with(branch, commit))
        })
        .ok_or_else(|| GitError::Damaged {
            reason: format!("{} is not a record of verified commits", path.display()),
        })
}

/// Replaces the record of verified commits, through a temporary file and a rename.
pub fn record_verified(clone: &GixRepository, record: &VerifiedRecord) -> Result<(), GitError> {
    let path = verified_file(clone);
    let temporary = path.with_extension("new");
    let lines: Vec<String> = record
        .iter()
        .map(|(branch, commit)| format!("{branch} {commit}"))
        .collect();
    let text = lines.join("\n");
    crate::working_copy::write_text(&temporary, &text)
        .and_then(|()| fs::rename(&temporary, &path).map_err(io_error(&path)))
}
