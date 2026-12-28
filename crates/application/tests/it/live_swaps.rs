//! When a running server makes a new instance after one failed (specs/040-blue-green-swaps FR-020, research R9).

use std::time::{Duration, Instant};

use application::live::{Failure, Step, Swaps};
use domain::repository::CommitId;
use proptest::prelude::*;

const MINUTE: Duration = Duration::from_mins(1);

fn commit(byte: u8) -> CommitId {
    CommitId::from_bytes([byte; 20])
}

fn failure(passing: bool) -> Failure {
    Failure::new(Step::Content, "full".to_owned(), passing)
}

#[test]
fn a_mistake_is_not_tried_again_and_another_commit_at_once() {
    let now = Instant::now();
    let mut swaps = Swaps::new(MINUTE);
    assert!(swaps.is_due(&commit(1), now));
    assert_eq!((swaps.next(), swaps.held(&commit(1), now)), (None, None));
    swaps.failed(commit(1), failure(false), now);
    assert_eq!(swaps.next(), None);
    assert_eq!(swaps.held(&commit(1), now), Some(&failure(false)));
    assert!(!swaps.is_due(&commit(1), now + MINUTE * 10_000));
    assert!(swaps.is_due(&commit(2), now));
    assert_eq!(swaps.held(&commit(2), now), None);
    // Only the last one counts: the first may have been another try for what was wrong beside it.
    swaps.failed(commit(2), failure(false), now);
    assert!(swaps.is_due(&commit(1), now) && !swaps.is_due(&commit(2), now));
    swaps.succeeded();
    assert!(swaps.is_due(&commit(2), now));
}

#[test]
fn a_failure_that_passes_is_tried_again_six_times_within_about_an_hour() {
    let start = Instant::now();
    let mut swaps = Swaps::new(MINUTE);
    let mut now = start;
    for minutes in [1, 2, 4, 8, 16, 32] {
        swaps.failed(commit(1), failure(true), now);
        assert_eq!(swaps.next(), Some(now + MINUTE * minutes));
        let next = now + MINUTE * minutes;
        assert!(!swaps.is_due(&commit(1), next.checked_sub(MINUTE / 60).unwrap_or(start)));
        assert!(swaps.is_due(&commit(1), next));
        now = next;
    }
    assert_eq!(now, start + MINUTE * 63);
    swaps.failed(commit(1), failure(true), now);
    assert_eq!(swaps.next(), None);
    assert!(!swaps.is_due(&commit(1), now + MINUTE * 10_000));
    // Another commit has all its tries.
    swaps.failed(commit(2), failure(true), now);
    assert_eq!(swaps.next(), Some(now + MINUTE));
    // The failure of a later try can be a mistake.
    swaps.failed(commit(2), failure(false), now + MINUTE);
    assert_eq!(swaps.next(), None);
}

#[test]
fn each_step_has_its_name_and_they_are_in_order() {
    let names = Step::ALL.map(Step::as_str);
    let expected = [
        "repository",
        "integrity",
        "configuration",
        "extensions",
        "content",
        "certificate",
        "started",
        "sitemap",
        "pages",
        "exchange",
    ];
    assert_eq!(names, expected);
    assert!(Step::ALL.is_sorted());
}

proptest! {
    /// Whatever fails and when: another commit is always due, the one that failed is due only from the moment that is
    /// named, and never more than six times after one another.
    #[test]
    fn no_commit_is_tried_too_often(failures in prop::collection::vec((0_u8..3, any::<bool>()), 1..40)) {
        let mut now = Instant::now();
        let mut swaps = Swaps::new(MINUTE);
        let mut row = (None, 0);
        for (which, passing) in failures {
            swaps.failed(commit(which), failure(passing), now);
            row = if row.0 == Some(which) { (row.0, row.1 + 1) } else { (Some(which), 1) };
            prop_assert!(swaps.is_due(&commit(9), now));
            prop_assert!(!swaps.is_due(&commit(which), now));
            prop_assert_eq!(swaps.next().is_some(), passing && swaps.is_due(&commit(which), now + MINUTE * 32));
            if let Some(next) = swaps.next() {
                prop_assert!(next >= now + MINUTE && next <= now + MINUTE * 32);
                now = next;
            } else {
                prop_assert!(!passing || row.1 >= 7);
                swaps.succeeded();
                row = (None, 0);
            }
        }
    }
}
