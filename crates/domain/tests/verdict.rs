//! Contract tests for verdicts on commits (specs/008-commit-signer-verification/data-model.md
//! "Repository").

use domain::configuration::{BranchName, InvalidValue};
use domain::policy::{IdentityName, KeyFingerprint, RuleId, SigningKey};
use domain::repository::{CommitId, CommitVerdict, Refusal, RefusalReason, VerifiedRecord};

type TestResult = Result<(), InvalidValue>;

const A: &str = "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b";
const B: &str = "9f8e7d6c5b4a39281706f5e4d3c2b1a098765432";
const KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIC7pTlN1laDT6iFyPKIt8hD5lCF+l35ER6mNseZFEha0 ana";
const SHOWN: &str = "SHA256:OFQ/ueQbrVt02DGMQdRjRubNIMqML7xSQLKEWcTyb24";

fn fingerprint() -> Result<KeyFingerprint, InvalidValue> {
    SigningKey::parse(KEY).map(|key| key.fingerprint().clone())
}

#[test]
fn every_reason_has_a_kind_and_a_text() -> TestResult {
    let path = "policy/roles.toml".to_owned();
    let cases = [
        (
            RefusalReason::ReversedMerge,
            "reversed_merge",
            "it merges the branch into another line of history; rebase, or merge into the branch \
             instead"
                .to_owned(),
        ),
        (
            RefusalReason::UnrelatedHistory,
            "unrelated_history",
            "it does not descend from the trusted commit or a verified commit".to_owned(),
        ),
        (
            RefusalReason::Unsigned,
            "unsigned",
            "it is not signed".to_owned(),
        ),
        (
            RefusalReason::UnsupportedSignature,
            "unsupported_signature",
            "its signature is not an SSH signature by a supported key type".to_owned(),
        ),
        (
            RefusalReason::BadSignature,
            "bad_signature",
            "its signature is not valid for its content".to_owned(),
        ),
        (
            RefusalReason::UnknownSigner,
            "unknown_signer",
            format!("key {SHOWN} belongs to no admin in the policy"),
        ),
        (
            RefusalReason::DisabledSigner,
            "disabled_signer",
            format!("admin:bob is disabled (key {SHOWN})"),
        ),
        (
            RefusalReason::InvalidParentPolicy,
            "invalid_parent_policy",
            "the trusted commit's policy is invalid".to_owned(),
        ),
        (
            RefusalReason::RefusedPath {
                path: "a:b".to_owned(),
            },
            "refused_path",
            "it changes a:b, which cannot be part of a site".to_owned(),
        ),
        (
            RefusalReason::NotAuthorized {
                path: path.clone(),
                rule: None,
            },
            "not_authorized",
            format!("admin:bob may not change policy/roles.toml (key {SHOWN})"),
        ),
        (
            RefusalReason::NotAuthorized {
                path,
                rule: Some(RuleId::new("policy/lock.cedar#1")),
            },
            "not_authorized",
            format!(
                "admin:bob may not change policy/roles.toml (key {SHOWN}) by policy/lock.cedar#1"
            ),
        ),
        (
            RefusalReason::InvalidPolicy,
            "invalid_policy",
            "its policy is invalid".to_owned(),
        ),
    ];
    let mut reasons = Vec::new();
    for (reason, kind, text) in cases {
        assert_eq!(reason.kind(), kind);
        let refusal = Refusal {
            commit: CommitId::parse(A)?,
            signer: Some(IdentityName::new("bob")?),
            key: Some(fingerprint()?),
            reason: reason.clone(),
        };
        assert_eq!(refusal.to_string(), text);
        reasons.push(reason);
    }
    // The order declared is the order checked.
    assert!(reasons.is_sorted());
    Ok(())
}

#[test]
fn paths_in_a_refusal_never_contain_control_characters() -> TestResult {
    let refusal = Refusal {
        commit: CommitId::parse(A)?,
        signer: None,
        key: None,
        reason: RefusalReason::RefusedPath {
            path: "a\u{1b}[31m\nb".to_owned(),
        },
    };
    let text = refusal.to_string();
    assert!(!text.contains(char::is_control), "{text:?}");
    assert!(text.contains("a\\u{1b}[31m\\nb"), "{text}");
    Ok(())
}

#[test]
fn a_refusal_without_a_known_signer_says_so() -> TestResult {
    let refusal = Refusal {
        commit: CommitId::parse(A)?,
        signer: None,
        key: None,
        reason: RefusalReason::DisabledSigner,
    };
    assert_eq!(
        refusal.to_string(),
        "an unknown signer is disabled (key unknown)"
    );
    Ok(())
}

#[test]
fn a_verdict_is_accepted_or_names_its_refusal() -> TestResult {
    let accepted = CommitVerdict::Accepted {
        signer: IdentityName::new("ana")?,
        key: fingerprint()?,
    };
    assert!(accepted.refusal().is_none());
    let refusal = Refusal {
        commit: CommitId::parse(A)?,
        signer: None,
        key: None,
        reason: RefusalReason::Unsigned,
    };
    let refused = CommitVerdict::Refused(refusal.clone());
    assert_eq!(refused.refusal(), Some(&refusal));
    assert_ne!(accepted, refused);
    Ok(())
}

#[test]
fn a_record_holds_one_commit_for_each_branch() -> TestResult {
    let (main, staging) = (BranchName::new("main")?, BranchName::new("staging")?);
    let (a, b) = (CommitId::parse(A)?, CommitId::parse(B)?);
    let empty = VerifiedRecord::default();
    assert_eq!(empty.get(&main), None);
    assert_eq!(empty.iter().count(), 0);
    let record = empty
        .clone()
        .with(staging.clone(), a.clone())
        .with(main.clone(), a.clone())
        .with(main.clone(), b.clone());
    assert_eq!(record.get(&main), Some(&b));
    assert_eq!(record.get(&staging), Some(&a));
    assert_eq!(
        record.iter().collect::<Vec<_>>(),
        [(&main, &b), (&staging, &a)]
    );
    assert_ne!(record, empty);
    Ok(())
}
