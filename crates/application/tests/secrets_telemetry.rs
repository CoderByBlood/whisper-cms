//! The spans and metrics of the secrets use cases, in a test binary of its own: tracing caches
//! whether a call site is wanted, and tests running at the same time without a subscriber would
//! otherwise race with the capture (docs/contributing/observability.md). FR-015, FR-019.

use application::secrets::{
    NewSecret, SiteEnvironments, TrustedReader, list_secrets, read_secret, rekey, remove_secret,
    set_secret,
};
use domain::configuration::EnvironmentName;
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;
use testkit::fakes::{FakeKeySource, FakeSecretsStore};

const VALUE: &str = "s3cr3t-hunter2-value";

#[test]
fn each_operation_opens_one_span_with_its_kind_and_outcome_and_no_value() {
    let store = FakeSecretsStore::default();
    let keys = FakeKeySource::platform();
    let production = EnvironmentName::new("production").unwrap();
    let token = SecretName::new("git.remote.token").unwrap();
    let ((), captured) = testkit::telemetry::capture(|metrics| {
        let new = NewSecret {
            environment: "production",
            name: token.clone(),
            value: SecretValue::new(VALUE.as_bytes().to_vec()).unwrap(),
            now: Timestamp::UNIX_EPOCH,
        };
        set_secret(
            &store,
            &keys,
            metrics,
            SiteEnvironments::Defined(std::slice::from_ref(&production)),
            new,
        )
        .unwrap();
        list_secrets(&store, &keys, metrics).unwrap();
        let value = read_secret(
            &store,
            &keys,
            metrics,
            TrustedReader::CommitSigner,
            &production,
            &token,
        )
        .unwrap();
        assert_eq!(value.expose(), VALUE.as_bytes());
        rekey(&store, &keys, metrics, None).unwrap();
        remove_secret(&store, &keys, metrics, &production, &token).unwrap();
        remove_secret(&store, &keys, metrics, &production, &token).unwrap_err();
    });
    let spans: Vec<_> = captured
        .spans
        .iter()
        .filter(|s| s.name == "whisper.secrets.operation")
        .collect();
    let summary: Vec<(String, String)> = spans
        .iter()
        .map(|s| {
            let field = |key: &str| s.fields.get(key).cloned().unwrap_or_default();
            (field("operation"), field("outcome"))
        })
        .collect();
    let expected = [
        ("set", "success"),
        ("list", "success"),
        ("read", "success"),
        ("rekey", "success"),
        ("remove", "success"),
        ("remove", "missing"),
    ];
    assert_eq!(
        summary,
        expected
            .iter()
            .map(|(o, r)| ((*o).to_owned(), (*r).to_owned()))
            .collect::<Vec<_>>()
    );
    let read = spans
        .iter()
        .find(|s| s.fields.get("operation").map(String::as_str) == Some("read"))
        .unwrap();
    assert_eq!(
        read.fields.get("reader").map(String::as_str),
        Some("commit_signer")
    );
    assert_eq!(
        read.fields.get("name").map(String::as_str),
        Some("git.remote.token")
    );
    assert_eq!(
        read.fields.get("environment").map(String::as_str),
        Some("production")
    );
    // No value, in any span field, event, or metric label.
    let everything = format!("{captured:?}");
    assert!(!everything.contains(VALUE), "a value leaked into telemetry");
    assert!(
        !everything.contains("hunter2"),
        "part of a value leaked into telemetry"
    );
    assert_eq!(
        captured
            .metrics
            .iter()
            .filter(|m| m.name == "whisper.secrets.operations")
            .count(),
        6
    );
}

#[test]
fn finishing_an_interrupted_re_key_is_reported() {
    let store = FakeSecretsStore::default();
    let keys = FakeKeySource::platform();
    let production = EnvironmentName::new("production").unwrap();
    let new = NewSecret {
        environment: "production",
        name: SecretName::new("a").unwrap(),
        value: SecretValue::new(b"v".to_vec()).unwrap(),
        now: Timestamp::UNIX_EPOCH,
    };
    let (_, captured) = testkit::telemetry::capture(|metrics| {
        set_secret(
            &store,
            &keys,
            metrics,
            SiteEnvironments::Defined(std::slice::from_ref(&production)),
            new,
        )
        .unwrap();
        let old = application::secrets::KeySource::key(&keys).unwrap();
        let staged = application::secrets::KeySource::stage_new(&keys).unwrap();
        testkit::conformance::secrets_store::apply(
            &store,
            &old,
            &staged,
            testkit::conformance::secrets_store::Change::Nothing,
        )
        .unwrap();
        list_secrets(&store, &keys, metrics).unwrap()
    });
    assert!(
        captured
            .events
            .iter()
            .any(|e| e.message == "finished an interrupted re-key of the secrets store")
    );
}
