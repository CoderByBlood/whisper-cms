//! The fast-forward rule, for every combination of local and remote commits (data-model.md
//! "State transitions"; FR-004, FR-005).

use application::repository::decide;
use domain::repository::{CommitId, UpdateStatus};

fn commit(byte: u8) -> CommitId {
    CommitId::from_bytes([byte; 20])
}

#[test]
fn a_branch_the_remote_lacks_is_missing_whatever_is_local() {
    for contains in [false, true] {
        assert_eq!(
            decide(None, None, contains),
            UpdateStatus::Missing { local: None }
        );
        assert_eq!(
            decide(Some(commit(1)), None, contains),
            UpdateStatus::Missing {
                local: Some(commit(1))
            }
        );
    }
}

#[test]
fn a_branch_only_the_remote_has_is_created() {
    for contains in [false, true] {
        assert_eq!(
            decide(None, Some(commit(2)), contains),
            UpdateStatus::Created(commit(2))
        );
    }
}

#[test]
fn an_equal_branch_is_current() {
    for contains in [false, true] {
        assert_eq!(
            decide(Some(commit(3)), Some(commit(3)), contains),
            UpdateStatus::Current(commit(3))
        );
    }
}

#[test]
fn a_descendant_fast_forwards_and_anything_else_is_refused() {
    assert_eq!(
        decide(Some(commit(4)), Some(commit(5)), true),
        UpdateStatus::FastForward {
            from: commit(4),
            to: commit(5)
        }
    );
    assert_eq!(
        decide(Some(commit(4)), Some(commit(5)), false),
        UpdateStatus::Refused {
            local: commit(4),
            remote: commit(5)
        }
    );
}
