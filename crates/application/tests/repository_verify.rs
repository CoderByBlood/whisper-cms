//! Contract tests of `verify_commits` and `Chain::stop` with the fakes (research R3 to R5; FR-009 to
//! FR-014, SC-004).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

#[path = "support/signed.rs"]
#[expect(dead_code, reason = "these tests use only part of the signed site")]
mod signed;
mod support;

use application::repository::{SiteRepository as _, Stop};
use domain::repository::{CommitId, RefusalReason};
use signed::{IDENTITIES, Site, by, key, source};
use testkit::fakes::{FakeCommit, FakeCredentials, FakeRepository};

/// A clone of `site` with its remote branches fetched.
fn fetched(site: &Site) -> FakeRepository {
    let clone = site.cloned();
    let branches = [site.names.main.clone(), site.names.staging.clone()];
    let _ = clone
        .fetch(&source(), &branches, &FakeCredentials::default())
        .unwrap();
    clone
}

/// How far `site`'s history to `tip` may be followed.
fn stop(site: &Site, tip: &CommitId) -> Stop {
    site.verify(&fetched(site), std::slice::from_ref(tip))
        .stop(tip)
}

/// The commit, the number verified, and the refused commit and its reason's name of `stop`.
fn seen(stop: &Stop) -> (Option<&CommitId>, usize, Option<(&CommitId, &'static str)>) {
    (
        stop.commit.as_ref(),
        stop.verified,
        stop.refusal
            .as_ref()
            .map(|refusal| (&refusal.commit, refusal.reason.kind())),
    )
}

/// The calls of `operation` since the clone was made.
fn calls(site: &Site, operation: &str) -> usize {
    site.fakes
        .calls()
        .iter()
        .filter(|call| **call == operation)
        .count()
}

/// The verdicts counted, as outcome and reason.
fn counted(site: &Site) -> Vec<(&'static str, &'static str)> {
    let label = |labels: &[(&'static str, &'static str)], name: &str| {
        labels
            .iter()
            .find(|(key, _)| *key == name)
            .map_or("", |(_, value)| *value)
    };
    site.metrics
        .recorded()
        .iter()
        .filter(|metric| metric.name == "whisper.git.commits")
        .map(|metric| {
            (
                label(&metric.labels, "outcome"),
                label(&metric.labels, "reason"),
            )
        })
        .collect()
}

#[test]
fn a_history_of_accepted_commits_is_followed_to_its_end() {
    let site = Site::new();
    let _ = site.main(by("ana", "site.toml", "2"));
    let tip = site.main(by("bo", "content/a.md", "a"));
    assert_eq!(seen(&stop(&site, &tip)), (Some(&tip), 2, None));
    assert_eq!(counted(&site), [("accepted", "none"); 2]);
}

#[test]
fn a_history_stops_at_its_first_refused_commit_and_nothing_after_it_is_judged() {
    let site = Site::new();
    let good = site.main(by("bo", "content/a.md", "a"));
    let unsigned = site.main(FakeCommit::default().file("content/a.md", "b"));
    let tip = site.main(by("bo", "site.toml", "not allowed either"));
    let _ = site.main(by("ana", "site.toml", "3"));
    assert_eq!(
        seen(&stop(&site, &tip)),
        (Some(&good), 1, Some((&unsigned, "unsigned")))
    );
    assert_eq!(
        counted(&site),
        [("accepted", "none"), ("refused", "unsigned")]
    );
}

#[test]
fn each_reason_refuses_its_commit() {
    let refused = |commit: FakeCommit| {
        let site = Site::new();
        let tip = site.main(commit);
        let stop = stop(&site, &tip);
        assert_eq!(stop.commit.as_ref(), Some(&site.trusted));
        assert_eq!(stop.verified, 0);
        stop.refusal.unwrap().reason
    };
    let edit = || FakeCommit::default().file("content/a.md", "a");
    assert_eq!(refused(edit()), RefusalReason::Unsigned);
    assert_eq!(
        refused(edit().with_signature(b"-----BEGIN PGP SIGNATURE-----")),
        RefusalReason::UnsupportedSignature
    );
    assert_eq!(
        refused(edit().with_signature(&testkit::fakes::FakeSignatures::sign(
            &key("ana"),
            b"something else"
        ))),
        RefusalReason::BadSignature
    );
    assert_eq!(
        refused(edit().signed_by(&key("stranger"))),
        RefusalReason::UnknownSigner
    );
    assert_eq!(
        refused(edit().signed_by(&key("old"))),
        RefusalReason::DisabledSigner
    );
    assert_eq!(
        refused(edit().refused_path("a/.git").signed_by(&key("ana"))),
        RefusalReason::RefusedPath {
            path: "a/.git".to_owned()
        }
    );
    assert_eq!(
        refused(by("bo", "site.toml", "2")),
        RefusalReason::NotAuthorized {
            path: "site.toml".to_owned(),
            rule: None
        }
    );
    assert_eq!(
        refused(by("ana", IDENTITIES, "not a policy")),
        RefusalReason::InvalidPolicy
    );
    assert_eq!(
        refused(
            FakeCommit::default()
                .without("site.toml")
                .signed_by(&key("bo"))
        ),
        RefusalReason::NotAuthorized {
            path: "site.toml".to_owned(),
            rule: None
        }
    );
}

#[test]
fn trees_are_compared_only_for_commits_of_a_signer() {
    let site = Site::new();
    let tip = site.main(by("stranger", "content/a.md", "a"));
    let _ = stop(&site, &tip);
    assert_eq!(calls(&site, "changed_paths"), 0);
}

#[test]
fn a_history_without_the_trusted_commit_is_unrelated() {
    let site = Site::new();
    let root = site.staging(by("ana", "site.toml", "other").from(None));
    let tip = site.staging(by("ana", "site.toml", "more"));
    assert_eq!(
        seen(&stop(&site, &tip)),
        (None, 0, Some((&root, "unrelated_history")))
    );
}

#[test]
fn commits_shared_by_branches_are_judged_once() {
    let site = Site::new();
    let shared = site.main(by("ana", "site.toml", "2"));
    let staging = site.staging(by("bo", "content/s.md", "s"));
    let main = site.main(by("bo", "site.toml", "3"));
    let clone = fetched(&site);
    let chain = site.verify(&clone, &[main.clone(), staging.clone()]);
    assert_eq!(
        seen(&chain.stop(&main)),
        (Some(&shared), 1, Some((&main, "not_authorized")))
    );
    assert_eq!(seen(&chain.stop(&staging)), (Some(&staging), 2, None));
    assert_eq!(counted(&site).len(), 3);
}

#[test]
fn a_merge_brings_in_commits_that_are_judged_too() {
    let site = Site::new();
    let feature = site.staging(by("bo", "content/s.md", "s"));
    let before = site.main(by("ana", "site.toml", "2"));
    let merge = site.main(by("ana", "content/s.md", "s").merging(&feature));
    let clone = fetched(&site);
    let tip = std::slice::from_ref(&merge);
    let accepted = site.verify(&clone, tip).stop(&merge);
    assert_eq!(seen(&accepted), (Some(&merge), 3, None));

    let unsigned = site.staging(FakeCommit::default().file("content/s.md", "t"));
    let merge = site.main(by("ana", "content/s.md", "t").merging(&unsigned));
    let clone = fetched_again(&site);
    let refused = site
        .verify(&clone, std::slice::from_ref(&merge))
        .stop(&merge);
    let (commit, verified, refusal) = seen(&refused);
    assert_ne!(commit, Some(&before));
    assert_eq!(verified, 3);
    assert_eq!(refusal, Some((&unsigned, "unsigned")));
}

/// The clone of `site`, with its remote branches fetched again.
fn fetched_again(site: &Site) -> FakeRepository {
    let clone = site.fakes.repository(&signed::clone_path());
    let branches = [site.names.main.clone(), site.names.staging.clone()];
    let _ = clone
        .fetch(&source(), &branches, &FakeCredentials::default())
        .unwrap();
    clone
}

// The policy governs its own changes (User Story 2).

#[test]
fn nobody_can_authorize_themselves() {
    let site = Site::new();
    let added = site.main(by("cy", IDENTITIES, "with cy"));
    let tip = site.main(by("cy", "content/a.md", "a"));
    assert_eq!(
        seen(&stop(&site, &tip)),
        (Some(&site.trusted), 0, Some((&added, "unknown_signer")))
    );
}

#[test]
fn a_new_admin_s_commits_are_accepted_after_the_one_that_adds_them() {
    let site = Site::new();
    let _ = site.main(by("ana", IDENTITIES, "with cy"));
    let tip = site.main(by("cy", "content/a.md", "a"));
    assert_eq!(seen(&stop(&site, &tip)), (Some(&tip), 2, None));
}

#[test]
fn removing_or_disabling_an_admin_refuses_only_their_later_commits() {
    for (people, reason) in [
        ("without bo", "unknown_signer"),
        ("bo disabled", "disabled_signer"),
    ] {
        let site = Site::new();
        let _ = site.main(by("bo", "content/a.md", "a"));
        let removed = site.main(by("ana", IDENTITIES, people));
        let later = site.main(by("bo", "content/a.md", "b"));
        assert_eq!(
            seen(&stop(&site, &later)),
            (Some(&removed), 2, Some((&later, reason))),
            "{people}"
        );
    }
}

#[test]
fn a_merge_is_judged_by_its_first_parent_s_policy() {
    // The side branch's policy would let cy merge; the main line's does not.
    let site = Site::new();
    let feature = site.staging(by("ana", IDENTITIES, "with cy"));
    let line = site.main(by("ana", "site.toml", "2"));
    let merge = site.main(by("cy", IDENTITIES, "with cy").merging(&feature));
    assert_eq!(
        seen(&stop(&site, &merge)),
        (Some(&line), 1, Some((&merge, "unknown_signer")))
    );
}

#[test]
fn an_invalid_policy_to_start_from_refuses_every_new_commit() {
    let site = Site::with_people("nonsense");
    let first = site.main(by("ana", IDENTITIES, "people"));
    let tip = site.main(by("ana", "content/a.md", "a"));
    let stop = stop(&site, &tip);
    assert_eq!(
        seen(&stop),
        (
            Some(&site.trusted),
            0,
            Some((&first, "invalid_parent_policy"))
        )
    );
}

#[test]
fn the_policy_is_loaded_again_only_when_a_commit_changes_it() {
    let site = Site::new();
    for n in 0..5 {
        let _ = site.main(by("bo", "content/a.md", &format!("{n}")));
    }
    let _ = site.main(by("ana", IDENTITIES, "with cy"));
    let tip = site.main(by("cy", "content/a.md", "c"));
    assert_eq!(seen(&stop(&site, &tip)), (Some(&tip), 7, None));
    assert_eq!(calls(&site, "list"), 2);
}
