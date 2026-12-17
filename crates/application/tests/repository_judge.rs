//! Contract tests of `judge` (specs/008-commit-signer-verification/data-model.md `RefusalReason`;
//! FR-010): every combination of what can be wrong gives the first reason in order.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

#[path = "support/signed.rs"]
#[expect(dead_code, reason = "these tests use only part of the signed site")]
mod signed;
mod support;

use application::policy::load_policy_at;
use application::repository::{ChangedPath, Evidence, SignatureError, judge};
use domain::policy::{IdentityName, RuleId, SigningKey};
use domain::repository::{CommitId, CommitVerdict, Refusal, RefusalReason, RepositoryPath};
use signed::{Site, key};
use testkit::fakes::{FakeMetrics, FakePolicyEngine};

fn valid(path: &str) -> ChangedPath {
    ChangedPath::Valid(RepositoryPath::new(path).unwrap())
}

fn refused(path: &str) -> ChangedPath {
    ChangedPath::Refused(path.to_owned())
}

#[test]
fn the_first_broken_rule_is_the_reason() {
    let site = Site::new();
    let clone = site.cloned();
    let policy = load_policy_at(&clone, &site.files, &site.engine, &site.trusted)
        .unwrap()
        .unwrap();
    let commit = CommitId::from_bytes([9; 20]);
    let signatures: [Option<Result<SigningKey, SignatureError>>; 7] = [
        None,
        Some(Err(SignatureError::Unsupported)),
        Some(Err(SignatureError::Bad)),
        Some(Ok(key("stranger"))),
        Some(Ok(key("old"))),
        Some(Ok(key("bo"))),
        Some(Ok(key("ana"))),
    ];
    let path_sets = [
        vec![],
        vec![valid("content/b.md"), valid("content/a.md")],
        vec![valid("site.toml"), valid("content/a.md"), valid("a.md")],
        vec![valid("site.toml"), refused("z/.git"), refused("b/.git")],
    ];
    let mut reasons = std::collections::BTreeSet::new();
    for signature in &signatures {
        for valid_policy in [true, false] {
            for (index, paths) in path_sets.iter().enumerate() {
                let verdict = judge(
                    &site.engine,
                    &site.metrics,
                    &commit,
                    &Evidence {
                        signature: signature.clone(),
                        policy: valid_policy.then_some(&policy),
                        paths,
                    },
                );
                let given = signature.clone().and_then(Result::ok);
                let name = ["old", "bo", "ana"]
                    .into_iter()
                    .find(|name| given == Some(key(name)));
                let reason = match (signature, valid_policy, name, index) {
                    (None, ..) => Some(RefusalReason::Unsigned),
                    (Some(Err(SignatureError::Unsupported)), ..) => {
                        Some(RefusalReason::UnsupportedSignature)
                    }
                    (Some(Err(SignatureError::Bad)), ..) => Some(RefusalReason::BadSignature),
                    (_, false, ..) => Some(RefusalReason::InvalidParentPolicy),
                    (_, _, None, _) => Some(RefusalReason::UnknownSigner),
                    (_, _, Some("old"), _) => Some(RefusalReason::DisabledSigner),
                    (_, _, _, 3) => Some(RefusalReason::RefusedPath {
                        path: "b/.git".to_owned(),
                    }),
                    (_, _, Some("bo"), 2) => Some(RefusalReason::NotAuthorized {
                        path: "a.md".to_owned(),
                        rule: None,
                    }),
                    _ => None,
                };
                let signer = name
                    .filter(|_| valid_policy)
                    .map(|name| IdentityName::new(name).unwrap());
                let fingerprint = given.map(|key| key.fingerprint().clone());
                let expected = match reason {
                    Some(reason) => {
                        reasons.insert(reason.kind());
                        CommitVerdict::Refused(Refusal {
                            commit: commit.clone(),
                            signer,
                            key: fingerprint,
                            reason,
                        })
                    }
                    None => CommitVerdict::Accepted {
                        signer: signer.unwrap(),
                        key: fingerprint.unwrap(),
                    },
                };
                assert_eq!(verdict, expected, "{signature:?} {valid_policy} {paths:?}");
            }
        }
    }
    assert_eq!(reasons.len(), 8, "{reasons:?}");
}

#[test]
fn a_rule_that_forbids_a_path_is_named() {
    let site = Site::new();
    let clone = site.cloned();
    let engine =
        FakePolicyEngine::default().forbidding(domain::policy::Action::RepositoryChange, "frozen");
    let policy = load_policy_at(&clone, &site.files, &engine, &site.trusted)
        .unwrap()
        .unwrap();
    let verdict = judge(
        &engine,
        &FakeMetrics::default(),
        &site.trusted,
        &Evidence {
            signature: Some(Ok(key("ana"))),
            policy: Some(&policy),
            paths: &[valid("site.toml")],
        },
    );
    assert_eq!(
        verdict.refusal().map(|refusal| refusal.reason.clone()),
        Some(RefusalReason::NotAuthorized {
            path: "site.toml".to_owned(),
            rule: Some(RuleId::new("frozen")),
        })
    );
}
