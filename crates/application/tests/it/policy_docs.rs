//! docs/guide/policy.md documents every action of the catalogue and every field of both policy schemas,
//! with the same kind, scope, type, required flag, and default.

use application::configuration::Field;
use application::policy::{
    COMMON_SCHEMA, GRANTS_SCHEMA, IDENTITIES_SCHEMA, PUBLISHERS_SCHEMA, ROLES_SCHEMA,
    SIGNERS_SCHEMA,
};
use domain::policy::{Action, Scope};

const DOCS: &str = include_str!("../../../../docs/guide/policy.md");

/// The cells of each table row in `section` whose first cell is in backticks.
fn rows(section: &str) -> Vec<Vec<String>> {
    let start = DOCS.find(section).unwrap_or(DOCS.len());
    DOCS.get(start..)
        .unwrap_or_default()
        .lines()
        .skip(2)
        .take_while(|line| !line.starts_with("## ") && !line.starts_with("### "))
        .filter(|line| line.starts_with("| `"))
        .map(|line| {
            line.trim_matches('|')
                .split(" | ")
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect()
}

fn expected(field: &Field) -> Vec<String> {
    vec![
        format!("`{}`", field.name),
        field.kind.name().to_owned(),
        if field.required { "yes" } else { "no" }.to_owned(),
        field.default.map_or("—".to_owned(), |d| format!("`{d}`")),
        field.summary.to_owned(),
    ]
}

fn check(section: &str, schema: &[&[Field]]) {
    let rows: Vec<Vec<String>> = rows(section)
        .into_iter()
        .filter(|row| row.len() == 5)
        .collect();
    let fields: Vec<Vec<String>> = schema.iter().flat_map(|s| s.iter()).map(expected).collect();
    assert_eq!(rows, fields, "the table under `{section}`");
}

#[test]
fn the_roles_table_matches_the_schema() {
    check("\n## Roles\n", &[COMMON_SCHEMA, ROLES_SCHEMA]);
}

#[test]
fn the_identities_table_matches_the_schema() {
    check(
        "\n## Identities file\n",
        &[COMMON_SCHEMA, IDENTITIES_SCHEMA],
    );
}

#[test]
fn the_signers_table_matches_the_schema() {
    check("\n## Signers file\n", &[COMMON_SCHEMA, SIGNERS_SCHEMA]);
}

#[test]
fn the_publishers_table_matches_the_schema() {
    check(
        "\n## Publishers file\n",
        &[COMMON_SCHEMA, PUBLISHERS_SCHEMA],
    );
}

#[test]
fn the_grants_table_matches_the_schema() {
    check("\n## Grants file\n", &[COMMON_SCHEMA, GRANTS_SCHEMA]);
}

#[test]
fn the_action_catalogue_matches_the_actions() {
    let rows: Vec<Vec<String>> = rows("\n## Actions\n")
        .into_iter()
        .filter(|row| row.len() == 4)
        .collect();
    let actions: Vec<Vec<String>> = Action::ALL
        .into_iter()
        .map(|action| {
            let kinds: Vec<&str> = action.allowed_kinds().iter().map(|k| k.as_str()).collect();
            let scope = match action.scope() {
                Scope::Item => "item",
                Scope::Site => "site",
                Scope::Path => "path",
            };
            vec![
                format!("`{action}`"),
                kinds.join(", "),
                scope.to_owned(),
                action.description().to_owned(),
            ]
        })
        .collect();
    assert_eq!(rows, actions);
}

#[test]
fn every_policy_problem_code_is_documented() {
    let codes = [
        "unsupported-kind",
        "unexpected-file",
        "unknown-action",
        "unknown-role",
        "duplicate-role",
        "duplicate-identity",
        "duplicate-key",
        "role-cycle",
        "forbidden-grant",
        "condition-on-site-action",
        "no-administrator",
        "cedar-syntax",
        "cedar-invalid",
    ];
    for code in codes {
        assert!(DOCS.contains(&format!("| `{code}` |")), "{code}");
    }
}
