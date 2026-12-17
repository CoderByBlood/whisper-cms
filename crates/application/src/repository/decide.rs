//! The fast-forward rule.

use domain::repository::{CommitId, UpdateStatus};

/// What a pull does to a branch whose local commit is `local` and whose remote commit is
/// `remote` (data-model.md "State transitions"). `contains` says whether `remote`'s history
/// contains `local`; it matters only when both exist and differ, and [`crate::repository::pull`]
/// asks the repository only then. Only fast-forwards and new branches move: a rewritten history
/// is refused (FR-004, FR-005).
///
/// ```
/// use application::repository::decide;
/// use domain::repository::{CommitId, UpdateStatus};
///
/// let old = CommitId::parse(&"a".repeat(40))?;
/// let new = CommitId::parse(&"b".repeat(40))?;
/// assert_eq!(
///     decide(Some(old.clone()), Some(new.clone()), true),
///     UpdateStatus::FastForward { from: old.clone(), to: new.clone() },
/// );
/// assert_eq!(
///     decide(Some(old.clone()), Some(new.clone()), false),
///     UpdateStatus::Refused { local: old, remote: new },
/// );
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[must_use]
pub fn decide(local: Option<CommitId>, remote: Option<CommitId>, contains: bool) -> UpdateStatus {
    match (local, remote) {
        (local, None) => UpdateStatus::Missing { local },
        (None, Some(remote)) => UpdateStatus::Created(remote),
        (Some(local), Some(remote)) if local == remote => UpdateStatus::Current(local),
        (Some(from), Some(to)) if contains => UpdateStatus::FastForward { from, to },
        (Some(local), Some(remote)) => UpdateStatus::Refused { local, remote },
    }
}
