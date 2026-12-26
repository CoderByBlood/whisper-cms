//! Contract tests of `[regions]` (specs/035-theme-regions-widgets contracts/configuration.md).

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use std::path::PathBuf;

use application::configuration::{Problem, SourceFile, validate_site};
use domain::configuration::SiteConfiguration;
use domain::content::{ContentKind, TaxonomySlug, TermId, TermPath, TypeSlug};
use domain::menu::{LocationName, MenuName};
use domain::widget::{Count, Heading, Kind, Periods, PluginWidget, Title, Widget, WidgetHtml};
use testkit::packages::document;

use crate::support;

/// The lines before what a test writes.
const SITE: &str = "schema = 1
[site]
title = \"Example\"
base_address = \"https://example.com/\"
[environments]
production = \"main\"
[types.recipes]
name = \"Recipes\"
[types.docs]
name = \"Docs\"
hierarchical = true
[taxonomies.cuisines]
name = \"Cuisines\"
kinds = [\"recipes\"]
[taxonomies.places]
name = \"Places\"
hierarchical = true
kinds = [\"posts\"]
[menus]
main = []
";

/// The line that a test writes first.
const FIRST: u32 = 21;

fn read(toml: &str) -> Result<SiteConfiguration, Vec<Problem>> {
    let file = SourceFile {
        path: PathBuf::from(support::site()),
        root: document(&format!("{SITE}{toml}")),
    };
    validate_site(&file).map_err(|invalid| {
        let files = invalid.files.iter();
        let problems = files.flat_map(|(_, problems)| problems.iter().cloned());
        problems.collect()
    })
}

/// The one problem of a site: its code, setting, line, and all of its text.
fn refused(toml: &str) -> (&'static str, String, u32, String) {
    let problems = read(toml).unwrap_err();
    let [problem] = problems.as_slice() else {
        panic!("{toml}: {problems:?}");
    };
    let help = problem.help.as_deref().unwrap_or_default();
    let expected = problem.expected.as_deref().unwrap_or_default();
    (
        problem.code.as_str(),
        problem.setting.clone().unwrap_or_default(),
        problem.position.unwrap().line,
        format!("{} {expected} {help}", problem.message),
    )
}

/// The one problem of a sidebar with the widget `text`.
fn widget_refused(text: &str, code: &str, setting: &str, says: &str) {
    let toml = format!("[regions]\nsidebar = [{{ widget = \"search\" }}, {text}]\n");
    let (found, at, line, said) = refused(&toml);
    let place = format!("regions.sidebar[1]{setting}");
    assert_eq!(
        (found, at, line),
        (code, place, FIRST + 1),
        "{text}: {said}"
    );
    assert!(said.contains(says), "{text}: {said}");
}

/// The widgets in the region `sidebar`.
fn sidebar(site: &SiteConfiguration) -> &[Widget] {
    site.regions().at(&LocationName::new("sidebar").unwrap())
}

/// The one widget that `text` writes.
fn one(text: &str) -> Widget {
    let site = read(&format!("[regions]\nsidebar = [{{ {text} }}]\n")).unwrap();
    let [widget] = sidebar(&site) else {
        panic!("{text}");
    };
    widget.clone()
}

fn recent(kind: ContentKind, term: Option<TermId>, count: i64, dates: bool) -> Kind {
    let count = Count::new(count).unwrap();
    Kind::RecentPosts {
        kind,
        term,
        count,
        dates,
    }
}

fn taxonomy(slug: &str) -> TaxonomySlug {
    TaxonomySlug::new(slug).unwrap()
}

#[test]
fn each_kind_has_its_settings_and_defaults() {
    let recipes = ContentKind::Custom(TypeSlug::new("recipes").unwrap());
    let boats = TermId::new(taxonomy("categories"), TermPath::new("boats/sail").unwrap());
    let archives = |by, count, counts| Kind::Archives {
        by,
        count: Count::new(count).unwrap(),
        counts,
    };
    let categories = |slug, counts, nested| Kind::Categories {
        taxonomy: taxonomy(slug),
        counts,
        nested,
    };
    let tags = |slug, count| Kind::TagCloud {
        taxonomy: taxonomy(slug),
        count: Count::new(count).unwrap(),
    };
    for (text, kind) in [
        (
            "widget = \"recent-posts\"",
            recent(ContentKind::Post, None, 5, false),
        ),
        (
            "widget = \"recent-posts\", type = \"recipes\", term = \"categories:boats/sail\", count = 20, dates = true",
            recent(recipes, Some(boats), 20, true),
        ),
        (
            "widget = \"categories\"",
            categories("categories", false, true),
        ),
        (
            "widget = \"categories\", taxonomy = \"places\", counts = true, nested = false",
            categories("places", true, false),
        ),
        ("widget = \"tag-cloud\"", tags("tags", 45)),
        (
            "widget = \"tag-cloud\", taxonomy = \"cuisines\", count = 100",
            tags("cuisines", 100),
        ),
        (
            "widget = \"tag-cloud\", taxonomy = \"categories\"",
            tags("categories", 45),
        ),
        ("widget = \"search\"", Kind::Search),
        ("widget = \"archives\"", archives(Periods::Month, 12, false)),
        (
            "widget = \"archives\", by = \"year\", count = 120, counts = true",
            archives(Periods::Year, 120, true),
        ),
        (
            "widget = \"archives\", by = \"month\"",
            archives(Periods::Month, 12, false),
        ),
        (
            "widget = \"html\", html = \"<p>Hi</p>\"",
            Kind::Html(WidgetHtml::new("<p>Hi</p>").unwrap()),
        ),
        (
            "widget = \"menu\", menu = \"main\"",
            Kind::Menu(MenuName::new("main").unwrap()),
        ),
        (
            "widget = \"acme/shop:offers\"",
            Kind::Plugin(PluginWidget::parse("acme/shop:offers").unwrap()),
        ),
    ] {
        let heading = Heading::Usual;
        assert_eq!(one(text), Widget { heading, kind }, "{text}");
    }
}

#[test]
fn a_title_is_the_usual_one_the_owners_or_none() {
    let heading = |title: &str| one(&format!("widget = \"search\"{title}")).heading;
    assert_eq!(heading(""), Heading::Usual);
    assert_eq!(heading(", title = \"\""), Heading::None);
    let own = Title::new("Find <it>").unwrap();
    assert_eq!(heading(", title = \"Find <it>\""), Heading::Own(own));
}

#[test]
fn both_ways_of_writing_give_the_same() {
    let tables = "[[regions.sidebar]]\nwidget = \"search\"\n\n[[regions.sidebar]]\nwidget = \"archives\"\ncount = 3\n";
    let line =
        "[regions]\nsidebar = [{ widget = \"search\" }, { widget = \"archives\", count = 3 }]\n";
    let [tables, line] = [tables, line].map(|text| read(text).unwrap());
    assert_eq!(tables.regions(), line.regions());
    assert_eq!(sidebar(&tables).len(), 2);
    assert_eq!(tables.fingerprint(), line.fingerprint());
}

#[test]
fn a_site_without_widgets_is_as_before() {
    let plain = read("").unwrap();
    assert!(plain.regions().all().is_empty());
    assert_eq!(sidebar(&plain), []);
    let empty = read("[regions]\n").unwrap();
    assert_eq!(empty.fingerprint(), plain.fingerprint());
    let some = read("[regions]\nsidebar = [{ widget = \"search\" }]\n").unwrap();
    assert_ne!(some.fingerprint(), plain.fingerprint());
}

/// The code of most problems of a value.
const INVALID: &str = "invalid-value";

/// Kinds with a setting and a value that it may not have, the code of the problem, and what it says.
const WRONG: [(&str, &str, &str, &str, &str); 27] = [
    ("search", "title", "1", "wrong-type", "must be a string"),
    (
        "recent-posts",
        "type",
        "1",
        "wrong-type",
        "must be a string",
    ),
    (
        "recent-posts",
        "type",
        "\"recipe\"",
        INVALID,
        "did you mean `recipes`?",
    ),
    (
        "recent-posts",
        "type",
        "\"x\"",
        INVALID,
        "declare it in `[types.x]`",
    ),
    (
        "recent-posts",
        "type",
        "\"docs\"",
        INVALID,
        "whose items have dates",
    ),
    (
        "recent-posts",
        "type",
        "\"pages\"",
        INVALID,
        "whose items have dates",
    ),
    (
        "recent-posts",
        "term",
        "\"boats\"",
        INVALID,
        "such as `categories:boats/sail`",
    ),
    (
        "recent-posts",
        "term",
        "\"category:a\"",
        INVALID,
        "did you mean `categories`?",
    ),
    (
        "recent-posts",
        "count",
        "\"5\"",
        "wrong-type",
        "must be an integer",
    ),
    ("recent-posts", "count", "0", INVALID, "20"),
    ("recent-posts", "count", "21", INVALID, "20"),
    (
        "recent-posts",
        "dates",
        "1",
        "wrong-type",
        "must be a boolean",
    ),
    ("tag-cloud", "count", "101", INVALID, "100"),
    (
        "tag-cloud",
        "taxonomy",
        "\"tag\"",
        INVALID,
        "did you mean `tags`?",
    ),
    (
        "tag-cloud",
        "taxonomy",
        "\"A B\"",
        INVALID,
        "which the site does not have",
    ),
    (
        "categories",
        "taxonomy",
        "1",
        "wrong-type",
        "must be a string",
    ),
    (
        "categories",
        "taxonomy",
        "\"tags\"",
        INVALID,
        "`tag-cloud` shows others",
    ),
    (
        "categories",
        "counts",
        "1",
        "wrong-type",
        "must be a boolean",
    ),
    (
        "categories",
        "nested",
        "1",
        "wrong-type",
        "must be a boolean",
    ),
    ("archives", "count", "121", INVALID, "120"),
    ("archives", "by", "\"week\"", INVALID, "`month` or `year`"),
    ("archives", "by", "1", "wrong-type", "must be a string"),
    ("html", "html", "1", "wrong-type", "must be a string"),
    ("menu", "menu", "1", "wrong-type", "must be a string"),
    (
        "menu",
        "menu",
        "\"mian\"",
        "unknown-menu",
        "did you mean `main`?",
    ),
    ("menu", "menu", "\"x\"", "unknown-menu", "`[[menus.x]]`"),
    ("menu", "menu", "\"A B\"", INVALID, "starting with a letter"),
];

#[test]
fn every_wrong_value_is_told_at_its_place_with_what_to_do() {
    let long = format!("\"{}\"", "é".repeat(201));
    let much = format!("\"{}\"", "a".repeat(16 * 1_024 + 1));
    let large = [
        ("search", "title", &*long, INVALID, "at most 200"),
        ("html", "html", &*much, INVALID, "16384"),
    ];
    for (kind, key, value, code, says) in WRONG.into_iter().chain(large) {
        let text = format!("{{ widget = \"{kind}\", {key} = {value} }}");
        widget_refused(&text, code, &format!(".{key}"), says);
    }
}

#[test]
fn what_a_kind_does_not_have_is_told_with_what_it_has() {
    for (kind, key, has) in [
        ("search", "count = 5", "one of `widget`, `title`"),
        (
            "recent-posts",
            "nested = true",
            "`type`, `term`, `count`, `dates`",
        ),
        ("categories", "count = 5", "`taxonomy`, `counts`, `nested`"),
        ("tag-cloud", "counts = true", "`taxonomy`, `count`"),
        ("archives", "taxonomy = \"tags\"", "`by`, `count`, `counts`"),
        (
            "acme/shop:offers",
            "html = \"a\"",
            "one of `widget`, `title`",
        ),
    ] {
        let text = format!("{{ widget = \"{kind}\", {key} }}");
        let name = key.split(' ').next().unwrap();
        widget_refused(&text, "unknown-setting", &format!(".{name}"), has);
    }
    let text = "{ widget = \"search\", titel = \"A\" }";
    widget_refused(text, "unknown-setting", ".titel", "did you mean `title`?");
    // What nothing has, `x`, comes with the help of a widget.
    let text = "{ widget = \"search\", zzz = \"A\" }";
    widget_refused(text, "unknown-setting", ".zzz", "zzz");
}

#[test]
fn a_widget_must_say_what_it_is() {
    let invalid = "invalid-value";
    for (text, setting, says) in [
        ("{ title = \"A\" }", "", "has no `widget`"),
        ("{ widget = \"html\" }", "", "has no `html`"),
        ("{ widget = \"menu\" }", "", "has no `menu`"),
        (
            "{ widget = \"recent-post\" }",
            ".widget",
            "did you mean `recent-posts`?",
        ),
        (
            "{ widget = \"zzz\" }",
            ".widget",
            "WhisperCMS has `recent-posts`, `categories`",
        ),
        (
            "{ widget = \"acme/shop\" }",
            ".widget",
            "`publisher/name:widget`",
        ),
        ("{ widget = \"acme:offers\" }", ".widget", ""),
        (
            "{ widget = \"acme/shop:Offers\" }",
            ".widget",
            "starting with a letter",
        ),
    ] {
        widget_refused(text, invalid, setting, says);
    }
    widget_refused(
        "{ widget = 1 }",
        "wrong-type",
        ".widget",
        "must be a string",
    );
    widget_refused("1", "wrong-type", "", "must be a table");
}

#[test]
fn regions_have_names_and_limits() {
    let widgets = |count: usize| vec!["{ widget = \"search\" }"; count].join(", ");
    let full = |count| format!("[regions]\nsidebar = [{}]\n", widgets(count));
    assert_eq!(sidebar(&read(&full(32)).unwrap()).len(), 32);
    let regions = |count: usize| -> String {
        let all = (0..count).map(|at| format!("r{at} = []\n"));
        std::iter::once("[regions]\n".to_owned())
            .chain(all)
            .collect()
    };
    assert_eq!(read(&regions(16)).unwrap().regions().all().len(), 16);
    for (toml, code, setting, line, says) in [
        (
            full(33),
            "invalid-value",
            "regions.sidebar",
            1,
            "at most 32",
        ),
        (regions(17), "invalid-value", "regions", 0, "at most 16"),
        (
            "[[regions]]\nsidebar = []\n".to_owned(),
            "wrong-type",
            "regions",
            0,
            "must be a table",
        ),
        (
            "[regions]\nside-bar = []\n".to_owned(),
            "invalid-value",
            "regions.side-bar",
            1,
            "digits, and `_`",
        ),
        (
            "[regions]\nsidebar = \"search\"\n".to_owned(),
            "wrong-type",
            "regions.sidebar",
            1,
            "must be a list of widgets",
        ),
    ] {
        let (found, at, on, said) = refused(&toml);
        assert_eq!((found, &*at, on), (code, setting, FIRST + line), "{said}");
        assert!(said.contains(says), "{said}");
    }
}

#[test]
fn each_problem_is_told_once_and_those_of_others_are_left_alone() {
    let settings = |toml: &str| -> Vec<String> {
        let problems = read(toml).unwrap_err();
        problems.into_iter().filter_map(|one| one.setting).collect()
    };
    let toml = "[regions]\nsidebar = [{ widget = \"search\", title = 1 }, { widget = \"archives\", by = 1, count = 0 }]\nfooter = [{}]\n";
    let expected = [
        "regions.sidebar[0].title",
        "regions.sidebar[1].by",
        "regions.sidebar[1].count",
        "regions.footer[0]",
    ];
    assert_eq!(settings(toml), expected);
    let toml = "[types.Bad]\nname = \"Bad\"\n[taxonomies.Bad]\nname = \"Bad\"\nkinds = [\"posts\"]\n\
                [regions]\nsidebar = [{ widget = \"recent-posts\", type = \"Bad\" }, { widget = \"tag-cloud\", taxonomy = \"x\" }]\n";
    let found = settings(toml);
    assert!(
        !found.iter().any(|one| one.starts_with("regions")),
        "{found:?}"
    );
    assert!(found.contains(&"types.Bad".to_owned()), "{found:?}");
}
