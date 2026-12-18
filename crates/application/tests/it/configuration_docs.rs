//! docs/configuration.md documents every setting of both schemas with the same name, type,
//! required flag, and default (research R12).

use application::configuration::{Field, SETTINGS_SCHEMA, SITE_SCHEMA, TAXONOMY_SCHEMA};

const DOCS: &str = include_str!("../../../../docs/configuration.md");

/// The cells of each table row in `section` whose first cell is a setting in backticks.
fn rows(section: &str) -> Vec<Vec<String>> {
    let start = DOCS.find(section).unwrap_or(DOCS.len());
    DOCS.get(start..)
        .unwrap_or_default()
        .lines()
        .skip(2)
        .take_while(|line| !line.starts_with("## "))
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
    ]
}

fn check(section: &str, schema: &[Field]) {
    let rows: Vec<Vec<String>> = rows(section)
        .into_iter()
        .filter(|row| row.len() == 5)
        .map(|row| row.into_iter().take(4).collect())
        .collect();
    let fields: Vec<Vec<String>> = schema.iter().map(expected).collect();
    assert_eq!(rows, fields, "the table under `{section}`");
    assert!(schema.iter().all(|field| !field.summary.is_empty()));
}

#[test]
fn the_site_configuration_table_matches_the_schema() {
    check("\n## Site configuration\n", SITE_SCHEMA);
}

#[test]
fn the_local_settings_table_matches_the_schema() {
    check("\n## Local instance settings\n", SETTINGS_SCHEMA);
}

#[test]
fn the_custom_taxonomy_table_matches_the_schema() {
    check("\n## Custom taxonomies\n", TAXONOMY_SCHEMA);
}
