//! The spans and metrics of the repository use cases, in a test binary of its own: tracing caches
//! whether a call site is wanted, and tests running at the same time without a subscriber would
//! otherwise race with the capture (docs/contributing/observability.md). FR-018, SC-006.

#![expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]

#[path = "it/support/signed.rs"]
#[expect(dead_code, reason = "this test uses only part of the signed site")]
mod signed;
#[path = "it/support/mod.rs"]
mod support;

use application::repository::{
    GitError, SecretCredentials, WorkingFiles, check_integrity, list_environment, open_or_clone,
    pull, read_environment, verify_environments,
};
use application::secrets::{NewSecret, SiteEnvironments, set_secret};
use domain::configuration::{
    EnvironmentName, InstanceSettings, RemoteAddress, RepositorySource, SiteDirectory,
};
use domain::repository::CommitId;
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;
use signed::{Site, by, key};
use testkit::fakes::{FakeCommit, FakeCredentials, FakeKeySource, FakeSecretsStore};

const TOKEN: &str = "ghp-hunter2-token-value";

#[test]
fn each_use_case_records_its_operation_outcome_and_duration_and_no_secret() {
    let site = Site::new();
    let address = "https://git.example/site.git";
    let https = RepositorySource::Remote(RemoteAddress::parse(address).unwrap());
    let remote = site.fakes.remote(&https);
    let trusted = remote.push(
        &site.names.main,
        FakeCommit::default()
            .file("site.toml", "title = \"private words\"\n")
            .file("policy/roles.toml", "roles")
            .file("policy/signers.toml", "signers")
            .file("policy/identities.toml", "people"),
    );
    let _ = remote.push(&site.names.main, by("bo", "content/a.md", "a"));
    let bad = remote.push(&site.names.main, by("bo", "policy/evil\u{1b}[2J", "x"));
    remote.require_token(TOKEN);
    let directory = std::env::temp_dir().join("site");
    let settings =
        InstanceSettings::new(SiteDirectory::new(directory).unwrap(), Some(https.clone()))
            .with_trusted_commit(Some(trusted.clone()));
    let store = FakeSecretsStore::default();
    let keys = FakeKeySource::platform();
    let production = EnvironmentName::new("production").unwrap();
    let ((), captured) = testkit::telemetry::capture(|metrics| {
        set_secret(
            &store,
            &keys,
            metrics,
            SiteEnvironments::Defined(std::slice::from_ref(&production)),
            NewSecret {
                environment: "production",
                name: SecretName::git_remote_token(),
                value: SecretValue::new(TOKEN.as_bytes().to_vec()).unwrap(),
                now: Timestamp::UNIX_EPOCH,
            },
        )
        .unwrap();
        assert!(RemoteAddress::parse("https://reader:hunter2@git.example/site.git").is_err());
        let credentials = SecretCredentials::new(&store, &keys, metrics, Ok(production.clone()));
        let (repository, _) = open_or_clone(&site.fakes, &settings, &credentials, metrics).unwrap();
        let names = &site.names;
        let verification = site.verification(&trusted, metrics);
        let wrong = FakeCredentials::with_token("wrong-hunter2");
        let error = pull(
            &repository,
            Some(&https),
            &names.environments,
            &wrong,
            &verification,
        )
        .unwrap_err();
        assert!(matches!(error, GitError::CredentialsRefused { .. }));
        let error_text = format!("{error} {error:?}");
        assert!(!error_text.contains("hunter2"), "{error_text}");
        pull(
            &repository,
            Some(&https),
            &names.environments,
            &credentials,
            &verification,
        )
        .unwrap();
        // A damaged record is reported, and everything is verified again.
        let reason = "line 1".to_owned();
        site.fakes.fail("verified", GitError::Damaged { reason });
        verify_environments(&repository, &names.environments, &verification).unwrap();
        check_integrity(
            &repository,
            &names.environments,
            Some(&trusted),
            WorkingFiles::Read,
            metrics,
        )
        .unwrap();
        list_environment(&repository, &names.environments, "production", "", metrics).unwrap();
        read_environment(
            &repository,
            &names.environments,
            "production",
            "site.toml",
            metrics,
        )
        .unwrap();
        read_environment(
            &repository,
            &names.environments,
            "production",
            "none",
            metrics,
        )
        .unwrap_err();
    });
    assert_captured(&captured);
    assert_refusal(&captured, &bad);
}

/// Each judged commit is counted, and the refused one is a warning that names its commit, signer,
/// key, reason, and path, and nothing else of them.
fn assert_refusal(captured: &testkit::telemetry::Captured, bad: &CommitId) {
    let counted: Vec<_> = captured
        .metrics
        .iter()
        .filter(|metric| metric.name == "whisper.git.commits")
        .map(|metric| metric.labels.clone())
        .collect();
    assert_eq!(
        counted,
        [
            vec![("outcome", "accepted"), ("reason", "none")],
            vec![("outcome", "refused"), ("reason", "refused_path")],
            vec![("outcome", "accepted"), ("reason", "none")],
        ]
    );
    let warnings: Vec<_> = captured
        .events
        .iter()
        .filter(|event| event.level == tracing::Level::WARN)
        .collect();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    let damaged = warnings.last().unwrap();
    assert!(
        damaged.message.contains("record of verified commits"),
        "{damaged:?}"
    );
    let warning = warnings.first().unwrap();
    assert_eq!(warning.message, "commit refused");
    let fields: Vec<(&str, &str)> = warning
        .fields
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let key = key("bo").fingerprint().to_string();
    assert_eq!(
        fields,
        [
            ("commit", bad.as_str()),
            ("identity", "admin:bo"),
            ("key", key.as_str()),
            ("path", "policy/evil\\u{1b}[2J"),
            ("reason", "refused_path"),
        ]
    );
}

/// The spans and metrics `captured` holds are the use cases', in order, and hold no secret.
fn assert_captured(captured: &testkit::telemetry::Captured) {
    let summary: Vec<(String, String, String)> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.git.operation")
        .map(|span| {
            let field = |key: &str| span.fields.get(key).cloned().unwrap_or_default();
            (field("operation"), field("environment"), field("outcome"))
        })
        .collect();
    let expected = [
        ("open", "", "success"),
        ("clone", "", "success"),
        ("pull", "", "credentials_refused"),
        ("pull", "", "success"),
        ("signers", "", "success"),
        ("signers", "", "success"),
        ("verify", "", "success"),
        ("list", "production", "success"),
        ("read", "production", "success"),
        ("read", "production", "not_found"),
    ];
    assert_eq!(
        summary,
        expected
            .iter()
            .map(|(o, e, r)| ((*o).to_owned(), (*e).to_owned(), (*r).to_owned()))
            .collect::<Vec<_>>()
    );
    let counted = captured
        .metrics
        .iter()
        .filter(|metric| metric.name == "whisper.git.operations")
        .count();
    assert_eq!(counted, expected.len());
    let timed: Vec<&str> = captured
        .metrics
        .iter()
        .filter(|metric| metric.name == "whisper.git.duration")
        .flat_map(|metric| metric.labels.iter().map(|(_, value)| *value))
        .collect();
    assert_eq!(
        timed,
        ["clone", "pull", "signers", "pull", "signers", "verify"]
    );
    let read = captured
        .spans
        .iter()
        .find(|span| {
            span.name == "whisper.secrets.operation"
                && span.fields.get("operation").map(String::as_str) == Some("read")
        })
        .unwrap();
    assert_eq!(
        read.fields.get("reader").map(String::as_str),
        Some("git_remote")
    );
    let everything = format!("{captured:?}");
    for secret in [
        "hunter2",
        "private words",
        TOKEN,
        "The person",
        "fake signature",
    ] {
        assert!(
            !everything.contains(secret),
            "{secret} leaked into telemetry"
        );
    }
}
