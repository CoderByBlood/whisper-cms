//! Contract tests of the `[secrets]` local settings (specs/006-secrets-store/data-model.md
//! "Settings"; research R5).

use crate::support;

use std::path::PathBuf;

use application::configuration::{
    Invalid, Key, Node, Overrides, Problem, ProblemCode, Value, validate_settings,
};
use domain::configuration::{InstanceSettings, KeySourceSettings};
use support::{abs, entry, file, settings, table, text};

/// A settings file for the site in `/site` with `secrets` holding `entries`, or no `secrets`
/// table when `entries` is `None`.
fn with_secrets(entries: Option<Vec<(Key, Node)>>) -> Result<InstanceSettings, Invalid> {
    let mut top = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "site_directory", text(abs("/site"))),
    ];
    top.extend(entries.map(|entries| entry(3, "secrets", table(entries))));
    validate_settings(Some(&file(settings(), top)), &Overrides::default())
}

fn problems(invalid: &Invalid) -> Vec<&Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .collect()
}

/// The one problem `result` reports, if it reports exactly one.
fn one_problem(result: Result<InstanceSettings, Invalid>) -> Option<Problem> {
    let invalid = result.err()?;
    match problems(&invalid).as_slice() {
        [one] => Some((*one).clone()),
        _ => None,
    }
}

#[test]
fn the_platform_store_is_the_default_key_source() {
    let settings = with_secrets(None).unwrap();
    assert_eq!(settings.secrets(), &KeySourceSettings::Platform);
    let settings = with_secrets(Some(vec![])).unwrap();
    assert_eq!(settings.secrets(), &KeySourceSettings::Platform);
    let settings = validate_settings(
        None,
        &Overrides {
            base: PathBuf::from(abs("/work")),
            site_directory: Some(PathBuf::from("site")),
            repository: None,
            ..Overrides::default()
        },
    )
    .unwrap();
    assert_eq!(settings.secrets(), &KeySourceSettings::Platform);
}

#[test]
fn each_key_source_can_be_chosen() {
    let platform = with_secrets(Some(vec![entry(4, "key", text("platform"))])).unwrap();
    assert_eq!(platform.secrets(), &KeySourceSettings::Platform);
    let environment = with_secrets(Some(vec![entry(4, "key", text("environment"))])).unwrap();
    assert_eq!(environment.secrets(), &KeySourceSettings::Environment);
    let file = with_secrets(Some(vec![
        entry(4, "key", text("file")),
        entry(5, "key_file", text(abs("/run/keys/whisper.key"))),
    ]))
    .unwrap();
    assert_eq!(
        file.secrets(),
        &KeySourceSettings::File(PathBuf::from(abs("/run/keys/whisper.key")))
    );
}

#[test]
fn a_relative_key_file_is_resolved_against_the_settings_file() {
    let settings = with_secrets(Some(vec![
        entry(4, "key", text("file")),
        entry(5, "key_file", text("keys/whisper.key")),
    ]))
    .unwrap();
    assert_eq!(
        settings.secrets(),
        &KeySourceSettings::File(PathBuf::from(abs("/home/me/keys/whisper.key")))
    );
}

#[test]
fn an_unknown_key_source_is_an_invalid_value_naming_the_choices() {
    let problem = one_problem(with_secrets(Some(vec![entry(4, "key", text("vault"))]))).unwrap();
    assert_eq!(problem.code, ProblemCode::InvalidValue);
    assert_eq!(problem.setting.as_deref(), Some("secrets.key"));
    assert!(
        problem
            .message
            .contains("\"platform\", \"file\", or \"environment\""),
        "{problem:?}"
    );
}

#[test]
fn a_file_key_source_needs_a_key_file() {
    let problem = one_problem(with_secrets(Some(vec![entry(4, "key", text("file"))]))).unwrap();
    assert_eq!(problem.code, ProblemCode::MissingSetting);
    assert_eq!(problem.setting.as_deref(), Some("secrets.key_file"));
}

#[test]
fn a_key_file_inside_the_site_directory_is_refused() {
    let problem = one_problem(with_secrets(Some(vec![
        entry(4, "key", text("file")),
        entry(5, "key_file", text(abs("/site/secrets/key"))),
    ])))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::InvalidValue);
    assert_eq!(problem.setting.as_deref(), Some("secrets.key_file"));
    assert!(
        problem.message.contains("outside the site directory"),
        "{problem:?}"
    );
}

#[test]
fn a_key_file_without_the_file_key_source_is_refused() {
    for kind in [None, Some("platform"), Some("environment")] {
        let mut entries: Vec<(Key, Node)> = kind
            .map(|kind| entry(4, "key", text(kind)))
            .into_iter()
            .collect();
        entries.push(entry(5, "key_file", text(abs("/run/keys/whisper.key"))));
        let problem = one_problem(with_secrets(Some(entries))).unwrap();
        assert_eq!(problem.code, ProblemCode::InvalidValue, "{kind:?}");
        assert_eq!(problem.setting.as_deref(), Some("secrets.key_file"));
    }
}

#[test]
fn secrets_settings_of_the_wrong_kind_are_reported() {
    let problem =
        one_problem(with_secrets(Some(vec![entry(4, "key", Value::Integer(1))]))).unwrap();
    assert_eq!(problem.code, ProblemCode::WrongType);
    let problem = one_problem(with_secrets(Some(vec![
        entry(4, "key", text("file")),
        entry(5, "key_file", Value::Boolean(true)),
    ])))
    .unwrap();
    assert_eq!(problem.code, ProblemCode::WrongType);
    assert_eq!(problem.setting.as_deref(), Some("secrets.key_file"));
}

#[test]
fn an_unknown_secrets_setting_is_reported() {
    let problem = one_problem(with_secrets(Some(vec![entry(4, "value", text("x"))]))).unwrap();
    assert_eq!(problem.code, ProblemCode::UnknownSetting);
    assert_eq!(problem.setting.as_deref(), Some("secrets.value"));
}

#[test]
fn a_repository_certificate_is_resolved_against_the_settings_file() {
    let read = |entries: Vec<(Key, Node)>| {
        let mut top = vec![
            entry(1, "schema", Value::Integer(1)),
            entry(2, "site_directory", text(abs("/site"))),
        ];
        top.extend(entries);
        validate_settings(Some(&file(settings(), top)), &Overrides::default())
    };
    let none = read(vec![]).unwrap();
    assert_eq!(none.repository_certificate(), None);
    let given = read(vec![entry(3, "repository_certificate", text("git.pem"))]).unwrap();
    assert_eq!(
        given.repository_certificate(),
        Some(PathBuf::from(abs("/home/me/git.pem")).as_path())
    );
    let problem = one_problem(read(vec![entry(
        3,
        "repository_certificate",
        Value::Integer(1),
    )]))
    .unwrap();
    assert_eq!(problem.setting.as_deref(), Some("repository_certificate"));
}

#[test]
fn a_trusted_commit_is_a_full_commit_id() {
    let read = |value: Option<Value>| {
        let mut top = vec![
            entry(1, "schema", Value::Integer(1)),
            entry(2, "site_directory", text(abs("/site"))),
        ];
        top.extend(value.map(|value| entry(3, "trusted_commit", value)));
        validate_settings(Some(&file(settings(), top)), &Overrides::default())
    };
    assert_eq!(read(None).unwrap().trusted_commit(), None);
    let id = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(
        read(Some(text(id)))
            .unwrap()
            .trusted_commit()
            .map(domain::repository::CommitId::as_str),
        Some(id)
    );
    for value in [
        text("0123456"),
        text("0123456789ABCDEF0123456789ABCDEF01234567"),
        text("main"),
        text(""),
    ] {
        let problem = one_problem(read(Some(value))).unwrap();
        assert_eq!(problem.setting.as_deref(), Some("trusted_commit"));
        assert_eq!(problem.code, ProblemCode::InvalidValue);
        assert_eq!(problem.position.map(|p| p.line), Some(3));
    }
    let problem = one_problem(read(Some(Value::Integer(1)))).unwrap();
    assert_eq!(problem.code, ProblemCode::WrongType);
}
