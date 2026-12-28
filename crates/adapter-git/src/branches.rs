//! Branch heads, ancestry, and moving branches in one reference transaction (research R8).

use std::collections::HashSet;

use application::repository::{BranchMove, GitError};
use domain::configuration::BranchName;
use domain::repository::{CheckedOut, CommitId};
use gix::refs::Target;
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog};

use crate::{GixRepository, damaged, io_error, references, working_copy};

/// The `gix` id of `commit`.
pub fn object_id(commit: &CommitId) -> gix::ObjectId {
    gix::ObjectId::from_bytes_or_panic(commit.as_bytes())
}

/// The commit `id` names.
pub fn commit_id(id: &gix::oid) -> CommitId {
    let mut bytes = [0; 20];
    bytes.copy_from_slice(id.as_bytes());
    CommitId::from_bytes(bytes)
}

/// The full name of the local branch `branch`.
fn local_name(branch: &BranchName) -> String {
    format!("refs/heads/{}", branch.as_str())
}

/// The commit of the local branch `branch`, or `None` when there is no such branch.
pub fn head(
    repository: &gix::Repository,
    branch: &BranchName,
) -> Result<Option<CommitId>, GitError> {
    repository
        .try_find_reference(local_name(branch).as_str())
        .map_err(damaged)
        .and_then(|found| {
            found.map_or(Ok(None), |mut reference| {
                reference
                    .peel_to_id()
                    .map(|id| Some(commit_id(&id)))
                    .map_err(damaged)
            })
        })
}

/// The branch `HEAD` names and its commit, or `None` while the branch has no commit.
pub fn checked_out(repository: &gix::Repository) -> Result<Option<CheckedOut>, GitError> {
    repository
        .head_name()
        .map_err(damaged)
        .map(|name| {
            name.and_then(|name| {
                name.as_bstr()
                    .strip_prefix(b"refs/heads/")
                    .and_then(|short| std::str::from_utf8(short).ok())
                    .and_then(|short| BranchName::new(short).ok())
            })
        })
        .and_then(|branch| {
            branch.map_or(Ok(None), |branch| {
                head(repository, &branch)
                    .map(|commit| commit.map(|commit| CheckedOut { branch, commit }))
            })
        })
}

/// Whether the history of `descendant` contains `ancestor`.
pub fn contains(
    repository: &gix::Repository,
    descendant: &CommitId,
    ancestor: &CommitId,
) -> Result<bool, GitError> {
    let wanted = object_id(ancestor);
    let start = object_id(descendant);
    let mut seen = HashSet::from([start]);
    let mut pending = vec![start];
    while let Some(id) = pending.pop() {
        if id == wanted {
            return Ok(true);
        }
        let commit = repository.find_commit(id).map_err(damaged)?;
        pending.extend(
            commit
                .parent_ids()
                .map(gix::Id::detach)
                .filter(|parent| seen.insert(*parent)),
        );
    }
    Ok(false)
}

/// Moves every branch of `moves` in one transaction: none moves unless each is where its move
/// expects it (FR-007).
pub fn move_branches(clone: &GixRepository, moves: &[BranchMove]) -> Result<(), GitError> {
    // A `BranchName` always makes a valid reference name, so none is dropped.
    let edits = moves.iter().filter_map(|branch_move| {
        gix::refs::FullName::try_from(local_name(&branch_move.branch))
            .ok()
            .map(|name| edit(name, branch_move))
    });
    let names = moves.iter().map(|moved| local_name(&moved.branch));
    references::changing(clone, names, || {
        let checked_out = checked_out(&clone.repository).map(|checked| {
            let branch = checked.map(|checked| checked.branch);
            { moves.iter() }.find(|moved| Some(&moved.branch) == branch.as_ref())
        });
        let forgotten = checked_out
            .and_then(|moved| moved.map_or(Ok(()), |moved| working_copy::forget(clone, &moved.to)));
        forgotten.and_then(|()| {
            clone
                .repository
                .edit_references(edits)
                .map(drop)
                .map_err(io_error(&clone.path))
        })
    })
}

/// The edit that moves one branch.
fn edit(name: gix::refs::FullName, branch_move: &BranchMove) -> RefEdit {
    RefEdit {
        change: Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: "whisper pull".into(),
            },
            expected: branch_move
                .from
                .as_ref()
                .map_or(PreviousValue::MustNotExist, |from| {
                    PreviousValue::MustExistAndMatch(Target::Object(object_id(from)))
                }),
            new: Target::Object(object_id(&branch_move.to)),
        },
        name,
        deref: false,
    }
}
