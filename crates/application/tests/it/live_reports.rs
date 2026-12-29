//! What an operator is told of: each problem once, and again after a day
//! (specs/039-live-content-updates FR-030).

use application::live::{Failure, Report, Reports, Step, Why};
use domain::configuration::{BranchName, EnvironmentName};
use domain::repository::{BranchUpdate, CommitId, Refusal, RefusalReason, UpdateStatus};
use jiff::Timestamp;
use testkit::fakes::served_commit;

/// The minutes of a day.
const DAY: i64 = 24 * 60;

fn failed(reason: &str) -> Report {
    Report::Failed(reason.to_owned())
}

fn waiting(why: Why) -> Report {
    let commit: CommitId = served_commit();
    Report::Waiting(commit, why)
}

#[test]
fn each_problem_is_told_once_and_again_after_a_day() {
    let changed = |name: &str| {
        let failure = Failure::new(Step::Content, name.to_owned(), false);
        waiting(Why::Swap(failure))
    };
    // The minute of a look, what it finds, and which of that is told.
    let looks = [
        (0, vec![], vec![]),
        (1, vec![failed("full")], vec![0]),
        (2, vec![failed("full")], vec![]),
        // Something else is told beside it, and is not the same for another reason.
        (3, vec![failed("full"), failed("away")], vec![1]),
        (4, vec![waiting(Why::Behind), failed("away")], vec![0]),
        (5, vec![changed("the disk is full")], vec![0]),
        (6, vec![changed("the disk is gone")], vec![0]),
        // Twice at once is once.
        (7, vec![changed("settings"), changed("settings")], vec![0]),
        // It was gone and is there again.
        (8, vec![], vec![]),
        (9, vec![failed("full")], vec![]),
        (DAY, vec![failed("full"), failed("away")], vec![]),
        (DAY + 1, vec![failed("full"), failed("away")], vec![0]),
        (DAY + 2, vec![failed("full"), failed("away")], vec![]),
        (DAY + 3, vec![failed("full"), failed("away")], vec![1]),
        (2 * DAY, vec![failed("full")], vec![]),
        (2 * DAY + 1, vec![failed("full")], vec![0]),
    ];
    let mut reports = Reports::default();
    for (minute, found, told) in looks {
        let now = Timestamp::constant(minute * 60, 0);
        let expected: Vec<Report> = { told.iter() }
            .filter_map(|&place: &usize| found.get(place).cloned())
            .collect();
        assert_eq!(expected.len(), told.len());
        assert_eq!(reports.due(found, now), expected, "minute {minute}");
    }
}

#[test]
fn a_refused_commit_is_one_problem_whatever_follows_it() {
    let refusal = |byte: u8, reason| Refusal {
        commit: CommitId::from_bytes([byte; 20]),
        signer: None,
        key: None,
        reason,
    };
    let held = |environment: &str, refusal: Option<Refusal>, remote: u8| {
        let remote = CommitId::from_bytes([remote; 20]);
        Report::Held(Box::new(BranchUpdate {
            environment: EnvironmentName::new(environment).unwrap(),
            branch: BranchName::new("main").unwrap(),
            status: UpdateStatus::Refused {
                local: served_commit(),
                remote: remote.clone(),
            },
            remote: Some(remote),
            verified: 0,
            refusal,
        }))
    };
    let unsigned = |byte| Some(refusal(byte, RefusalReason::Unsigned));
    let mut reports = Reports::default();
    let mut told = |report: Report| {
        let due = reports.due([report.clone()], Timestamp::UNIX_EPOCH);
        assert!(due.is_empty() || due == [report]);
        !due.is_empty()
    };
    assert!(told(held("production", unsigned(1), 1)));
    assert!(!told(held("production", unsigned(1), 2)));
    assert!(told(held("staging", unsigned(1), 2)));
    assert!(told(held("production", unsigned(2), 2)));
    assert!(told(held(
        "production",
        Some(refusal(2, RefusalReason::BadSignature)),
        2
    )));
    // Without one, it is the history that is another.
    assert!(told(held("production", None, 2)));
    assert!(!told(held("production", None, 2)));
    assert!(told(held("production", None, 3)));
}

/// Each is counted by what became of the commit; without the working copy, the site is served.
#[test]
fn each_problem_has_the_outcome_that_is_counted() {
    assert_eq!(waiting(Why::Behind).outcome(), Some("behind"));
    assert_eq!(waiting(Why::Missing).outcome(), Some("missing"));
    assert_eq!(failed("full").outcome(), Some("failed"));
    assert_eq!(Report::WorkingCopy("x".to_owned()).outcome(), None);
    let held = Report::Held(Box::new(BranchUpdate {
        environment: EnvironmentName::new("production").unwrap(),
        branch: BranchName::new("main").unwrap(),
        status: UpdateStatus::Missing { local: None },
        remote: None,
        verified: 0,
        refusal: None,
    }));
    assert_eq!(held.outcome(), Some("refused"));
}
