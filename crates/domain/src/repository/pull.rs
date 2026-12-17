//! What a pull did.

use crate::configuration::{BranchName, EnvironmentName};

use super::CommitId;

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
    /// The status's name: `current`, `created`, `fast_forward`, `refused`, or `missing`.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Current(_) => "current",
            Self::Created(_) => "created",
            Self::FastForward { .. } => "fast_forward",
            Self::Refused { .. } => "refused",
            Self::Missing { .. } => "missing",
        }
    }

    /// The local branch's commit before the pull.
    #[must_use]
    pub const fn before(&self) -> Option<&CommitId> {
        match self {
            Self::Current(commit) | Self::FastForward { from: commit, .. } => Some(commit),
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
            | Self::FastForward { to: commit, .. } => Some(commit),
            Self::Refused { local, .. } => Some(local),
            Self::Missing { local } => local.as_ref(),
        }
    }

    /// The remote's commit, when the remote has the branch.
    #[must_use]
    pub const fn remote(&self) -> Option<&CommitId> {
        match self {
            Self::Current(commit)
            | Self::Created(commit)
            | Self::FastForward { to: commit, .. } => Some(commit),
            Self::Refused { remote, .. } => Some(remote),
            Self::Missing { .. } => None,
        }
    }

    /// Whether the local branch moves: it is created or fast-forwarded.
    #[must_use]
    pub const fn moves(&self) -> bool {
        matches!(self, Self::Created(_) | Self::FastForward { .. })
    }
}

/// What a pull did to one environment's branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchUpdate {
    /// The environment.
    pub environment: EnvironmentName,
    /// Its branch.
    pub branch: BranchName,
    /// What happened to the branch.
    pub status: UpdateStatus,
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

    /// Whether every branch moved or was current.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.updates.iter().all(|update| {
            !matches!(
                update.status,
                UpdateStatus::Refused { .. } | UpdateStatus::Missing { .. }
            )
        })
    }
}
