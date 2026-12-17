//! The spans and metrics of the repository use cases, in a test binary of its own: tracing caches
//! whether a call site is wanted, and tests running at the same time without a subscriber would
//! otherwise race with the capture (docs/observability.md). FR-018, SC-006.

#![expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]

use application::repository::{
    GitError, SecretCredentials, check_integrity, list_environment, open_or_clone, pull,
    read_environment,
};
use application::secrets::{NewSecret, SiteEnvironments, set_secret};
use domain::configuration::{
    EnvironmentName, InstanceSettings, RemoteAddress, RepositorySource, SiteDirectory,
};
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;
use testkit::conformance::repository::Names;
use testkit::fakes::{FakeCredentials, FakeKeySource, FakeRepositories, FakeSecretsStore};

const TOKEN: &str = "ghp-hunter2-token-value";

#[test]
fn each_use_case_records_its_operation_outcome_and_duration_and_no_secret() {
    let fakes = FakeRepositories::default();
    let names = Names::new().unwrap();
    let address = "https://git.example/site.git";
    let https = RepositorySource::Remote(RemoteAddress::parse(address).unwrap());
    let remote = fakes.remote(&https);
    let _ = remote.commit(
        &names.main,
        &[("site.toml", b"title = \"private words\"\n")],
    );
    remote.require_token(TOKEN);
    let directory = std::env::temp_dir().join("site");
    let settings =
        InstanceSettings::new(SiteDirectory::new(directory).unwrap(), Some(https.clone()));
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
        let (repository, _) = open_or_clone(&fakes, &settings, &credentials, metrics).unwrap();
        let wrong = FakeCredentials::with_token("wrong-hunter2");
        let error = pull(
            &repository,
            Some(&https),
            &names.environments,
            &wrong,
            metrics,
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
            metrics,
        )
        .unwrap();
        check_integrity(&repository, &names.environments, metrics).unwrap();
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
    assert_eq!(timed, ["clone", "pull", "pull", "verify"]);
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
    for secret in ["hunter2", "private words", TOKEN] {
        assert!(
            !everything.contains(secret),
            "{secret} leaked into telemetry"
        );
    }
}
