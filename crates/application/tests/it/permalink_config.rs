//! Contract tests of the permalink settings of `site.toml`: `[permalinks]`, each type's `base`
//! and `permalink`, and each taxonomy's `base` (specs/014-permalinks-url-resolution research R1,
//! contracts/whisper-cli.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Invalid, Key, Node, Position, Problem, Value, validate_site};
use domain::address::{PerPage, Permalinks, Segment, Structure};
use domain::configuration::SiteConfiguration;
use domain::content::{ContentKind, TaxonomySlug, TypeSlug};
use support::{entry, file, site, site_entries, table, text};

/// A valid site with `permalinks` from line 30 when any, `types` from line 40, and
/// `taxonomies` from line 70.
fn site_with(
    permalinks: Vec<(&str, Value)>,
    types: Vec<(Key, Node)>,
    taxonomies: Vec<(Key, Node)>,
) -> Result<SiteConfiguration, Invalid> {
    let mut entries = site_entries();
    if !permalinks.is_empty() {
        entries.push(entry(30, "permalinks", settings(31, permalinks)));
    }
    if !types.is_empty() {
        entries.push(entry(40, "types", table(types)));
    }
    if !taxonomies.is_empty() {
        entries.push(entry(70, "taxonomies", table(taxonomies)));
    }
    validate_site(&file(site(), entries))
}

/// A table of `settings`, one a line from `line`.
fn settings(line: u32, settings: Vec<(&str, Value)>) -> Value {
    table(
        settings
            .into_iter()
            .zip(line..)
            .map(|((name, value), at)| entry(at, name, value))
            .collect(),
    )
}

/// A type `slug` on `line`, named `Things`, with `settings` on the lines after.
fn declared_type(line: u32, slug: &str, settings_after: Vec<(&str, Value)>) -> (Key, Node) {
    let mut all = vec![("name", text("Things"))];
    all.extend(settings_after);
    entry(line, slug, settings(line + 1, all))
}

/// A taxonomy `slug` on `line` classifying posts, with `settings` on the lines after.
fn declared_taxonomy(line: u32, slug: &str, settings_after: Vec<(&str, Value)>) -> (Key, Node) {
    let kinds = Value::Array(vec![Node {
        position: Position::new(line + 2, 10),
        value: text("posts"),
    }]);
    let mut all = vec![("name", text("Audience")), ("kinds", kinds)];
    all.extend(settings_after);
    entry(line, slug, settings(line + 1, all))
}

/// Each problem as (code, setting, line).
fn found(invalid: &Invalid) -> Vec<(&'static str, Option<String>, Option<u32>)> {
    problems(invalid)
        .into_iter()
        .map(|p: Problem| (p.code.as_str(), p.setting, p.position.map(|at| at.line)))
        .collect()
}

fn problems(invalid: &Invalid) -> Vec<Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .collect()
}

/// The one problem of a site refused for it.
fn only_problem(result: Result<SiteConfiguration, Invalid>) -> Problem {
    let found = problems(&result.unwrap_err());
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

fn segment(text: &str) -> Segment {
    Segment::new(text).unwrap()
}

#[test]
fn a_site_without_permalinks_has_wordpress_s_defaults() {
    let site = site_with(Vec::new(), Vec::new(), Vec::new()).unwrap();
    assert_eq!(site.permalinks(), &Permalinks::default());
}

#[test]
fn every_permalink_setting_is_read() {
    let site = site_with(
        vec![
            ("posts", text("/{category}/{slug}/")),
            ("category_base", text("topics")),
            ("tag_base", text("labels")),
            ("author_base", text("by")),
            ("page_base", text("p")),
            ("date_base", text("archive")),
            ("per_page", Value::Integer(25)),
        ],
        vec![
            declared_type(
                41,
                "recipes",
                vec![
                    ("base", text("food")),
                    ("permalink", text("/food/{year}/{slug}/")),
                ],
            ),
            declared_type(
                50,
                "docs",
                vec![
                    ("hierarchical", Value::Boolean(true)),
                    ("base", text("handbook")),
                ],
            ),
        ],
        vec![declared_taxonomy(
            71,
            "audience",
            vec![("base", text("for"))],
        )],
    )
    .unwrap();
    assert_eq!(
        site.permalinks(),
        &Permalinks {
            posts: Structure::parse("/{category}/{slug}/").unwrap(),
            category_base: segment("topics"),
            tag_base: segment("labels"),
            author_base: segment("by"),
            page_base: segment("p"),
            date_base: Some(segment("archive")),
            per_page: PerPage::new(25).unwrap(),
            search: Some(segment("search")),
            feeds: Some(segment("feed")),
            front: None,
        }
    );
    let recipes = ContentKind::Custom(TypeSlug::new("recipes").unwrap());
    let declared = site.content_types().get(recipes).unwrap();
    assert_eq!(declared.base(), Some(&segment("food")));
    assert_eq!(
        declared.permalink(),
        Some(&Structure::parse("/food/{year}/{slug}/").unwrap())
    );
    let docs = ContentKind::Custom(TypeSlug::new("docs").unwrap());
    assert_eq!(
        site.content_types().get(docs).unwrap().base_name(),
        "handbook"
    );
    let audience = TaxonomySlug::new("audience").unwrap();
    let taxonomy = site.taxonomies().iter().find(|t| t.slug() == &audience);
    assert_eq!(taxonomy.unwrap().base_name(), "for");
}

#[test]
fn an_empty_date_base_puts_date_archives_at_the_top() {
    let site = site_with(vec![("date_base", text(""))], Vec::new(), Vec::new()).unwrap();
    assert_eq!(site.permalinks().date_base, None);
}

#[test]
fn a_structure_that_cannot_name_each_item_is_a_bad_structure() {
    for structure in [
        "/{year}/{title}/",
        "/{year}/{month}/",
        "/{slug}/{year}/",
        "{slug}",
        "/{month}/{slug}/",
        "/2026/{slug}/",
    ] {
        let problem = only_problem(site_with(
            vec![("posts", text(structure))],
            Vec::new(),
            Vec::new(),
        ));
        assert_eq!(problem.code.as_str(), "bad-structure", "{structure}");
        assert_eq!(problem.setting.as_deref(), Some("permalinks.posts"));
        assert_eq!(problem.position.map(|at| at.line), Some(31));
        assert!(problem.help.is_some());
    }
    let unknown = only_problem(site_with(
        vec![("posts", text("/{year}/{title}/"))],
        Vec::new(),
        Vec::new(),
    ));
    assert!(
        unknown.message.contains("unknown token `{title}`"),
        "{}",
        unknown.message
    );
}

#[test]
fn a_base_that_is_no_segment_or_a_year_is_an_invalid_value() {
    for (setting, value) in [
        ("category_base", ""),
        ("tag_base", "Tags"),
        ("author_base", "a/b"),
        ("page_base", "2026"),
        ("date_base", "über"),
    ] {
        let problem = only_problem(site_with(
            vec![(setting, text(value))],
            Vec::new(),
            Vec::new(),
        ));
        assert_eq!(
            (problem.code.as_str(), problem.setting.as_deref()),
            (
                "invalid-value",
                Some(format!("permalinks.{setting}").as_str())
            ),
            "{setting} = {value:?}"
        );
        assert!(problem.help.is_some());
    }
}

#[test]
fn the_number_of_items_a_page_shows_is_from_1_to_100() {
    for count in [0, -1, 101] {
        let problem = only_problem(site_with(
            vec![("per_page", Value::Integer(count))],
            Vec::new(),
            Vec::new(),
        ));
        assert_eq!(problem.code.as_str(), "invalid-value", "{count}");
        assert_eq!(problem.setting.as_deref(), Some("permalinks.per_page"));
        assert!(problem.help.is_some());
    }
    for count in [1, 100] {
        let site = site_with(
            vec![("per_page", Value::Integer(count))],
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
        assert_eq!(i64::from(site.permalinks().per_page.get()), count);
    }
}

#[test]
fn settings_of_the_wrong_type_are_wrong_type() {
    let invalid = site_with(
        vec![
            ("posts", Value::Integer(1)),
            ("tag_base", Value::Boolean(true)),
            ("date_base", Value::Integer(2)),
            ("per_page", text("10")),
        ],
        Vec::new(),
        Vec::new(),
    )
    .unwrap_err();
    let codes: Vec<_> = found(&invalid)
        .into_iter()
        .map(|(code, _, _)| code)
        .collect();
    assert_eq!(codes, ["wrong-type"; 4]);
}

#[test]
fn an_unknown_permalink_setting_is_an_unknown_setting() {
    let invalid = site_with(vec![("post", text("/{slug}/"))], Vec::new(), Vec::new()).unwrap_err();
    assert_eq!(
        found(&invalid),
        [(
            "unknown-setting",
            Some("permalinks.post".to_owned()),
            Some(31)
        )]
    );
}

#[test]
fn two_settings_with_one_base_are_the_same_base_at_the_second() {
    // Two permalink settings.
    let problem = only_problem(site_with(
        vec![("tag_base", text("category"))],
        Vec::new(),
        Vec::new(),
    ));
    assert_eq!(problem.code.as_str(), "same-base");
    assert_eq!(problem.setting.as_deref(), Some("permalinks.tag_base"));
    assert_eq!(problem.position.map(|at| at.line), Some(31));
    assert!(problem.message.contains("`permalinks.category_base`"));
    assert!(problem.help.is_some());
    // A second left to its default is found at the first.
    let problem = only_problem(site_with(
        vec![("tag_base", text("page"))],
        Vec::new(),
        Vec::new(),
    ));
    assert_eq!(problem.setting.as_deref(), Some("permalinks.page_base"));
    assert_eq!(problem.position.map(|at| at.line), Some(31));
    // A type's own base, and a type's slug as its base, found at its table.
    let problem = only_problem(site_with(
        Vec::new(),
        vec![declared_type(41, "recipes", vec![("base", text("author"))])],
        Vec::new(),
    ));
    assert_eq!(
        (
            problem.setting.as_deref(),
            problem.position.map(|at| at.line)
        ),
        (Some("types.recipes.base"), Some(43))
    );
    let problem = only_problem(site_with(
        vec![("author_base", text("recipes"))],
        vec![declared_type(41, "recipes", Vec::new())],
        Vec::new(),
    ));
    assert_eq!(
        (
            problem.setting.as_deref(),
            problem.position.map(|at| at.line)
        ),
        (Some("types.recipes.base"), Some(41))
    );
    // A taxonomy's base, as in contracts/whisper-cli.md.
    let problem = only_problem(site_with(
        Vec::new(),
        Vec::new(),
        vec![declared_taxonomy(71, "topics", vec![("base", text("tag"))])],
    ));
    assert_eq!(
        (
            problem.setting.as_deref(),
            problem.position.map(|at| at.line)
        ),
        (Some("taxonomies.topics.base"), Some(74))
    );
    let problem = only_problem(site_with(
        vec![("category_base", text("audience"))],
        Vec::new(),
        vec![declared_taxonomy(71, "audience", Vec::new())],
    ));
    assert_eq!(
        (
            problem.setting.as_deref(),
            problem.position.map(|at| at.line)
        ),
        (Some("taxonomies.audience.base"), Some(71))
    );
}

#[test]
fn a_type_s_permalink_and_base_are_checked() {
    // `{category}` is for posts only.
    let problem = only_problem(site_with(
        Vec::new(),
        vec![declared_type(
            41,
            "recipes",
            vec![("permalink", text("/{category}/{slug}/"))],
        )],
        Vec::new(),
    ));
    assert_eq!(
        (problem.code.as_str(), problem.setting.as_deref()),
        ("bad-structure", Some("types.recipes.permalink"))
    );
    assert!(
        problem
            .message
            .contains("categories do not classify recipes")
    );
    // A structure that cannot name each item, and a base that is no segment.
    for (setting, value, code) in [
        ("permalink", "/{year}/", "bad-structure"),
        ("base", "Food", "invalid-value"),
    ] {
        let problem = only_problem(site_with(
            Vec::new(),
            vec![declared_type(41, "recipes", vec![(setting, text(value))])],
            Vec::new(),
        ));
        assert_eq!(problem.code.as_str(), code, "{setting}");
        assert_eq!(
            problem.setting,
            Some(format!("types.recipes.{setting}")),
            "{setting}"
        );
    }
    // A hierarchical type has no structure.
    let problem = only_problem(site_with(
        Vec::new(),
        vec![declared_type(
            41,
            "docs",
            vec![
                ("hierarchical", Value::Boolean(true)),
                ("permalink", text("/docs/{slug}/")),
            ],
        )],
        Vec::new(),
    ));
    assert_eq!(
        (
            problem.code.as_str(),
            problem.setting.as_deref(),
            problem.position.map(|at| at.line)
        ),
        ("unknown-setting", Some("types.docs.permalink"), Some(44))
    );
    assert!(problem.help.is_some());
}

#[test]
fn a_type_whose_slug_is_a_year_needs_a_base() {
    let problem = only_problem(site_with(
        Vec::new(),
        vec![declared_type(41, "2026", Vec::new())],
        Vec::new(),
    ));
    assert_eq!(
        (
            problem.code.as_str(),
            problem.setting.as_deref(),
            problem.position.map(|at| at.line)
        ),
        ("invalid-value", Some("types.2026.base"), Some(41))
    );
    assert!(problem.help.is_some());
    let site = site_with(
        Vec::new(),
        vec![declared_type(41, "2026", vec![("base", text("year-book"))])],
        Vec::new(),
    )
    .unwrap();
    let kind = ContentKind::Custom(TypeSlug::new("2026").unwrap());
    assert_eq!(
        site.content_types().get(kind).unwrap().base_name(),
        "year-book"
    );
}

#[test]
fn a_taxonomy_s_base_is_a_segment() {
    let problem = only_problem(site_with(
        Vec::new(),
        Vec::new(),
        vec![declared_taxonomy(
            71,
            "audience",
            vec![("base", text("For"))],
        )],
    ));
    assert_eq!(
        (problem.code.as_str(), problem.setting.as_deref()),
        ("invalid-value", Some("taxonomies.audience.base"))
    );
}
