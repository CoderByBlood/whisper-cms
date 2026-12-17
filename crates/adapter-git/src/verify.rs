//! Checking a repository: environment branches, every object in their histories, and the working
//! copy (research R7). Nothing is written.

use std::collections::HashSet;

use application::repository::GitError;
use domain::configuration::{EnvironmentName, Environments};
use domain::repository::{
    EnvironmentHead, IntegrityProblem, IntegrityReport, ObjectId, ObjectKind,
};

use crate::branches::{checked_out, head, object_id};
use crate::{GixRepository, working_copy};

/// The integrity report of `clone` for `environments` (FR-008).
pub fn verify(
    clone: &GixRepository,
    environments: &Environments,
) -> Result<IntegrityReport, GitError> {
    let heads = environments
        .iter()
        .map(|(environment, branch)| {
            head(&clone.repository, branch).map(|commit| EnvironmentHead {
                environment: environment.clone(),
                branch: branch.clone(),
                commit,
            })
        })
        .collect::<Result<Vec<_>, GitError>>()?;
    let mut checked = HashSet::new();
    let mut problems = Vec::new();
    for head in &heads {
        match &head.commit {
            None => problems.push(IntegrityProblem::MissingBranch {
                environment: head.environment.clone(),
                branch: head.branch.clone(),
            }),
            Some(commit) => walk(
                &clone.repository,
                &head.environment,
                object_id(commit),
                &mut checked,
                &mut problems,
            ),
        }
    }
    problems.extend(working_copy::problems(clone)?);
    checked_out(&clone.repository).map(|checked_out| IntegrityReport {
        heads,
        checked_out,
        problems,
    })
}

/// The domain's id of `id`.
fn domain_id(id: gix::ObjectId) -> ObjectId {
    let mut bytes = [0; 20];
    bytes.copy_from_slice(id.as_bytes());
    ObjectId::from_bytes(bytes)
}

/// Checks every object reachable from the commit `start` that is not yet in `checked`: each must
/// exist and hash to its id.
fn walk(
    repository: &gix::Repository,
    environment: &EnvironmentName,
    start: gix::ObjectId,
    checked: &mut HashSet<gix::ObjectId>,
    problems: &mut Vec<IntegrityProblem>,
) {
    let mut pending = vec![(start, ObjectKind::Commit)];
    while let Some((id, kind)) = pending.pop() {
        if !checked.insert(id) {
            continue;
        }
        match repository.try_find_object(id) {
            Ok(None) => problems.push(IntegrityProblem::MissingObject {
                environment: environment.clone(),
                object: domain_id(id),
                kind,
            }),
            Ok(Some(object)) => match links(object.kind, &object.data, id) {
                Ok(next) => pending.extend(next),
                Err(reason) => problems.push(IntegrityProblem::DamagedObject {
                    object: domain_id(id),
                    reason,
                }),
            },
            Err(error) => problems.push(IntegrityProblem::DamagedObject {
                object: domain_id(id),
                reason: error.to_string(),
            }),
        }
    }
}

/// The reason of a failure, as text.
#[expect(
    clippy::needless_pass_by_value,
    reason = "taken by value so `map_err` can name it"
)]
fn reason(error: impl ToString) -> String {
    error.to_string()
}

/// The objects an object of `kind` holding `data` refers to, once its content is checked
/// against `id`.
fn links(
    kind: gix::objs::Kind,
    data: &[u8],
    id: gix::ObjectId,
) -> Result<Vec<(gix::ObjectId, ObjectKind)>, String> {
    gix::objs::compute_hash(id.kind(), kind, data)
        .map_err(reason)
        .and_then(|hashed| {
            if hashed == id {
                decode(kind, data, id)
            } else {
                Err(format!("its content hashes to {hashed}"))
            }
        })
}

/// The objects the object `id` of `kind` holding `data` refers to.
fn decode(
    kind: gix::objs::Kind,
    data: &[u8],
    id: gix::ObjectId,
) -> Result<Vec<(gix::ObjectId, ObjectKind)>, String> {
    match kind {
        gix::objs::Kind::Commit => gix::objs::CommitRef::from_bytes(data, id.kind())
            .map(|commit| {
                std::iter::once((commit.tree(), ObjectKind::Tree))
                    .chain(commit.parents().map(|parent| (parent, ObjectKind::Commit)))
                    .collect()
            })
            .map_err(reason),
        gix::objs::Kind::Tree => gix::objs::TreeRef::from_bytes(data, id.kind())
            .map(|tree| {
                tree.entries
                    .iter()
                    .filter(|entry| !entry.mode.is_commit())
                    .map(|entry| {
                        let kind = if entry.mode.is_tree() {
                            ObjectKind::Tree
                        } else {
                            ObjectKind::Blob
                        };
                        (entry.oid.to_owned(), kind)
                    })
                    .collect()
            })
            .map_err(reason),
        gix::objs::Kind::Blob | gix::objs::Kind::Tag => Ok(Vec::new()),
    }
}
