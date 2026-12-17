//! Pulling and the startup check, with commit verification (specs/008-commit-signer-verification,
//! research R5, R6, R12; FR-012 to FR-017, FR-020), against the fakes.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

#[path = "support/signed.rs"]
#[expect(dead_code, reason = "these tests use only part of the signed site")]
mod signed;
mod support;

use std::path::PathBuf;

use application::repository::{
    BranchMove, GitError, SiteRepository as _, pull, verify_environments,
};
use domain::configuration::{BranchName, RepositorySource};
use domain::repository::{
    BranchUpdate, CommitId, PullOutcome, UpdateStatus, VerifiedRecord, WorkingCopyUpdate,
};
use signed::{IDENTITIES, Site, by, clone_path, key, source};
use support::abs;
use testkit::fakes::{FakeCommit, FakeCredentials, FakeRepository};

/// The update of `main`, the branch of the first environment.
fn main_of(outcome: &PullOutcome) -> &BranchUpdate {
    outcome.updates.first().unwrap()
}

/// The update of `staging`, the branch of the second environment.
fn staging_of(outcome: &PullOutcome) -> &BranchUpdate {
    outcome.updates.get(1).unwrap()
}

/// The refused commit of `update` and its reason's name.
fn refusal(update: &BranchUpdate) -> Option<(&CommitId, &'static str)> {
    update
        .refusal
        .as_ref()
        .map(|refusal| (&refusal.commit, refusal.reason.kind()))
}

fn unsigned(text: &str) -> FakeCommit {
    FakeCommit::default().file("content/u.md", text)
}

/// Moves the local `branch` to `to`, which the remote has, as an operator could by hand.
fn move_by_hand(clone: &FakeRepository, branch: &BranchName, to: &CommitId) {
    let _ = clone
        .fetch(
            &source(),
            std::slice::from_ref(branch),
            &FakeCredentials::default(),
        )
        .unwrap();
    clone
        .move_branches(&[BranchMove {
            branch: branch.clone(),
            from: clone.head(branch).unwrap(),
            to: to.clone(),
        }])
        .unwrap();
}

#[test]
fn branches_move_to_their_last_verified_commits_after_those_are_recorded() {
    let site = Site::new();
    let clone = site.cloned();
    let good = site.main(by("bo", "content/a.md", "a"));
    let staging = site.staging(by("ana", "site.toml", "2"));
    let bad = site.main(unsigned("u"));
    let tip = site.main(by("ana", "site.toml", "3"));
    let outcome = site.pull(&clone).unwrap();
    assert!(!outcome.is_clean());
    let main = main_of(&outcome);
    assert_eq!(
        main.status,
        UpdateStatus::FastForward {
            from: site.trusted.clone(),
            to: good.clone()
        }
    );
    assert_eq!(main.remote.as_ref(), Some(&tip));
    assert_eq!(main.verified, 1);
    assert_eq!(refusal(main), Some((&bad, "unsigned")));
    let other = staging_of(&outcome);
    assert_eq!(other.status, UpdateStatus::Created(staging.clone()));
    assert_eq!((other.verified, refusal(other)), (2, None));
    assert_eq!(
        outcome.working_copy,
        WorkingCopyUpdate::Updated {
            from: Some(site.trusted.clone()),
            to: good.clone()
        }
    );
    let record = VerifiedRecord::default()
        .with(site.names.main.clone(), good)
        .with(site.names.staging.clone(), staging);
    assert_eq!(clone.verified(), Ok(record));
    let calls = site.fakes.calls();
    let at = |operation| calls.iter().position(|call| *call == operation).unwrap();
    assert!(at("record_verified") < at("move_branches"));
}

#[test]
fn a_pull_with_nothing_new_judges_nothing_and_writes_no_record() {
    let site = Site::new();
    let clone = site.cloned();
    let _ = site.main(by("bo", "content/a.md", "a"));
    let _ = site.staging(by("bo", "content/b.md", "b"));
    let _ = site.pull(&clone).unwrap();
    let before = site.fakes.calls().len();
    let outcome = site.pull(&clone).unwrap();
    assert!(outcome.is_clean());
    assert!(
        outcome
            .updates
            .iter()
            .all(|u| matches!(u.status, UpdateStatus::Current(_)) && u.verified == 0)
    );
    let calls = site.fakes.calls().split_off(before);
    for operation in ["changed_paths", "record_verified", "read"] {
        assert!(!calls.contains(&operation), "{operation}");
    }
}

#[test]
fn removing_the_refused_commit_lets_the_branch_move_on() {
    let site = Site::new();
    let clone = site.cloned();
    let good = site.main(by("bo", "content/a.md", "a"));
    let _ = site.main(unsigned("u"));
    let _ = site.pull(&clone).unwrap();
    let fixed = site.main(by("bo", "content/a.md", "b").from(Some(&good)));
    let outcome = site.pull(&clone).unwrap();
    assert_eq!(
        main_of(&outcome).status,
        UpdateStatus::FastForward {
            from: good,
            to: fixed
        }
    );
    assert_eq!(main_of(&outcome).verified, 1);
    assert_eq!(refusal(main_of(&outcome)), None);
}

#[test]
fn a_new_branch_without_a_verified_commit_is_not_created() {
    let site = Site::new();
    let clone = site.cloned();
    let root = site.staging(by("ana", "site.toml", "other").from(None));
    let outcome = site.pull(&clone).unwrap();
    let staging = staging_of(&outcome);
    assert_eq!(staging.status, UpdateStatus::Missing { local: None });
    assert_eq!(staging.remote.as_ref(), Some(&root));
    assert_eq!(refusal(staging), Some((&root, "unrelated_history")));
    assert_eq!(clone.head(&site.names.staging), Ok(None));
    assert_eq!(
        clone.verified(),
        Ok(VerifiedRecord::default().with(site.names.main.clone(), site.trusted.clone()))
    );
}

#[test]
fn a_damaged_record_counts_as_empty_and_a_failing_one_stops_the_pull() {
    let site = Site::new();
    let clone = site.cloned();
    let tip = site.main(by("bo", "content/a.md", "a"));
    let _ = site.staging(by("bo", "content/b.md", "b"));
    let _ = site.pull(&clone).unwrap();
    site.fakes.fail(
        "verified",
        GitError::Damaged {
            reason: "line 1".to_owned(),
        },
    );
    let outcome = site.pull(&clone).unwrap();
    assert!(outcome.is_clean());
    assert_eq!(main_of(&outcome).verified, 1);
    assert_eq!(clone.verified().unwrap().get(&site.names.main), Some(&tip));
}

#[test]
fn a_recorded_commit_the_repository_lost_is_ignored() {
    let site = Site::new();
    let clone = site.cloned();
    let gone = CommitId::from_bytes([3; 20]);
    let record = VerifiedRecord::default().with(site.names.main.clone(), gone);
    clone.record_verified(&record).unwrap();
    let tip = site.main(by("bo", "content/a.md", "a"));
    let outcome = site.pull(&clone).unwrap();
    assert_eq!(main_of(&outcome).status.after(), Some(&tip));
    assert_eq!(clone.verified().unwrap().get(&site.names.main), Some(&tip));
}

#[test]
fn a_repository_without_the_trusted_commit_is_not_pulled_or_served() {
    let site = Site::new();
    let clone = site.cloned();
    let other = CommitId::from_bytes([3; 20]);
    let verification = site.verification(&other, &site.metrics);
    let missing = GitError::TrustedCommitMissing {
        commit: other.clone(),
    };
    let pulled = pull(
        &clone,
        Some(&source()),
        &site.names.environments,
        &FakeCredentials::default(),
        &verification,
    );
    assert_eq!(pulled, Err(missing.clone()));
    let started = verify_environments(&clone, &site.names.environments, &verification);
    assert_eq!(started, Err(missing));
}

#[test]
fn a_newly_trusted_commit_is_trusted_with_its_history() {
    let site = Site::new();
    let clone = site.cloned();
    let unsigned = site.main(unsigned("u"));
    let outcome = site.pull(&clone).unwrap();
    assert_eq!(refusal(main_of(&outcome)), Some((&unsigned, "unsigned")));
    let tip = site.main(by("bo", "content/a.md", "a"));
    let outcome = pull(
        &clone,
        Some(&source()),
        &site.names.environments,
        &FakeCredentials::default(),
        &site.verification(&unsigned, &site.metrics),
    )
    .unwrap();
    assert_eq!(main_of(&outcome).status.after(), Some(&tip));
    assert_eq!(main_of(&outcome).verified, 1);
}

#[test]
fn a_merge_into_the_branch_is_followed() {
    let site = Site::new();
    let clone = site.cloned();
    let feature = site.staging(by("bo", "content/s.md", "s"));
    let _ = site.main(by("ana", "site.toml", "2"));
    let _ = site.pull(&clone).unwrap();
    let merge = site.main(by("ana", "content/s.md", "s").merging(&feature));
    let outcome = site.pull(&clone).unwrap();
    assert_eq!(main_of(&outcome).status.after(), Some(&merge));
    assert_eq!(refusal(main_of(&outcome)), None);
}

/// `site`, pulled after `ana` was removed, then merged by `ana` into a line of their own that
/// starts before that. Gives the clone, the verified commit, and the merge.
fn reversed(site: &Site) -> (FakeRepository, CommitId, CommitId) {
    let clone = site.cloned();
    let removed = site.main(by("ana", IDENTITIES, "cy alone"));
    let _ = site.staging(by("cy", "content/s.md", "s"));
    let outcome = site.pull(&clone).unwrap();
    assert!(outcome.is_clean(), "{outcome:?}");
    let _ = site.main(by("ana", "content/x.md", "x").from(Some(&site.trusted)));
    let merge = site.main(by("ana", IDENTITIES, "people").merging(&removed));
    (clone, removed, merge)
}

#[test]
fn a_removed_admin_cannot_merge_the_branch_into_a_line_of_their_own() {
    let site = Site::new();
    let (clone, removed, merge) = reversed(&site);
    let _ = site.main(by("ana", "content/x.md", "y"));
    let outcome = site.pull(&clone).unwrap();
    let main = main_of(&outcome);
    assert_eq!(main.status, UpdateStatus::Current(removed.clone()));
    assert_eq!(refusal(main), Some((&merge, "reversed_merge")));
    assert!(!outcome.is_clean());
    assert_eq!(
        clone.verified().unwrap().get(&site.names.main),
        Some(&removed)
    );
    // Nor when the branch is moved there by hand.
    move_by_hand(&clone, &site.names.main, &merge);
    let outcome = site.startup(&clone).unwrap();
    let main = main_of(&outcome);
    assert_eq!(
        main.status,
        UpdateStatus::Restored {
            from: merge.clone(),
            to: removed
        }
    );
    assert_eq!(refusal(main), Some((&merge, "reversed_merge")));
}

#[test]
fn a_branch_at_an_unverified_commit_moves_back_when_pulled() {
    let site = Site::new();
    let clone = site.cloned();
    let bad = site.main(unsigned("u"));
    move_by_hand(&clone, &site.names.main, &bad);
    let outcome = site.pull(&clone).unwrap();
    assert_eq!(
        main_of(&outcome).status,
        UpdateStatus::Restored {
            from: bad,
            to: site.trusted.clone()
        }
    );
    assert_eq!(clone.head(&site.names.main), Ok(Some(site.trusted.clone())));
}

#[test]
fn a_branch_stops_at_a_change_not_allowed_and_at_an_invalid_policy() {
    for (commit, reason) in [
        (by("bo", "site.toml", "2"), "not_authorized"),
        (by("ana", IDENTITIES, "nonsense"), "invalid_policy"),
    ] {
        let site = Site::new();
        let clone = site.cloned();
        let refused = site.main(commit);
        let outcome = site.pull(&clone).unwrap();
        let main = main_of(&outcome);
        assert_eq!(main.status, UpdateStatus::Current(site.trusted.clone()));
        assert_eq!(refusal(main), Some((&refused, reason)));
    }
}

#[test]
fn a_rewritten_branch_stays_and_its_commits_are_not_judged() {
    let site = Site::new();
    let clone = site.cloned();
    let local = site.main(by("bo", "content/a.md", "a"));
    let _ = site.pull(&clone).unwrap();
    let remote = site.main(unsigned("u").from(Some(&site.trusted)));
    let outcome = site.pull(&clone).unwrap();
    let main = main_of(&outcome);
    assert_eq!(main.status, UpdateStatus::Refused { local, remote });
    assert_eq!(refusal(main), None);
    let without = pull(
        &clone,
        None,
        &site.names.environments,
        &FakeCredentials::default(),
        &site.verification(&site.trusted, &site.metrics),
    );
    assert_eq!(without, Err(GitError::NoSource));
}

#[test]
fn the_working_copy_never_moves_to_an_unverified_commit() {
    let site = Site::new();
    let clone = site.cloned();
    let bad = site.main(unsigned("u"));
    move_by_hand(&clone, &site.names.main, &bad);
    // The source named now has no such branch, so the branch stays where it was put.
    let empty = RepositorySource::Local(PathBuf::from(abs("/empty")));
    let _ = site.fakes.remote(&empty);
    let outcome = pull(
        &clone,
        Some(&empty),
        &site.names.environments,
        &FakeCredentials::default(),
        &site.verification(&site.trusted, &site.metrics),
    )
    .unwrap();
    assert_eq!(
        main_of(&outcome).status,
        UpdateStatus::Missing { local: Some(bad) }
    );
    assert_eq!(outcome.working_copy, WorkingCopyUpdate::Unchanged);
    let files = site.fakes.repository(&clone_path()).working_copy();
    assert!(!files.contains_key("content/u.md"));
}

// The startup check (User Story 4).

#[test]
fn startup_records_what_it_verifies_and_contacts_no_remote() {
    let site = Site::new();
    let clone = site.cloned();
    let outcome = site.startup(&clone).unwrap();
    assert_eq!(
        main_of(&outcome).status,
        UpdateStatus::Current(site.trusted.clone())
    );
    assert_eq!(main_of(&outcome).remote, None);
    assert_eq!(
        staging_of(&outcome).status,
        UpdateStatus::Missing { local: None }
    );
    assert!(!site.fakes.calls().contains(&"fetch"));
    let good = site.main(by("bo", "content/a.md", "a"));
    move_by_hand(&clone, &site.names.main, &good);
    let outcome = site.startup(&clone).unwrap();
    assert_eq!(
        main_of(&outcome).status,
        UpdateStatus::Current(good.clone())
    );
    assert_eq!(main_of(&outcome).verified, 1);
    assert_eq!(clone.verified().unwrap().get(&site.names.main), Some(&good));
    // The record covers it, and an older commit of it, without judging anything again.
    move_by_hand(&clone, &site.names.main, &site.trusted);
    let outcome = site.startup(&clone).unwrap();
    assert_eq!(
        main_of(&outcome).status,
        UpdateStatus::Current(site.trusted.clone())
    );
    assert_eq!(main_of(&outcome).verified, 0);
}

#[test]
fn startup_moves_a_refused_branch_back_to_its_last_verified_commit() {
    let site = Site::new();
    let clone = site.cloned();
    let good = site.main(by("bo", "content/a.md", "a"));
    let _ = site.startup(&clone).unwrap();
    let bad = site.main(unsigned("u"));
    move_by_hand(&clone, &site.names.main, &bad);
    let outcome = site.startup(&clone).unwrap();
    assert_eq!(
        main_of(&outcome).status,
        UpdateStatus::Restored {
            from: bad.clone(),
            to: good.clone()
        }
    );
    assert_eq!(refusal(main_of(&outcome)), Some((&bad, "unsigned")));
    assert_eq!(
        outcome.working_copy,
        WorkingCopyUpdate::Updated {
            from: Some(site.trusted.clone()),
            to: good
        }
    );
}

#[test]
fn startup_takes_another_branch_s_verified_commit_but_no_unrelated_one() {
    let site = Site::new();
    let clone = site.cloned();
    let main = site.main(by("bo", "content/a.md", "a"));
    let staging = site.staging(by("bo", "content/s.md", "s").from(Some(&site.trusted)));
    let _ = site.pull(&clone).unwrap();
    move_by_hand(&clone, &site.names.staging, &main);
    let outcome = site.startup(&clone).unwrap();
    assert_eq!(
        staging_of(&outcome).status,
        UpdateStatus::Current(main.clone())
    );
    assert_eq!(refusal(staging_of(&outcome)), None);
    let aside = site.staging(by("bo", "content/s.md", "t").from(Some(&staging)));
    move_by_hand(&clone, &site.names.main, &staging);
    let _ = site.startup(&clone).unwrap();
    move_by_hand(&clone, &site.names.staging, &aside);
    let outcome = site.startup(&clone).unwrap();
    assert_eq!(
        staging_of(&outcome).status,
        UpdateStatus::Restored {
            from: aside.clone(),
            to: main
        }
    );
    assert_eq!(
        refusal(staging_of(&outcome)),
        Some((&aside, "unrelated_history"))
    );
}

#[test]
fn startup_falls_back_to_the_trusted_commit() {
    let site = Site::new();
    let clone = site.cloned();
    let root = site.main(FakeCommit::default().signed_by(&key("ana")).from(None));
    move_by_hand(&clone, &site.names.main, &root);
    let outcome = site.startup(&clone).unwrap();
    assert_eq!(
        main_of(&outcome).status,
        UpdateStatus::Restored {
            from: root.clone(),
            to: site.trusted.clone()
        }
    );
    assert_eq!(
        refusal(main_of(&outcome)),
        Some((&root, "unrelated_history"))
    );
}

/// Checks that `run` gives the error of every repository call it makes, whichever fails:
/// `prepare` makes the same situation each time.
fn every_failure_is_returned(
    prepare: impl Fn() -> (Site, FakeRepository),
    run: impl Fn(&Site, &FakeRepository) -> Result<PullOutcome, GitError>,
) {
    let (site, clone) = prepare();
    let before = site.fakes.calls().len();
    let _ = run(&site, &clone).unwrap();
    let calls = site.fakes.calls().split_off(before);
    assert!(calls.len() > 10, "{calls:?}");
    for (index, operation) in calls.iter().enumerate() {
        let (site, clone) = prepare();
        let broken = GitError::Io {
            path: clone_path(),
            reason: format!("call {index}"),
        };
        site.fakes.fail_after(index, broken.clone());
        assert_eq!(run(&site, &clone), Err(broken), "call {index}: {operation}");
    }
}

#[test]
fn every_failing_call_stops_a_pull_or_a_startup_check() {
    let changed = || {
        let site = Site::new();
        let clone = site.cloned();
        let _ = site.main(by("ana", IDENTITIES, "with cy"));
        let _ = site.staging(by("ana", IDENTITIES, "with cy"));
        let _ = site.pull(&clone).unwrap();
        let _ = site.main(by("ana", IDENTITIES, "people"));
        (site, clone)
    };
    every_failure_is_returned(changed, Site::pull);
    let merged = || {
        let site = Site::new();
        let (clone, _, _) = reversed(&site);
        (site, clone)
    };
    every_failure_is_returned(merged, Site::pull);
    let moved = || {
        let site = Site::new();
        let (clone, _, merge) = reversed(&site);
        move_by_hand(&clone, &site.names.main, &merge);
        let aside = site.staging(by("cy", "content/t.md", "t").from(Some(&site.trusted)));
        move_by_hand(&clone, &site.names.staging, &aside);
        (site, clone)
    };
    every_failure_is_returned(moved, Site::startup);
    let unrecorded = || {
        let site = Site::new();
        let clone = site.cloned();
        let tip = site.main(by("ana", "site.toml", "2"));
        move_by_hand(&clone, &site.names.main, &tip);
        (site, clone)
    };
    every_failure_is_returned(unrecorded, Site::startup);
}
