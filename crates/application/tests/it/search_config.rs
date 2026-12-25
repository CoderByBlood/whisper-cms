//! Contract tests of the settings of searches: `site.language`, `[search]`, and `searchable`
//! (specs/030-site-search contracts/configuration.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Key, Node, Position, Problem, Value, validate_site};
use domain::address::Permalinks;
use domain::configuration::SiteConfiguration;
use domain::content::ContentKind;
use support::{entry, file, site, site_entries, site_table, table, text};

/// The site with `language`, `search`, and other entries.
fn read(
    language: Option<Value>,
    search: Vec<(Key, Node)>,
    others: Vec<(Key, Node)>,
) -> Result<SiteConfiguration, Vec<Problem>> {
    let mut entries = site_entries();
    let mut own = site_table();
    own.extend(language.map(|language| entry(15, "language", language)));
    support::replace(&mut entries, "site", entry(2, "site", table(own)));
    if !search.is_empty() {
        entries.push(entry(20, "search", table(search)));
    }
    entries.extend(others);
    validate_site(&file(site(), entries)).map_err(|invalid| {
        let files = invalid.files.iter();
        files
            .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
            .collect()
    })
}

/// The one problem of a site: its code, setting, line, and message with its help.
fn refused(read: Result<SiteConfiguration, Vec<Problem>>) -> (&'static str, String, u32, String) {
    let problems = read.unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:?}");
    let problem = problems.first().unwrap();
    (
        problem.code.as_str(),
        problem.setting.clone().unwrap_or_default(),
        problem.position.unwrap().line,
        format!(
            "{} {}",
            problem.message,
            problem.help.as_deref().unwrap_or_default()
        ),
    )
}

/// A list on `line`.
fn list(line: u32, values: &[Value]) -> Value {
    let node = |value: &Value| Node {
        position: Position::new(line, 14),
        value: value.clone(),
    };
    Value::Array(values.iter().map(node).collect())
}

#[test]
fn a_site_without_the_settings_has_a_search_page_and_no_language() {
    let site = read(None, Vec::new(), Vec::new()).unwrap();
    assert_eq!(site.language(), None);
    assert_eq!(site.permalinks(), &Permalinks::default());
    let base = site.permalinks().search.as_ref().unwrap();
    assert_eq!(base.as_str(), "search");
    assert!(site.search_leaves_out().is_empty());
}

#[test]
fn a_language_is_a_standard_code() {
    for (written, code, rules) in [
        ("pt-br", "pt-BR", true),
        ("en", "en", true),
        ("ja", "ja", false),
    ] {
        let site = read(Some(text(written)), Vec::new(), Vec::new()).unwrap();
        let language = site.language().unwrap();
        assert_eq!((language.as_str(), language.has_rules()), (code, rules));
    }
    for wrong in ["english", "e1", "", "pt_BR", "und"] {
        let (code, setting, line, said) = refused(read(Some(text(wrong)), Vec::new(), Vec::new()));
        assert_eq!(
            (code, setting.as_str(), line),
            ("invalid-value", "site.language", 15)
        );
        assert!(said.contains("`en`") && said.contains("`pt-BR`"), "{said}");
    }
    let (code, ..) = refused(read(Some(Value::Integer(1)), Vec::new(), Vec::new()));
    assert_eq!(code, "wrong-type");
}

#[test]
fn the_base_is_a_segment_that_no_other_base_is() {
    let base = |base: &str| vec![entry(21, "base", text(base))];
    let site = read(None, base("find"), Vec::new()).unwrap();
    assert_eq!(site.permalinks().search.as_ref().unwrap().as_str(), "find");
    for wrong in ["", "a/b", "Search", "2026"] {
        let (code, setting, line, _) = refused(read(None, base(wrong), Vec::new()));
        assert_eq!(
            (code, setting.as_str(), line),
            ("invalid-value", "search.base", 21)
        );
    }
    let (code, setting, line, said) = refused(read(None, base("tag"), Vec::new()));
    assert_eq!(
        (code, setting.as_str(), line),
        ("same-base", "search.base", 21)
    );
    assert!(said.contains("`permalinks.tag_base`"), "{said}");
}

#[test]
fn searching_can_be_off() {
    let off = |base: &str| {
        vec![
            entry(21, "enabled", Value::Boolean(false)),
            entry(22, "base", text(base)),
        ]
    };
    // Without a search page, its base is no base either.
    for base in ["search", "tag"] {
        let site = read(None, off(base), Vec::new()).unwrap();
        assert_eq!(site.permalinks().search, None);
    }
    let on = read(None, Vec::new(), Vec::new()).unwrap();
    let off = read(None, off("search"), Vec::new()).unwrap();
    assert_ne!(on.fingerprint(), off.fingerprint());
    let wrong = vec![entry(21, "enabled", text("no"))];
    let (code, setting, ..) = refused(read(None, wrong, Vec::new()));
    assert_eq!((code, setting.as_str()), ("wrong-type", "search.enabled"));
}

#[test]
fn kinds_left_out_are_kinds_of_the_site() {
    let leave_out = |values: &[Value]| vec![entry(21, "leave_out", list(22, values))];
    let recipes = || {
        let name = entry(42, "name", text("Recipes"));
        let recipes = entry(41, "recipes", table(vec![name]));
        vec![entry(40, "types", table(vec![recipes]))]
    };
    let some = leave_out(&[text("pages"), text("recipes")]);
    let site = read(None, some, recipes()).unwrap();
    let left_out: Vec<&str> = site
        .search_leaves_out()
        .iter()
        .map(ContentKind::folder)
        .collect();
    assert_eq!(left_out.len(), 2);
    assert!(left_out.contains(&"pages") && left_out.contains(&"recipes"));
    let (code, setting, line, said) = refused(read(
        None,
        leave_out(&[text("posts"), text("recipes")]),
        Vec::new(),
    ));
    assert_eq!(
        (code, setting.as_str(), line),
        ("invalid-value", "search.leave_out", 22)
    );
    assert!(
        said.contains("[types.recipes]") && said.contains("`pages`"),
        "{said}"
    );
    let (code, _, line, _) = refused(read(None, leave_out(&[Value::Integer(1)]), Vec::new()));
    assert_eq!((code, line), ("wrong-type", 22));
    let no_list = vec![entry(21, "leave_out", text("pages"))];
    let (code, _, line, _) = refused(read(None, no_list, Vec::new()));
    assert_eq!((code, line), ("wrong-type", 21));
}

#[test]
fn types_with_problems_hide_no_problem_of_their_own_behind_a_kind_left_out() {
    let types = vec![entry(
        40,
        "types",
        table(vec![entry(41, "recipes", table(Vec::new()))]),
    )];
    let leave_out = vec![entry(21, "leave_out", list(22, &[text("recipes")]))];
    let (code, setting, ..) = refused(read(None, leave_out, types));
    assert_eq!(
        (code, setting.as_str()),
        ("missing-setting", "types.recipes.name")
    );
}

#[test]
fn only_fields_that_hold_words_are_searchable() {
    let field = |of: &str| {
        let field = vec![
            entry(43, "type", text(of)),
            entry(44, "searchable", Value::Boolean(true)),
        ];
        let field = entry(42, "f", table(field));
        vec![entry(
            40,
            "fields",
            table(vec![entry(41, "posts", table(vec![field]))]),
        )]
    };
    let site = read(None, Vec::new(), field("long_text")).unwrap();
    let posts = site.content_types().get(ContentKind::Post).unwrap();
    assert!(
        posts
            .fields()
            .iter()
            .all(|field| field.options().searchable)
    );
    let (_, setting, _, said) = refused(read(None, Vec::new(), field("integer")));
    assert_eq!(setting, "fields.posts.f.searchable");
    assert!(said.contains("integer"), "{said}");
}
