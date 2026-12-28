//! Moving environment branches to verified commits: on a pull, and at startup
//! (specs/007-git-repository-access; specs/008-commit-signer-verification, research R5, R12).

use std::time::Instant;

use domain::configuration::{BranchName, EnvironmentName, Environments, RepositorySource};
use domain::repository::{
    BranchUpdate, CommitId, PullOutcome, Refusal, RefusalReason, UpdateStatus, VerifiedRecord,
    WorkingCopyUpdate,
};

use super::use_cases::{observe, supported};
use super::verify::report;
use super::{
    BranchMove, Chain, GitError, RemoteCredentials, SignatureVerifier, SiteRepository,
    Verification, decide, verify_commits,
};
use crate::configuration::ConfigurationFiles;
use crate::policy::PolicyEngine;
use crate::telemetry::Metrics;

/// One environment's branch, and what is to happen to it.
struct Planned {
    environment: EnvironmentName,
    branch: BranchName,
    local: Option<CommitId>,
    remote: Option<CommitId>,
    course: Course,
}

/// What is to happen to a branch.
enum Course {
    /// Its new commits do not matter: it ends as the status says.
    Settled(UpdateStatus, Option<Refusal>),
    /// It follows the history of this commit as far as that is verified.
    Follow(CommitId),
}

/// The remote's commits of the environments' branches, which the repository has now too. No branch has moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched(Vec<(BranchName, Option<CommitId>)>);

/// What became of the branches, and of the working copy after them.
#[derive(Clone, Debug, PartialEq)]
pub struct Adopted {
    /// Each environment's branch, in environment-name order.
    pub updates: Vec<BranchUpdate>,
    /// What happened to the working copy. The branches are where the updates say also when it is an error, as for
    /// files that somebody changed.
    pub working_copy: Result<WorkingCopyUpdate, GitError>,
}

impl Adopted {
    fn outcome(self) -> Result<PullOutcome, GitError> {
        let updates = self.updates;
        self.working_copy.map(|working_copy| PullOutcome {
            updates,
            working_copy,
        })
    }
}

/// Pulls every environment branch of `environments` from `source`: [fetches](fetch) them, and
/// [adopts](adopt) what came. A clone is then [finished](SiteRepository::finish). Records operation `pull`, and `signers` for the verification, and their
/// durations.
///
/// # Errors
///
/// Those of both, and of the working copy. Refused branches and commits are not errors: they are in the
/// outcome.
pub fn pull<S, F, E, M>(
    repository: &impl SiteRepository,
    source: Option<&RepositorySource>,
    environments: &Environments,
    credentials: &impl RemoteCredentials,
    verification: &Verification<'_, S, F, E, M>,
) -> Result<PullOutcome, GitError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    observe(
        verification.metrics,
        "pull",
        None,
        Some(Instant::now()),
        || {
            fetch(repository, source, environments, credentials)
                .and_then(|fetched| adopt(repository, &fetched, environments, verification))
                .and_then(Adopted::outcome)
                .and_then(|outcome| repository.finish().map(|()| outcome))
        },
    )
}

/// Gets the branches of `environments` from `source`, and moves none of the repository's own.
///
/// # Errors
///
/// [`GitError::NoSource`] when `source` is `None`, [`GitError::UnsupportedRemote`] for an SSH
/// address, and those of [`SiteRepository::fetch`].
pub fn fetch(
    repository: &impl SiteRepository,
    source: Option<&RepositorySource>,
    environments: &Environments,
    credentials: &impl RemoteCredentials,
) -> Result<Fetched, GitError> {
    { source.ok_or(GitError::NoSource).and_then(supported) }
        .and_then(|source| repository.fetch(source, &branches(environments), credentials))
        .map(Fetched)
}

fn branches(environments: &Environments) -> Vec<BranchName> {
    let branches = environments.iter().map(|(_, branch)| branch.clone());
    branches.collect()
}

/// Asks `source` for the commits of the branches of `environments`, and gives those that `repository` does not have,
/// each with its environment. Gets none of them.
///
/// # Errors
///
/// [`GitError::NoSource`] without a source, [`GitError::UnsupportedRemote`] for an SSH address, and those of
/// [`SiteRepository::remote_heads`] and [`SiteRepository::holds`].
pub fn ahead(
    repository: &impl SiteRepository,
    source: Option<&RepositorySource>,
    environments: &Environments,
    credentials: &impl RemoteCredentials,
) -> Result<Vec<(EnvironmentName, CommitId)>, GitError> {
    let heads = { source.ok_or(GitError::NoSource).and_then(supported) }
        .and_then(|source| repository.remote_heads(source, &branches(environments), credentials))?;
    let mut ahead = Vec::new();
    for (environment, branch) in environments.iter() {
        if let Some(commit) = remote_commit(&heads, branch)
            && !repository.holds(&commit)?
        {
            ahead.push((environment.clone(), commit));
        }
    }
    Ok(ahead)
}

/// Verifies the new commits of what was `fetched` with `verification`, and moves each branch, in one
/// transaction, to the last commit before the first refused one (FR-004 to FR-007 of feature 07;
/// FR-009 to FR-014 of feature 08). A branch whose remote history was rewritten, or joins it only as
/// another parent of a merge, does not move. The verified commits are recorded before any branch
/// moves. Then the working copy is updated, unless its branch is at a commit that is not verified; an
/// interrupted update is finished. Contacts nobody.
///
/// # Errors
///
/// [`GitError::TrustedCommitMissing`] when the repository does not have the trusted commit, and the
/// errors of the [`SiteRepository`] operations it uses.
pub fn adopt<S, F, E, M>(
    repository: &impl SiteRepository,
    fetched: &Fetched,
    environments: &Environments,
    verification: &Verification<'_, S, F, E, M>,
) -> Result<Adopted, GitError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    let record = recorded(repository, verification.trusted)?;
    let mut planned = Vec::new();
    for (environment, branch) in environments.iter() {
        let remote = remote_commit(&fetched.0, branch);
        let local = repository.head(branch)?;
        let base = record.get(branch).or(local.as_ref()).cloned();
        planned.push(Planned {
            course: pull_course(repository, local.clone(), remote.clone(), base.as_ref())?,
            environment: environment.clone(),
            branch: branch.clone(),
            local,
            remote,
        });
    }
    advance(repository, verification, &record, planned, None)
}

/// Verifies every environment branch of `environments` as [`verify_branches`] does. A server calls this
/// before serving.
///
/// # Errors
///
/// Those of [`verify_branches`], and of the working copy.
pub fn verify_environments<S, F, E, M>(
    repository: &impl SiteRepository,
    environments: &Environments,
    verification: &Verification<'_, S, F, E, M>,
) -> Result<PullOutcome, GitError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    verify_branches(repository, environments, verification).and_then(Adopted::outcome)
}

/// Verifies every environment branch of `environments` as it is, without contacting a remote, and
/// moves a branch at a commit that is refused back to its last verified commit (FR-020 of feature 08).
/// The report is as a pull's, with no remote commits. Records operation `signers` and its duration.
///
/// # Errors
///
/// [`GitError::TrustedCommitMissing`] when the repository does not have the trusted commit, and
/// the errors of the [`SiteRepository`] operations it uses.
pub fn verify_branches<S, F, E, M>(
    repository: &impl SiteRepository,
    environments: &Environments,
    verification: &Verification<'_, S, F, E, M>,
) -> Result<Adopted, GitError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    let record = recorded(repository, verification.trusted)?;
    let hidden = hidden(verification.trusted, &record);
    let mut planned = Vec::new();
    for (environment, branch) in environments.iter() {
        let local = repository.head(branch)?;
        let course = match &local {
            None => Course::Settled(UpdateStatus::Missing { local: None }, None),
            Some(head) => startup_course(repository, &hidden, head, record.get(branch))?,
        };
        planned.push(Planned {
            environment: environment.clone(),
            branch: branch.clone(),
            local,
            remote: None,
            course,
        });
    }
    let trusted = Some(verification.trusted);
    advance(repository, verification, &record, planned, trusted)
}

/// The record of verified commits, without those the repository no longer has. A record that
/// cannot be understood counts as empty, so everything after the trusted commit is verified
/// again.
fn recorded(
    repository: &impl SiteRepository,
    trusted: &CommitId,
) -> Result<VerifiedRecord, GitError> {
    if !repository.holds(trusted)? {
        return Err(GitError::TrustedCommitMissing {
            commit: trusted.clone(),
        });
    }
    let record = match repository.verified() {
        Err(GitError::Damaged { reason }) => {
            report_damaged(&reason);
            VerifiedRecord::default()
        }
        record => record?,
    };
    let mut held = VerifiedRecord::default();
    for (branch, commit) in record.iter() {
        if repository.holds(commit)? {
            held = held.with(branch.clone(), commit.clone());
        }
    }
    Ok(held)
}

/// The `WARN` event for a record of verified commits damaged for `reason`.
fn report_damaged(reason: &str) {
    tracing::warn!(
        reason,
        "the record of verified commits is damaged; verifying every commit after the trusted \
         commit again"
    );
}

/// The commits whose histories are verified.
fn hidden(trusted: &CommitId, record: &VerifiedRecord) -> Vec<CommitId> {
    std::iter::once(trusted)
        .chain(record.iter().map(|(_, commit)| commit))
        .cloned()
        .collect()
}

/// Whether `descendant` is `ancestor` or has it in its history.
fn reaches(
    repository: &impl SiteRepository,
    descendant: &CommitId,
    ancestor: &CommitId,
) -> Result<bool, GitError> {
    if descendant == ancestor {
        Ok(true)
    } else {
        repository.contains(descendant, ancestor)
    }
}

/// What a pull does to a branch at `local` whose last verified commit is `base`, or that is
/// taken as it is when none was recorded.
fn pull_course(
    repository: &impl SiteRepository,
    local: Option<CommitId>,
    remote: Option<CommitId>,
    base: Option<&CommitId>,
) -> Result<Course, GitError> {
    let Some(remote) = remote else {
        return Ok(Course::Settled(UpdateStatus::Missing { local }, None));
    };
    for commit in local.iter().chain(base) {
        if !reaches(repository, &remote, commit)? {
            let status = UpdateStatus::Refused {
                local: local.as_ref().unwrap_or(commit).clone(),
                remote,
            };
            return Ok(Course::Settled(status, None));
        }
    }
    let reversed = match base {
        Some(base) => reversed_merge(repository, &remote, base)?,
        None => None,
    };
    Ok(match reversed {
        Some(merge) => Course::Settled(
            unmoved(local),
            Some(unsigned_refusal(merge, RefusalReason::ReversedMerge)),
        ),
        None => Course::Follow(remote),
    })
}

/// What the startup check does to a branch at `head` whose last verified commit is `base`;
/// `hidden` are the commits whose histories are verified.
fn startup_course(
    repository: &impl SiteRepository,
    hidden: &[CommitId],
    head: &CommitId,
    base: Option<&CommitId>,
) -> Result<Course, GitError> {
    let Some(base) = base else {
        return Ok(Course::Follow(head.clone()));
    };
    if reaches(repository, base, head)? {
        return Ok(Course::Settled(UpdateStatus::Current(head.clone()), None));
    }
    let refusal = if repository.contains(head, base)? {
        reversed_merge(repository, head, base)?
            .map(|merge| unsigned_refusal(merge, RefusalReason::ReversedMerge))
    } else {
        // Away from the branch's own history, only what is verified elsewhere is taken.
        (!repository.commits(hidden, head)?.is_empty())
            .then(|| unsigned_refusal(head.clone(), RefusalReason::UnrelatedHistory))
    };
    Ok(if refusal.is_some() {
        let status = UpdateStatus::Restored {
            from: head.clone(),
            to: base.clone(),
        };
        Course::Settled(status, refusal)
    } else {
        Course::Follow(head.clone())
    })
}

/// A refusal of `commit` found before its signature was looked at.
const fn unsigned_refusal(commit: CommitId, reason: RefusalReason) -> Refusal {
    Refusal {
        commit,
        signer: None,
        key: None,
        reason,
    }
}

/// The status of a branch that stays where it is.
fn unmoved(local: Option<CommitId>) -> UpdateStatus {
    local.map_or(UpdateStatus::Missing { local: None }, UpdateStatus::Current)
}

/// The commit that merged `base` into the first-parent line of `tip` as another parent, or `None`
/// when `base` is on that line; `tip`'s history contains `base`. A branch may only follow its own
/// line: on another, commits are judged by policies the branch has left behind (research R5).
fn reversed_merge(
    repository: &impl SiteRepository,
    tip: &CommitId,
    base: &CommitId,
) -> Result<Option<CommitId>, GitError> {
    let line = repository.first_parents(tip, base)?;
    if line.last() == Some(base) {
        return Ok(None);
    }
    let mut merge = tip.clone();
    for commit in line {
        if !repository.contains(&commit, base)? {
            break;
        }
        merge = commit;
    }
    Ok(Some(merge))
}

/// Verifies the commits the branches of `planned` follow, records how far each may go, moves them
/// in one transaction, and updates the working copy. A branch with no verified commit to stop at
/// goes to `fallback`, or stays.
fn advance<S, F, E, M>(
    repository: &impl SiteRepository,
    verification: &Verification<'_, S, F, E, M>,
    record: &VerifiedRecord,
    planned: Vec<Planned>,
    fallback: Option<&CommitId>,
) -> Result<Adopted, GitError>
where
    S: SignatureVerifier,
    F: ConfigurationFiles,
    E: PolicyEngine,
    M: Metrics,
{
    let tips: Vec<CommitId> = planned
        .iter()
        .filter_map(|planned| match &planned.course {
            Course::Follow(tip) => Some(tip.clone()),
            Course::Settled(..) => None,
        })
        .collect();
    let metrics = verification.metrics;
    let chain = observe(metrics, "signers", None, Some(Instant::now()), || {
        let hidden = hidden(verification.trusted, record);
        verify_commits(repository, verification, &hidden, &tips)
    })?;
    let mut updates = Vec::new();
    let mut verified = record.clone();
    for planned in planned {
        let (update, stop) = settle(repository, &chain, planned, fallback)?;
        if let Some(stop) = stop {
            verified = verified.with(update.branch.clone(), stop);
        } else if update.refusal.is_some() {
            report(metrics, update.refusal.as_ref());
        }
        updates.push(update);
    }
    if verified != *record {
        repository.record_verified(&verified)?;
    }
    repository.move_branches(&moves(&updates))?;
    let checked_out = repository.checked_out()?;
    let hidden = hidden(verification.trusted, &verified);
    let held = checked_out.map_or(Ok(true), |held| {
        repository
            .commits(&hidden, &held.commit)
            .map(|unverified| unverified.is_empty())
    })?;
    let working_copy = if held {
        repository.update_working_copy()
    } else {
        Ok(WorkingCopyUpdate::Unchanged)
    };
    Ok(Adopted {
        updates,
        working_copy,
    })
}

/// What happens to the branch `planned`, and the verified commit to record for it, if any.
fn settle(
    repository: &impl SiteRepository,
    chain: &Chain,
    planned: Planned,
    fallback: Option<&CommitId>,
) -> Result<(BranchUpdate, Option<CommitId>), GitError> {
    let Planned {
        environment,
        branch,
        local,
        remote,
        course,
    } = planned;
    let (status, verified, refusal, stop) = match course {
        Course::Settled(status, refusal) => (status, 0, refusal, None),
        Course::Follow(tip) => {
            let stop = chain.stop(&tip);
            let to = stop.commit.or_else(|| fallback.cloned());
            let status = match (local, to.clone()) {
                (Some(from), Some(to)) if !reaches(repository, &to, &from)? => {
                    UpdateStatus::Restored { from, to }
                }
                (local, Some(to)) => decide(local, Some(to), true),
                (local, None) => unmoved(local),
            };
            (status, stop.verified, stop.refusal, to)
        }
    };
    let update = BranchUpdate {
        environment,
        branch,
        status,
        remote,
        verified,
        refusal,
    };
    Ok((update, stop))
}

/// The remote's commit for `branch` among `fetched`.
fn remote_commit(
    fetched: &[(BranchName, Option<CommitId>)],
    branch: &BranchName,
) -> Option<CommitId> {
    fetched
        .iter()
        .find(|(name, _)| name == branch)
        .and_then(|(_, commit)| commit.clone())
}

/// The branch moves of `updates`.
fn moves(updates: &[BranchUpdate]) -> Vec<BranchMove> {
    updates
        .iter()
        .filter(|update| update.status.moves())
        .filter_map(|update| {
            update.status.after().map(|to| BranchMove {
                branch: update.branch.clone(),
                from: update.status.before().cloned(),
                to: to.clone(),
            })
        })
        .collect()
}
