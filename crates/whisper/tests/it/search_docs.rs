//! What docs/guide shows of searching is what happens (specs/030-site-search FR-029). The parts of a theme
//! that docs/guide/themes.md shows are checked with the others, in `theme_docs`.

use crate::process::text;
use crate::searching::{post, settings};
use crate::site_repository::{ONE, Site, assert_status, short};
use crate::theme_docs::blocks;

const USAGE: &str = include_str!("../../../../docs/guide/usage.md");
const CONFIGURATION: &str = include_str!("../../../../docs/guide/configuration.md");

#[test]
fn the_search_of_the_guide_prints_what_it_shows() {
    let site = Site::new(ONE);
    let files = [
        ("site.toml", settings("en", "")),
        (
            "content/posts/wooden-boats.md",
            post(17, "Wooden boats", "", "How to build one."),
        ),
        (
            "content/posts/harbour.md",
            post(9, "In the harbour", "", "One boat was there."),
        ),
    ]
    .map(|(path, text)| (path, text.replace("2025-", "2026-")));
    let files = files
        .each_ref()
        .map(|(path, text)| (*path, text.as_bytes()));
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);

    let examples = blocks(USAGE, "example");
    let (_, example) = examples.iter().find(|(name, _)| *name == "search").unwrap();
    let (command, shown) = example.split_once('\n').unwrap();
    let words = command.strip_prefix("$ whisper ").unwrap();
    let args: Vec<&str> = words.split(' ').collect();
    let output = site.whisper(&args, &[], None);
    assert_status(&output, 0);
    let printed = text(&output.stdout)
        .replace(short(&site.head("main")), "5b6c7d8e9f0a")
        .replace("http://localhost:8080/", "https://example.com/");
    assert_eq!(printed, shown);
}

/// The guide names the languages with rules: all of them, and no other.
#[test]
fn the_guide_names_every_language_with_rules() {
    let (_, after) = CONFIGURATION
        .split_once("The languages with rules are ")
        .unwrap();
    let (list, _) = after.split_once(". ").unwrap();
    let list = list.replace('\n', " ").replace("and ", "");
    let codes = [
        ("Arabic", "ar"),
        ("Danish", "da"),
        ("Dutch", "nl"),
        ("English", "en"),
        ("Finnish", "fi"),
        ("French", "fr"),
        ("German", "de"),
        ("Greek", "el"),
        ("Hungarian", "hu"),
        ("Italian", "it"),
        ("Norwegian", "no"),
        ("Portuguese", "pt"),
        ("Romanian", "ro"),
        ("Russian", "ru"),
        ("Spanish", "es"),
        ("Swedish", "sv"),
        ("Tamil", "ta"),
        ("Turkish", "tr"),
    ];
    let names: Vec<&str> = codes.iter().map(|(name, _)| *name).collect();
    assert_eq!(list.split(", ").collect::<Vec<_>>(), names);
    for (name, code) in codes {
        let language = domain::search::Language::new(code).unwrap();
        assert!(language.has_rules(), "{name}");
    }
}
