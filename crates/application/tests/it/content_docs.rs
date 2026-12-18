//! docs/content.md documents every field of both schemas with the same name, type, required flag,
//! default, and allowed values (FR-011), and every problem code content can give.

use application::configuration::{Field, ProblemCode};
use application::content::{PAGE_SCHEMA, POST_SCHEMA, TERM_SCHEMA};

const DOCS: &str = include_str!("../../../../docs/content.md");

/// The cells of each table row in `section` whose first cell is in backticks.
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
    let default = field.default.map_or("—".to_owned(), |d| {
        if d.contains(' ') {
            d.to_owned()
        } else {
            format!("`{d}`")
        }
    });
    vec![
        format!("`{}`", field.name),
        field.kind.name().to_owned(),
        if field.required { "yes" } else { "no" }.to_owned(),
        default,
        field.summary.to_owned(),
    ]
}

#[test]
fn the_post_table_matches_the_schema() {
    let fields: Vec<Vec<String>> = POST_SCHEMA.iter().map(expected).collect();
    assert_eq!(rows("\n## Fields of a post\n"), fields);
}

#[test]
fn the_page_table_matches_the_schema() {
    let fields: Vec<Vec<String>> = PAGE_SCHEMA.iter().map(expected).collect();
    assert_eq!(rows("\n## Fields of a page\n"), fields);
}

#[test]
fn the_term_table_matches_the_schema() {
    let fields: Vec<Vec<String>> = TERM_SCHEMA.iter().map(expected).collect();
    assert_eq!(rows("\n### Terms\n"), fields);
}

#[test]
fn every_content_problem_code_is_documented() {
    let documented: Vec<String> = rows("\n## Problems\n")
        .into_iter()
        .filter_map(|row| row.first().map(|code| code.trim_matches('`').to_owned()))
        .collect();
    let codes = [
        ProblemCode::MissingFrontMatter,
        ProblemCode::Syntax,
        ProblemCode::NotUtf8,
        ProblemCode::ByteOrderMark,
        ProblemCode::TooLarge,
        ProblemCode::IsLink,
        ProblemCode::Unreadable,
        ProblemCode::UnexpectedFile,
        ProblemCode::UnknownSetting,
        ProblemCode::FieldOfOtherKind,
        ProblemCode::MissingSetting,
        ProblemCode::WrongType,
        ProblemCode::InvalidValue,
        ProblemCode::CredentialInAddress,
        ProblemCode::DuplicateSlug,
        ProblemCode::DuplicatePath,
        ProblemCode::UnknownAuthor,
        ProblemCode::UnknownParent,
        ProblemCode::PageCycle,
        ProblemCode::PageTooDeep,
        ProblemCode::UnknownTerm,
        ProblemCode::AmbiguousTerm,
        ProblemCode::MissingParent,
        ProblemCode::DuplicateTerm,
        ProblemCode::WrongKind,
        ProblemCode::UnknownReference,
        ProblemCode::AddressCollision,
        ProblemCode::ReservedAddress,
        ProblemCode::NoAddress,
    ];
    let codes: Vec<&str> = codes.iter().map(|code| code.as_str()).collect();
    assert_eq!(documented, codes);
}
