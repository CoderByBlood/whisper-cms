//! Contract tests of the configuration document and problem types (contracts/library-api.md).

use std::path::{Path, PathBuf};

use application::configuration::{
    Invalid, MAX_PROBLEMS_PER_FILE, Position, Problem, ProblemCode, Problems, Value,
};

#[test]
fn positions_order_by_line_then_column() {
    let mut positions = vec![
        Position::new(2, 1),
        Position::new(1, 9),
        Position::new(1, 2),
    ];
    positions.sort();
    assert_eq!(
        positions,
        vec![
            Position::new(1, 2),
            Position::new(1, 9),
            Position::new(2, 1)
        ]
    );
}

#[test]
fn every_value_kind_has_a_name() {
    let kinds = [
        (Value::String(String::new()), "a string"),
        (Value::Integer(1), "an integer"),
        (Value::Float(1.5), "a floating-point number"),
        (Value::Boolean(true), "a boolean"),
        (Value::DateTime("1979-05-27".to_owned()), "a date-time"),
        (Value::Array(Vec::new()), "an array"),
        (Value::Table(Vec::new()), "a table"),
    ];
    for (value, name) in kinds {
        assert_eq!(value.kind(), name);
    }
}

#[test]
fn problem_codes_have_their_kebab_names() {
    let codes = [
        (ProblemCode::Syntax, "syntax"),
        (ProblemCode::NotUtf8, "not-utf8"),
        (ProblemCode::ByteOrderMark, "byte-order-mark"),
        (ProblemCode::TooLarge, "too-large"),
        (ProblemCode::IsLink, "is-link"),
        (ProblemCode::NotFound, "not-found"),
        (ProblemCode::Unreadable, "unreadable"),
        (ProblemCode::UnsupportedSchema, "unsupported-schema"),
        (ProblemCode::UnknownSetting, "unknown-setting"),
        (
            ProblemCode::SiteSettingInLocalSettings,
            "site-setting-in-local-settings",
        ),
        (ProblemCode::MissingSetting, "missing-setting"),
        (ProblemCode::WrongType, "wrong-type"),
        (ProblemCode::InvalidValue, "invalid-value"),
        (ProblemCode::DuplicateBranch, "duplicate-branch"),
        (ProblemCode::CredentialInAddress, "credential-in-address"),
        (ProblemCode::InsecureAddress, "insecure-address"),
    ];
    for (code, name) in codes {
        assert_eq!(code.as_str(), name);
        assert_eq!(code.to_string(), name);
    }
}

fn problem(file: &str, line: Option<u32>) -> Problem {
    let problem = Problem::new(ProblemCode::Syntax, Path::new(file), "bad");
    match line {
        Some(line) => problem.at(Position::new(line, 1)),
        None => problem,
    }
}

#[test]
fn problems_are_kept_in_position_order_with_unplaced_ones_last() {
    let problems = Problems::new(vec![
        problem("a", None),
        problem("a", Some(3)),
        problem("a", Some(1)),
    ]);
    let lines: Vec<Option<u32>> = problems
        .iter()
        .map(|p| p.position.map(|p| p.line))
        .collect();
    assert_eq!(lines, vec![Some(1), Some(3), None]);
    assert_eq!(problems.omitted(), 0);
    assert_eq!(problems.total(), 3);
}

#[test]
fn at_most_fifty_problems_are_kept_and_the_rest_counted() {
    let found: Vec<Problem> = (1..=53).rev().map(|n| problem("a", Some(n))).collect();
    let problems = Problems::new(found);
    assert_eq!(MAX_PROBLEMS_PER_FILE, 50);
    assert_eq!(problems.iter().count(), 50);
    assert_eq!(problems.omitted(), 3);
    assert_eq!(problems.total(), 53);
    assert_eq!(
        problems.iter().last().and_then(|p| p.position),
        Some(Position::new(50, 1))
    );
}

#[test]
fn invalid_groups_by_file_in_first_named_order_and_counts() {
    let invalid = Invalid::new(vec![
        problem("b", Some(2)),
        problem("a", Some(1)),
        problem("b", Some(1)),
    ]);
    let files: Vec<&PathBuf> = invalid.files.iter().map(|(file, _)| file).collect();
    assert_eq!(files, vec![&PathBuf::from("b"), &PathBuf::from("a")]);
    assert_eq!(invalid.total(), 3);
    assert_eq!(
        invalid.to_string(),
        "configuration is invalid (3 problems in 2 files)"
    );
    assert_eq!(
        Invalid::one(problem("a", None)).to_string(),
        "configuration is invalid (1 problem in 1 file)"
    );
}

#[test]
fn a_problem_carries_its_setting_expectation_and_help() {
    let problem = Problem::new(ProblemCode::WrongType, Path::new("f"), "message")
        .setting("site.title")
        .expected("a string")
        .help(Some("fix it".to_owned()));
    assert_eq!(problem.setting.as_deref(), Some("site.title"));
    assert_eq!(problem.expected.as_deref(), Some("a string"));
    assert_eq!(problem.help.as_deref(), Some("fix it"));
    assert_eq!(problem.message, "message");
}
