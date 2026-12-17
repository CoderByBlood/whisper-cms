//! What a pull did.

use crate::configuration::{BranchName, EnvironmentName};

use super::{CommitId, Refusal};

/// What a pull did to one environment branch (data-model.md "State transitions"). Each status
/// holds exactly the commits it needs, so no impossible combination can be built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    /// The local branch already was at the remote's commit.
    Current(CommitId),
    /// The local branch did not exist and was created at the remote's commit.
    Created(CommitId),
    /// The local branch moved forward to the remote's commit, which contains the old one.
    FastForward {
        /// The commit before.
        from: CommitId,
        /// The commit after.
        to: CommitId,
    },
    /// The local branch was at a commit that is not verified, and moved back to the last verified
    /// commit in its history.
    Restored {
        /// The commit before, which was refused or follows a refused one.
        from: CommitId,
        /// The commit after.
        to: CommitId,
    },
    /// The remote's history no longer contains the local commit; the branch did not move.
    Refused {
        /// The local commit, unchanged.
        local: CommitId,
        /// The remote's commit.
        remote: CommitId,
    },
    /// The remote has no such branch; the local branch, if any, did not move.
    Missing {
        /// The local commit, if the branch exists locally.
        local: Option<CommitId>,
    },
}

impl UpdateStatus {
    /// The status's name: `current`, `created`, `fast_forward`, `restored`, `refused`,
    /// or `missing`.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Current(_) => "current",
            Self::Created(_) => "created",
            Self::FastForward { .. } => "fast_forward",
            Self::Restored { .. } => "restored",
            Self::Refused { .. } => "refused",
            Self::Missing { .. } => "missing",
        }
    }

    /// The local branch's commit before the pull.
    #[must_use]
    pub const fn before(&self) -> Option<&CommitId> {
        match self {
            Self::Current(commit)
            | Self::FastForward { from: commit, .. }
            | Self::Restored { from: commit, .. } => Some(commit),
            Self::Refused { local, .. } => Some(local),
            Self::Missing { local } => local.as_ref(),
            Self::Created(_) => None,
        }
    }

    /// The local branch's commit after the pull.
    #[must_use]
    pub const fn after(&self) -> Option<&CommitId> {
        match self {
            Self::Current(commit)
            | Self::Created(commit)
            | Self::FastForward { to: commit, .. }
            | Self::Restored { to: commit, .. } => Some(commit),
            Self::Refused { local, .. } => Some(local),
            Self::Missing { local } => local.as_ref(),
        }
    }

    /// Whether the local branch moves: it is created, fast-forwarded, or restored.
    #[must_use]
    pub const fn moves(&self) -> bool {
        matches!(
            self,
            Self::Created(_) | Self::FastForward { .. } | Self::Restored { .. }
        )
    }
}

/// What a pull did to one environment's branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchUpdate {
    /// The environment.
    pub environment: EnvironmentName,
    /// Its branch.
    pub branch: BranchName,
    /// What happened to the branch. A branch stopped by a refused commit moved to, or stayed at,
    /// the last commit before it whose history is all verified.
    pub status: UpdateStatus,
    /// The remote's commit, when the remote has the branch.
    pub remote: Option<CommitId>,
    /// How many commits were verified and accepted on the way to where the branch now is.
    pub verified: usize,
    /// The first refused commit between the branch and the remote's commit.
    pub refusal: Option<Refusal>,
}

/// What a pull did to the working copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkingCopyUpdate {
    /// Its branch did not move.
    Unchanged,
    /// Its files were changed to match `to`.
    Updated {
        /// The commit it held before, if any.
        from: Option<CommitId>,
        /// The commit it holds now.
        to: CommitId,
    },
    /// An interrupted update was finished.
    Finished {
        /// The commit it holds now.
        to: CommitId,
    },
}

impl WorkingCopyUpdate {
    /// The update's name: `unchanged`, `updated`, or `finished`.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Updated { .. } => "updated",
            Self::Finished { .. } => "finished",
        }
    }
}

/// What a pull did, environment by environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullOutcome {
    /// Each environment's branch, in environment-name order.
    pub updates: Vec<BranchUpdate>,
    /// What happened to the working copy.
    pub working_copy: WorkingCopyUpdate,
}

impl PullOutcome {
    /// The branches whose remote history was rewritten.
    pub fn refused(&self) -> impl Iterator<Item = &BranchUpdate> {
        self.updates
            .iter()
            .filter(|update| matches!(update.status, UpdateStatus::Refused { .. }))
    }

    /// The refused commits that stopped a branch, in environment-name order.
    pub fn unverified(&self) -> impl Iterator<Item = &Refusal> {
        self.updates
            .iter()
            .filter_map(|update| update.refusal.as_ref())
    }

    /// Whether every branch is where the remote has it.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.unverified().next().is_none()
            && self.updates.iter().all(|update| {
                !matches!(
                    update.status,
                    UpdateStatus::Refused { .. } | UpdateStatus::Missing { .. }
                )
            })
    }
}
