//! Contract tests of `load_policy` with the fakes (data-model.md "Load states"; research R10;
//! FR-014, FR-016, FR-018).

use crate::support;

use std::path::Path;

use application::configuration::{
    ConfigurationFiles, Invalid, Links, Problem, ProblemCode, ReadError,
};
use application::policy::load_policy;
use support::{abs, policy_directory, policy_files, policy_set};
use testkit::fakes::{FakeMetrics, FakePolicyEngine};

fn repository() -> &'static Path {
    Path::new(abs("/site/repository"))
}

fn problems(invalid: &Invalid) -> Vec<&Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .collect()
}

/// The outcome label of every `whisper.policy.load.duration` value recorded.
fn outcomes(metrics: &FakeMetrics) -> Vec<&'static str> {
    metrics
        .recorded()
        .iter()
        .filter(|r| r.name == "whisper.policy.load.duration")
        .flat_map(|r| {
            r.labels
                .iter()
                .filter(|(k, _)| *k == "outcome")
                .map(|(_, v)| *v)
        })
        .collect()
}

#[test]
fn valid_files_load_with_the_cedar_files_and_a_fingerprint() {
    let set = policy_set().unwrap();
    let cedar = policy_directory().join("extra.cedar");
    let files = policy_files(&set).with_text(&cedar, "forbid(principal, action, resource);");
    let metrics = FakeMetrics::default();
    let loaded = load_policy(&files, &FakePolicyEngine::default(), &metrics, repository()).unwrap();
    assert_eq!(loaded.set, set);
    assert_eq!(
        loaded.files,
        [
            cedar.clone(),
            policy_directory().join("identities.toml"),
            policy_directory().join("roles.toml"),
            policy_directory().join("signers.toml"),
        ]
    );
    assert_eq!(loaded.compiled, ["forbid(principal, action, resource);"]);
    assert_eq!(
        loaded.fingerprint,
        set.fingerprint(&["forbid(principal, action, resource);".to_owned()])
    );
    assert_ne!(loaded.fingerprint, set.fingerprint(&[]));
    assert_eq!(outcomes(&metrics), ["valid"]);
}

#[test]
fn a_missing_policy_directory_is_one_problem_with_help() {
    let metrics = FakeMetrics::default();
    let invalid = load_policy(
        &testkit::fakes::FakeConfigurationFiles::default(),
        &FakePolicyEngine::default(),
        &metrics,
        repository(),
    )
    .unwrap_err();
    let all = problems(&invalid);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].code, ProblemCode::NotFound);
    assert_eq!(all[0].file, policy_directory());
    assert!(
        all[0]
            .help
            .as_deref()
            .unwrap_or_default()
            .contains("whisper init")
    );
    assert_eq!(outcomes(&metrics), ["invalid"]);
}

#[test]
fn an_unreadable_policy_directory_is_reported() {
    let files = testkit::fakes::FakeConfigurationFiles::default()
        .with_text(&policy_directory(), "not a directory");
    let invalid = load_policy(
        &files,
        &FakePolicyEngine::default(),
        &FakeMetrics::default(),
        repository(),
    )
    .unwrap_err();
    let all = problems(&invalid);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].file, policy_directory());
}

#[test]
fn entries_that_are_not_policy_files_are_reported() {
    let set = policy_set().unwrap();
    let files = policy_files(&set)
        .with_text(&policy_directory().join("notes.md"), "notes")
        .with_text(&policy_directory().join("README"), "notes");
    let invalid = load_policy(
        &files,
        &FakePolicyEngine::default(),
        &FakeMetrics::default(),
        repository(),
    )
    .unwrap_err();
    let all = problems(&invalid);
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|p| p.code == ProblemCode::UnexpectedFile));
    let names: Vec<_> = all
        .iter()
        .map(|p| p.file.file_name().unwrap().to_owned())
        .collect();
    assert!(names.contains(&"notes.md".into()) && names.contains(&"README".into()));
}

#[test]
fn files_that_cannot_be_read_are_reported_and_links_refused() {
    let set = policy_set().unwrap();
    let roles = policy_directory().join("roles.toml");
    let cedar = policy_directory().join("a.cedar");
    let files = policy_files(&set)
        .with_link(&roles)
        .with_read_error(&cedar, ReadError::ByteOrderMark);
    assert!(files.read(&roles, Links::Allowed).is_ok());
    let invalid = load_policy(
        &files,
        &FakePolicyEngine::default(),
        &FakeMetrics::default(),
        repository(),
    )
    .unwrap_err();
    let all = problems(&invalid);
    assert_eq!(all.len(), 2, "{all:#?}");
    assert!(
        all.iter()
            .any(|p| p.file == roles && p.code == ProblemCode::IsLink)
    );
    assert!(
        all.iter()
            .any(|p| p.file == cedar && p.code == ProblemCode::ByteOrderMark)
    );
}

#[test]
fn invalid_toml_files_and_engine_problems_are_reported() {
    let set = policy_set().unwrap();
    let only_roles = testkit::fakes::FakeConfigurationFiles::default()
        .with_directory(&policy_directory())
        .with_file(
            &policy_directory().join("roles.toml"),
            testkit::fakes::roles_document(&set.roles().cloned().collect::<Vec<_>>()),
        );
    let invalid = load_policy(
        &only_roles,
        &FakePolicyEngine::default(),
        &FakeMetrics::default(),
        repository(),
    )
    .unwrap_err();
    assert_eq!(problems(&invalid)[0].code, ProblemCode::NoAdministrator);

    let problem = Problem::new(
        ProblemCode::CedarSyntax,
        &policy_directory().join("a.cedar"),
        "bad",
    );
    let engine = FakePolicyEngine::default().rejecting(problem.clone());
    let invalid = load_policy(
        &policy_files(&set),
        &engine,
        &FakeMetrics::default(),
        repository(),
    )
    .unwrap_err();
    assert_eq!(problems(&invalid), [&problem]);
}
