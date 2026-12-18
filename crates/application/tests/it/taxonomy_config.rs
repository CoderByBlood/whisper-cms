//! Contract tests of the taxonomies a site declares in `site.toml`, and its default category
//! (specs/012-taxonomies research R1, US3).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Invalid, Key, Node, Position, Problem, Value, validate_site};
use domain::content::{ContentKind, Taxonomies, TaxonomySlug, TermPath};
use support::{entry, file, site, site_entries, table, text};

/// An array of `values`, each on `line`.
fn array(line: u32, values: Vec<Value>) -> Value {
    Value::Array(
        values
            .into_iter()
            .map(|value| Node {
                position: Position::new(line, 10),
                value,
            })
            .collect(),
    )
}

/// The texts of `names` as an array on `line`.
fn names(line: u32, names: &[&str]) -> Value {
    array(line, names.iter().map(|name| text(name)).collect())
}

/// A valid site with a `[taxonomies]` table holding `declared`, from line 20, and the
/// `site.default_category` given, if any.
fn site_declaring(
    declared: Vec<(Key, Node)>,
    default_category: Option<Value>,
) -> Result<Taxonomies, Invalid> {
    let mut entries = site_entries();
    if let Some(value) = default_category
        && let Some((_, site)) = entries.iter_mut().find(|(key, _)| key.name == "site")
        && let Value::Table(settings) = &mut site.value
    {
        settings.push(entry(5, "default_category", value));
    }
    if !declared.is_empty() {
        entries.push(entry(20, "taxonomies", table(declared)));
    }
    validate_site(&file(site(), entries)).map(|site| site.taxonomies().clone())
}

/// A declared taxonomy named `slug`, on `line`, with `settings` on the lines after.
fn declared(line: u32, slug: &str, settings: Vec<(&str, Value)>) -> (Key, Node) {
    let entries = settings
        .into_iter()
        .zip(line + 1..)
        .map(|((name, value), at)| entry(at, name, value))
        .collect();
    entry(line, slug, table(entries))
}

/// A valid declaration of `slug` on `line`.
fn series(line: u32, slug: &str) -> (Key, Node) {
    declared(
        line,
        slug,
        vec![
            ("name", text("Series")),
            ("hierarchical", Value::Boolean(true)),
            ("kinds", names(line + 3, &["posts"])),
        ],
    )
}

/// Each problem as (code, setting, line).
fn found(invalid: &Invalid) -> Vec<(&'static str, Option<String>, Option<u32>)> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .map(|p: &Problem| {
            (
                p.code.as_str(),
                p.setting.clone(),
                p.position.map(|at| at.line),
            )
        })
        .collect()
}

fn problems(invalid: &Invalid) -> Vec<Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .collect()
}

fn slug(text: &str) -> TaxonomySlug {
    TaxonomySlug::new(text).unwrap()
}

#[test]
fn a_site_without_declarations_has_the_built_ins_only() {
    let taxonomies = site_declaring(Vec::new(), None).unwrap();
    assert_eq!(taxonomies, Taxonomies::default());
}

#[test]
fn declared_taxonomies_follow_the_built_ins() {
    let audience = declared(
        30,
        "audience",
        vec![
            ("name", text("Audience")),
            ("kinds", names(32, &["posts", "pages"])),
        ],
    );
    let taxonomies = site_declaring(
        vec![series(20, "series"), audience],
        Some(text("news/general")),
    )
    .unwrap();
    let slugs: Vec<&str> = taxonomies.iter().map(|t| t.slug().as_str()).collect();
    assert_eq!(slugs, ["categories", "tags", "audience", "series"]);
    let series = taxonomies.get(&slug("series")).unwrap();
    assert_eq!(series.name().as_str(), "Series");
    assert!(series.hierarchical());
    assert!(series.classifies(ContentKind::Post) && !series.classifies(ContentKind::Page));
    let audience = taxonomies.get(&slug("audience")).unwrap();
    assert!(!audience.hierarchical(), "flat unless declared otherwise");
    assert!(audience.classifies(ContentKind::Page));
    assert_eq!(
        taxonomies.default_category(),
        Some(&TermPath::new("news/general").unwrap())
    );
}

#[test]
fn each_declaration_needs_a_name_and_kinds() {
    let invalid = site_declaring(vec![declared(20, "series", Vec::new())], None).unwrap_err();
    let setting = |name: &str| Some(format!("taxonomies.series.{name}"));
    assert_eq!(
        found(&invalid),
        [
            ("missing-setting", setting("name"), Some(20)),
            ("missing-setting", setting("kinds"), Some(20)),
        ]
    );
    for problem in problems(&invalid) {
        assert!(
            problem.message.contains("`taxonomies.series."),
            "{}",
            problem.message
        );
        assert!(problem.help.is_some());
    }
}

#[test]
fn every_value_of_a_declaration_is_checked_at_its_key() {
    let wrong = declared(
        20,
        "series",
        vec![
            ("name", text("")),
            ("hierarchical", text("yes")),
            ("kinds", names(23, &["posts", "articles", "posts"])),
            ("colour", text("red")),
            ("kind", text("posts")),
        ],
    );
    let invalid = site_declaring(vec![wrong], None).unwrap_err();
    let setting = |name: &str| Some(format!("taxonomies.series.{name}"));
    assert_eq!(
        found(&invalid),
        // In position order.
        [
            ("invalid-value", setting("name"), Some(21)),
            ("wrong-type", setting("hierarchical"), Some(22)),
            ("invalid-value", setting("kinds"), Some(23)),
            ("invalid-value", setting("kinds"), Some(23)),
            ("unknown-setting", setting("colour"), Some(24)),
            ("unknown-setting", setting("kind"), Some(25)),
        ]
    );
    let all = problems(&invalid);
    assert_eq!(all[5].help.as_deref(), Some("did you mean `kinds`?"));
    assert!(
        all[2]
            .message
            .contains("`posts`, `pages`, or a declared type"),
        "{}",
        all[2].message
    );
    assert!(all[3].message.contains("twice"), "{}", all[3].message);
    assert!(all.iter().all(|p| p.help.is_some()), "{all:#?}");
}

#[test]
fn kinds_is_a_non_empty_list_of_text() {
    let with_kinds = |value: Value| {
        let invalid = site_declaring(
            vec![declared(
                20,
                "series",
                vec![("name", text("S")), ("kinds", value)],
            )],
            None,
        )
        .unwrap_err();
        found(&invalid)
    };
    let kinds = Some("taxonomies.series.kinds".to_owned());
    assert_eq!(
        with_kinds(names(22, &[])),
        [("invalid-value", kinds.clone(), Some(22))]
    );
    assert_eq!(
        with_kinds(text("posts")),
        [("wrong-type", kinds.clone(), Some(22))]
    );
    assert_eq!(
        with_kinds(array(22, vec![Value::Integer(1)])),
        [("wrong-type", kinds, Some(22))]
    );
}

#[test]
fn a_declaration_must_be_a_table() {
    let invalid = site_declaring(vec![entry(20, "series", text("Series"))], None).unwrap_err();
    assert_eq!(
        found(&invalid),
        [("wrong-type", Some("taxonomies.series".to_owned()), Some(20))]
    );
    let invalid = validate_site(&file(
        site(),
        site_entries()
            .into_iter()
            .chain([entry(20, "taxonomies", text("series"))])
            .collect(),
    ))
    .unwrap_err();
    assert_eq!(
        found(&invalid),
        [("wrong-type", Some("taxonomies".to_owned()), Some(20))]
    );
}

#[test]
fn reserved_and_invalid_slugs_are_refused_at_their_key() {
    let invalid = site_declaring(
        vec![
            series(20, "tags"),
            series(30, "title"),
            series(40, "Series"),
            series(50, &"s".repeat(33)),
        ],
        None,
    )
    .unwrap_err();
    let summary: Vec<(&str, Option<u32>)> = found(&invalid)
        .iter()
        .map(|(code, _, line)| (*code, *line))
        .collect();
    assert_eq!(
        summary,
        [
            ("reserved-name", Some(20)),
            ("reserved-name", Some(30)),
            ("invalid-value", Some(40)),
            ("invalid-value", Some(50)),
        ]
    );
    let all = problems(&invalid);
    assert_eq!(all[0].setting.as_deref(), Some("taxonomies.tags"));
    assert!(
        all[0].help.as_deref().unwrap().contains("built in"),
        "{all:#?}"
    );
    assert!(
        all[1]
            .help
            .as_deref()
            .unwrap()
            .contains("front-matter field"),
        "{all:#?}"
    );
    assert!(
        all[2].help.as_deref().unwrap().contains("`series`"),
        "{all:#?}"
    );
    assert!(all[3].help.as_deref().unwrap().contains("32"), "{all:#?}");
}

#[test]
fn a_site_declares_at_most_32_taxonomies() {
    let many = |count: u32| {
        (0..count)
            .map(|at| series(20 + at * 5, &format!("t{at}")))
            .collect()
    };
    assert_eq!(
        site_declaring(many(32), None).unwrap().declared().count(),
        32
    );
    let invalid = site_declaring(many(33), None).unwrap_err();
    assert_eq!(
        found(&invalid),
        [("invalid-value", Some("taxonomies".to_owned()), Some(20))]
    );
    assert!(problems(&invalid)[0].message.contains("32"));
}

#[test]
fn the_default_category_is_a_path() {
    for bad in ["Not A Path", "a//b", ""] {
        let invalid = site_declaring(Vec::new(), Some(text(bad))).unwrap_err();
        assert_eq!(
            found(&invalid),
            [(
                "invalid-value",
                Some("site.default_category".to_owned()),
                Some(5)
            )],
            "{bad}"
        );
    }
    let invalid = site_declaring(Vec::new(), Some(Value::Integer(1))).unwrap_err();
    assert_eq!(
        found(&invalid),
        [(
            "wrong-type",
            Some("site.default_category".to_owned()),
            Some(5)
        )]
    );
}
