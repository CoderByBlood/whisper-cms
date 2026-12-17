//! What an integrity check found.

use std::fmt;

use crate::configuration::{BranchName, EnvironmentName};

use super::{CommitId, ObjectId, ObjectKind};

/// An environment, its branch, and the branch's head commit (`None` when the branch does not
/// exist).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvironmentHead {
    /// The environment.
    pub environment: EnvironmentName,
    /// Its branch.
    pub branch: BranchName,
    /// The branch's head commit.
    pub commit: Option<CommitId>,
}

/// The branch the working copy holds, and its commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedOut {
    /// The branch.
    pub branch: BranchName,
    /// Its commit.
    pub commit: CommitId,
}

/// One problem an integrity check found (data-model.md `IntegrityProblem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntegrityProblem {
    /// An environment's branch does not resolve to a commit.
    MissingBranch {
        /// The environment.
        environment: EnvironmentName,
        /// Its branch.
        branch: BranchName,
    },
    /// An object in an environment's history is absent.
    MissingObject {
        /// The environment whose history needs it.
        environment: EnvironmentName,
        /// The object.
        object: ObjectId,
        /// What it should be.
        kind: ObjectKind,
    },
    /// An object cannot be read, or its content does not hash to its id.
    DamagedObject {
        /// The object.
        object: ObjectId,
        /// What is wrong, as a sentence ending.
        reason: String,
    },
    /// A tracked file differs from the checked-out commit.
    ChangedFile {
        /// The file's path in the repository.
        path: String,
    },
    /// A tracked file is absent from the working copy.
    MissingFile {
        /// The file's path in the repository.
        path: String,
    },
    /// An interrupted working-copy update is recorded.
    UnfinishedUpdate {
        /// The commit it was writing.
        target: CommitId,
    },
    /// An environment's branch is at a commit this instance has not verified.
    UnverifiedBranch {
        /// The environment.
        environment: EnvironmentName,
        /// Its branch.
        branch: BranchName,
        /// The branch's commit.
        commit: CommitId,
    },
}

impl IntegrityProblem {
    /// The problem's kind, as in `whisper integrity --format json`: `missing_branch`,
    /// `missing_object`, `damaged_object`, `changed_file`, `missing_file`,
    /// `unfinished_update`, or `unverified_branch`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::MissingBranch { .. } => "missing_branch",
            Self::MissingObject { .. } => "missing_object",
            Self::DamagedObject { .. } => "damaged_object",
            Self::ChangedFile { .. } => "changed_file",
            Self::MissingFile { .. } => "missing_file",
            Self::UnfinishedUpdate { .. } => "unfinished_update",
            Self::UnverifiedBranch { .. } => "unverified_branch",
        }
    }
}

impl fmt::Display for IntegrityProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingBranch {
                environment,
                branch,
            } => write!(
                f,
                "missing branch: {} (environment {})",
                branch.as_str(),
                environment.as_str()
            ),
            Self::MissingObject {
                environment,
                object,
                kind,
            } => write!(
                f,
                "missing {kind} {} in the history of environment {}",
                object.short(),
                environment.as_str()
            ),
            Self::DamagedObject { object, reason } => {
                write!(f, "damaged object {}: {reason}", object.short())
            }
            Self::ChangedFile { path } => write!(f, "changed file: {path}"),
            Self::MissingFile { path } => write!(f, "missing file: {path}"),
            Self::UnfinishedUpdate { target } => write!(
                f,
                "unfinished working-copy update to {}; the next pull finishes it",
                target.short()
            ),
            Self::UnverifiedBranch {
                environment,
                branch,
                commit,
            } => write!(
                f,
                "unverified branch: {} at {} (environment {})",
                branch.as_str(),
                commit.short(),
                environment.as_str()
            ),
        }
    }
}

/// What an integrity check found (data-model.md `IntegrityReport`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntegrityReport {
    /// Each environment's head, in environment-name order.
    pub heads: Vec<EnvironmentHead>,
    /// The branch and commit the working copy holds, if any.
    pub checked_out: Option<CheckedOut>,
    /// Every problem found, in the order found: branches, objects, then the working copy.
    pub problems: Vec<IntegrityProblem>,
}

impl IntegrityReport {
    /// Whether nothing is wrong.
    #[must_use]
    pub const fn is_sound(&self) -> bool {
        self.problems.is_empty()
    }
}
