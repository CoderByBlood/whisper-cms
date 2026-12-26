//! What docs/guide says of feeds is true: its podcast theme and its plugin build and pass their tests in both
//! languages, and its tables are those of the code (specs/031-feeds FR-022, FR-030).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use domain::feed::{ELEMENTS, ElementRule, FeedFormat, FeedPlace, Sort};
use domain::proposal::{AcceptanceRule, Place};

use crate::extensions::Shop;
use crate::site::arg;
use crate::starter::{build, project};
use crate::theme_docs::{blocks, codes, column_of, write};

const PLUGINS: &str = include_str!("../../../../docs/guide/extensions.md");
const THEMES: &str = include_str!("../../../../docs/guide/themes.md");

/// The starter's theme, with the podcast of the guide added as it says, builds and passes both tests.
fn the_podcast_is_built_and_tested(language: &str) {
    let shop = Shop::new();
    let folder = project(&shop, "theme", language);
    let append = |path: &str, more: &str| {
        let file = folder.join(path);
        let there = fs::read_to_string(&file).unwrap();
        fs::write(file, format!("{there}\n{more}")).unwrap();
    };
    let replace = |path: &str, old: &str, new: &str| {
        let file = folder.join(path);
        let there = fs::read_to_string(&file).unwrap();
        assert_eq!(there.matches(old).count(), 1, "{there}");
        fs::write(file, there.replace(old, new)).unwrap();
    };
    for (_, settings) in blocks(THEMES, "podcast-site") {
        append("tests/site/site.toml", &settings);
    }
    fs::create_dir_all(folder.join("tests/site/content/episodes")).unwrap();
    write(THEMES, "podcast", language, &folder);
    for (name, handler) in blocks(THEMES, "podcast-handler") {
        let (of, path) = name.split_once(' ').unwrap();
        if of == language {
            append(path, &handler);
        }
    }
    if language == "rust" {
        replace(
            "src/lib.rs",
            "    fallback: show,\n",
            "    fallback: show,\n    feed(\"rss\"): rss,\n",
        );
    } else {
        let line = "\"templates\": {";
        replace(
            "package.json",
            line,
            &format!("\"routes\": {{ \"feed:rss\": \"rss\" }},\n    {line}"),
        );
    }
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("7 tests, 0 failed\n"), "{tested}");
}

#[test]
fn the_podcast_in_rust_is_built_and_tested() {
    the_podcast_is_built_and_tested("rust");
}

#[test]
fn the_podcast_in_assemblyscript_is_built_and_tested() {
    the_podcast_is_built_and_tested("assemblyscript");
}

fn the_plugin_is_built_and_tested(language: &str) {
    let shop = Shop::new();
    let folder = project(&shop, "plugin", language);
    for name in ["hello.toml", "hello.rs"] {
        let _ = fs::remove_file(folder.join("tests").join(name));
    }
    write(PLUGINS, "feeds", language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("3 tests, 0 failed\n"), "{tested}");
}

#[test]
fn the_plugin_in_rust_is_built_and_tested() {
    the_plugin_is_built_and_tested("rust");
}

#[test]
fn the_plugin_in_assemblyscript_is_built_and_tested() {
    the_plugin_is_built_and_tested("assemblyscript");
}

/// What the documentation says that a text or an attribute can be.
fn sort(of: Sort) -> String {
    let said = match of {
        Sort::Text => "text",
        Sort::Words(128) => "short words",
        Sort::Words(most) if most < 4_000 => return format!("words, at most {most} characters"),
        Sort::Words(_) => "words",
        Sort::Address => "address",
        Sort::Number(0) => "number",
        Sort::Number(least) => return format!("number from {least}"),
        Sort::Decimal => "number, such as `3.5`",
        Sort::Choice(all) => return format!("`{}`", all.join("`, `")),
        Sort::MediaType => "media type",
        Sort::Language => "language, such as `de`",
        Sort::Duration => "seconds, or `1:02:03`",
        Sort::Uuid => "UUID",
    };
    said.to_owned()
}

/// The row of the documentation for an element.
fn row(rule: &ElementRule) -> String {
    let places: Vec<&str> = rule.places.iter().map(|place| place.as_str()).collect();
    let many = if rule.once { "one" } else { "any" };
    let format = match rule.format {
        Some(FeedFormat::Rss) => "RSS",
        Some(FeedFormat::Atom) => "Atom",
        None => "both",
    };
    let attributes: Vec<String> = rule
        .attributes
        .iter()
        .map(|one| {
            let optional = if one.needed { "" } else { "optional; " };
            format!("`{}` ({optional}{})", one.name, sort(one.sort))
        })
        .collect();
    format!(
        "| `{}` | {} | {many} | {format} | {} | {} |",
        rule.name,
        places.join(", "),
        rule.text.map_or_else(|| "none".to_owned(), sort),
        if attributes.is_empty() {
            "none".to_owned()
        } else {
            attributes.join(", ")
        },
    )
}

#[test]
fn the_elements_are_those_that_are_accepted() {
    let (_, after) = PLUGINS.split_once("| Element | Where | ").unwrap();
    let rows: Vec<&str> = after
        .lines()
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .collect();
    let expected: Vec<String> = ELEMENTS.iter().map(row).collect();
    assert_eq!(rows, expected, "{}", expected.join("\n"));
}

#[test]
fn the_places_and_what_a_theme_can_refuse_are_those_of_the_code() {
    let places: Vec<&str> = column_of(PLUGINS, "\n### Additions to feeds\n", 0)
        .into_iter()
        .flat_map(codes)
        .collect();
    assert!(FeedPlace::ALL.iter().map(|place| place.as_str()).eq(places));
    let settings = column_of(THEMES, "\n**In feeds**", 0);
    let settings: Vec<&str> = settings.into_iter().flat_map(codes).collect();
    let keys: Vec<String> = AcceptanceRule::FEEDS
        .iter()
        .map(|rule| format!("feeds.{}", rule.key()))
        .collect();
    assert_eq!(settings, keys);
    assert_eq!(Place::Feed(FeedPlace::Feed).as_str(), "feed");
}
