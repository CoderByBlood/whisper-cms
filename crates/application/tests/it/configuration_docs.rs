//! docs/guide/configuration.md documents every setting of both schemas with the same name, type,
//! required flag, and default (research R12).

use application::configuration::{
    CORS_SCHEMA, CRAWLER_SCHEMA, FIELD_SCHEMA, Field, LIBRARY_SCHEMA, MENU_ENTRY_SCHEMA,
    ProblemCode, REDIRECT_SCHEMA, SETTINGS_SCHEMA, SITE_SCHEMA, TAXONOMY_SCHEMA, TYPE_SCHEMA,
    WIDGET_SCHEMA,
};
use domain::content::FieldType;

const DOCS: &str = include_str!("../../../../docs/guide/configuration.md");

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

#[test]
fn the_custom_type_table_matches_the_schema() {
    check("\n## Custom content types\n", TYPE_SCHEMA);
}

#[test]
fn the_table_of_rules_for_a_crawler_matches_the_schema() {
    check("\n## Crawlers\n", CRAWLER_SCHEMA);
}

#[test]
fn the_table_of_menu_entries_matches_the_schema() {
    check("\n## Menus\n", MENU_ENTRY_SCHEMA);
    for code in [
        ProblemCode::UnknownMenu,
        ProblemCode::UnknownItem,
        ProblemCode::UnknownTerm,
    ] {
        assert!(DOCS.contains(&format!("| `{code}` |")), "{code}");
    }
}

#[test]
fn the_table_of_widgets_matches_the_schema() {
    check("\n## Widgets\n", WIDGET_SCHEMA);
}

#[test]
fn the_table_of_libraries_matches_the_schema() {
    check("\n## Libraries\n", LIBRARY_SCHEMA);
    let code = ProblemCode::UnknownLibrary;
    assert!(DOCS.contains(&format!("| `{code}` |")));
}

#[test]
fn the_redirect_table_matches_the_schema() {
    check("\n## Redirects\n", REDIRECT_SCHEMA);
}

#[test]
fn the_table_of_rules_for_other_websites_matches_the_schema() {
    check("\n## Other websites\n", CORS_SCHEMA);
}

#[test]
fn every_redirect_problem_code_is_documented() {
    for code in [
        ProblemCode::RedirectLoop,
        ProblemCode::DuplicateRedirect,
        ProblemCode::BadRedirect,
        ProblemCode::RedirectHidesContent,
    ] {
        assert!(DOCS.contains(&format!("| `{code}` |")), "{code}");
    }
}

#[test]
fn the_custom_field_tables_match_the_schema_and_the_field_types() {
    let section = "\n## Custom fields\n";
    check(section, FIELD_SCHEMA);
    let types: Vec<String> = rows(section)
        .into_iter()
        .filter(|row| row.len() == 2)
        .filter_map(|row| row.into_iter().next())
        .collect();
    let all_types: Vec<String> = FieldType::ALL
        .iter()
        .map(|field_type| format!("`{}`", field_type.as_str()))
        .collect();
    assert_eq!(types, all_types);
}
