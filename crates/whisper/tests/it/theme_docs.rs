//! docs/guide/themes.md says what is true: its theme builds and passes its test in both languages, what it
//! shows of the starter is there, and its tables are those of the code (specs/025-theme-runtime
//! FR-030).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use domain::feed::FeedLimits;
use domain::media::MediaType;
use domain::theme::{
    AnswerLimits, LookupLimits, PAGE_HEADERS, PageHeader, Route, RoutePattern, Routes, ValuePath,
};
use serde_json::Value;

use crate::extensions::Shop;
use crate::site::arg;
use crate::starter::{build, project};

const DOCS: &str = include_str!("../../../../docs/guide/themes.md");

/// The blocks of code of `docs` that come after a comment `<!-- KIND: NAME -->`, each with its name,
/// without what they are indented by.
pub fn blocks(docs: &'static str, kind: &str) -> Vec<(&'static str, String)> {
    let open = format!("<!-- {kind}: ");
    docs.split(&open)
        .skip(1)
        .map(|after| {
            let (name, after) = after.split_once(" -->\n").unwrap();
            let indented = after.len() - after.trim_start_matches(' ').len();
            let lines = after.lines().map(|line| line.get(indented..).unwrap_or(""));
            let block: Vec<&str> = lines
                .skip(1)
                .take_while(|line| !line.starts_with("```"))
                .collect();
            (name, block.join("\n") + "\n")
        })
        .collect()
}

/// The cells of the column `column` of the table of this documentation that comes after `heading`.
fn column(heading: &str, column: usize) -> Vec<&'static str> {
    column_of(DOCS, heading, column)
}

/// The cells of the column `column` of the table of `docs` that comes after `heading`.
pub fn column_of(docs: &'static str, heading: &str, column: usize) -> Vec<&'static str> {
    let (_, after) = docs.split_once(heading).unwrap();
    let table = after
        .lines()
        .skip_while(|line| !line.starts_with("| "))
        .take_while(|line| line.starts_with("| "));
    table
        .skip(2)
        .map(|line| line.split('|').nth(column + 1).unwrap().trim())
        .collect()
}

/// The texts in code within `cell`.
pub fn codes(cell: &'static str) -> impl Iterator<Item = &'static str> {
    cell.split('`').skip(1).step_by(2)
}

/// Puts the documentation's theme in the place of the starter's, as it says.
fn follow(language: &str, folder: &Path) {
    fs::remove_file(folder.join("tests/pages.toml")).unwrap();
    fs::remove_file(folder.join("tests/front-page.toml")).unwrap();
    fs::remove_file(folder.join("tests/menus.toml")).unwrap();
    fs::remove_file(folder.join("tests/widgets.toml")).unwrap();
    if language == "rust" {
        fs::remove_file(folder.join("tests/pages.rs")).unwrap();
    }
    write(DOCS, "example", language, folder);
}

/// Writes the blocks of `kind` of `docs` that are for `language` into the project in `folder`. The
/// settings are added to those that are there.
pub fn write(docs: &'static str, kind: &str, language: &str, folder: &Path) {
    for (name, text) in blocks(docs, kind) {
        let (of, path) = name.split_once(' ').unwrap();
        if of != language && of != "both" {
            continue;
        }
        let file = folder.join(path);
        let text = match path {
            "Cargo.toml" => {
                let (_, line) = text.split_once('\n').unwrap();
                let settings = fs::read_to_string(&file).unwrap();
                let of_starter = [
                    "\noptional = []\n",
                    "\noptional = [\"log\", \"read-content\"]\n",
                ];
                let there = of_starter.into_iter().find(|one| settings.contains(one));
                settings.replace(there.unwrap(), &format!("\n{line}"))
            }
            "package.json" => {
                let mut settings: Value =
                    serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
                let shown: Value = serde_json::from_str(&text).unwrap();
                let shown = shown["whispercms"].as_object().unwrap().clone();
                settings["whispercms"]
                    .as_object_mut()
                    .unwrap()
                    .extend(shown);
                settings.to_string()
            }
            _ => text,
        };
        fs::write(file, text).unwrap();
    }
}

/// The theme of the documentation in `language` builds, and passes the documentation's test.
fn is_built_and_tested(language: &str) {
    let shop = Shop::new();
    let folder = project(&shop, "theme", language);
    follow(language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("2 tests, 0 failed\n"), "{tested}");
}

#[test]
fn the_theme_in_rust_is_built_and_tested() {
    is_built_and_tested("rust");
}

#[test]
fn the_theme_in_assemblyscript_is_built_and_tested() {
    is_built_and_tested("assemblyscript");
}

#[test]
fn what_is_shown_of_the_starter_is_there() {
    let starters = Path::new(env!("CARGO_MANIFEST_DIR")).join("starters");
    let parts = blocks(DOCS, "part");
    assert_eq!(parts.len(), 5);
    for (path, part) in parts {
        let file = fs::read_to_string(starters.join(path)).unwrap();
        // The documentation shows lines without what they are indented by in the file.
        let trimmed = |text: &str| text.lines().map(str::trim).collect::<Vec<_>>().join("\n");
        assert!(trimmed(&file).contains(&trimmed(&part)), "{path}: {part}");
    }
}

#[test]
fn every_route_of_the_table_is_one() {
    let routes: Vec<&str> = column("\n## Routes\n", 0)
        .into_iter()
        .flat_map(codes)
        .collect();
    assert_eq!(routes.len(), 15);
    for route in routes {
        let read = Route::parse(&format!("GET {route}")).unwrap();
        assert_eq!(read.to_string(), format!("GET {route}"));
    }
}

#[test]
fn the_headers_and_the_endings_of_assets_are_those_that_are_accepted() {
    let headers: Vec<&str> = column("\n### Headers\n", 0)
        .into_iter()
        .flat_map(codes)
        .collect();
    assert_eq!(headers, PageHeader::names().collect::<Vec<_>>());
    let policy = PAGE_HEADERS
        .iter()
        .find(|(name, _)| *name == "content-security-policy");
    assert!(DOCS.contains(policy.unwrap().1));
    let endings: Vec<&str> = column("\n## Assets\n", 1)
        .into_iter()
        .flat_map(codes)
        .collect();
    let once: BTreeSet<&str> = endings.iter().copied().collect();
    assert_eq!(once.len(), endings.len());
    for ending in &endings {
        assert!(
            MediaType::of_asset(&format!("a.{ending}")).is_some(),
            "{ending}"
        );
    }
    // Every ending that a file of `media/` has a type for, but those of whole pages.
    let source = include_str!("../../../domain/src/media.rs");
    let (_, types) = source.split_once("const TYPES: ").unwrap();
    let (types, _) = types.split_once("\n];").unwrap();
    let listed: BTreeSet<&str> = types
        .split("&[\"")
        .skip(1)
        .filter_map(|after| after.split_once(']'))
        .flat_map(|(names, _)| names.split('"').step_by(2))
        .filter(|name| MediaType::of_asset(&format!("a.{name}")).is_some())
        .collect();
    assert_eq!(once, listed);
}

#[test]
fn the_limits_are_those_that_are_applied() {
    let mib = |bytes: usize| format!("{} MiB", bytes >> 20);
    let limits = [
        Routes::MAX.to_string(),
        RoutePattern::SEGMENTS.to_string(),
        mib(AnswerLimits::BYTES),
        mib(FeedLimits::FEED),
        AnswerLimits::DEPTH.to_string(),
        AnswerLimits::HEADERS.to_string(),
        format!("{} KiB", AnswerLimits::HEADER_BYTES >> 10),
        format!(
            "{},{:03} characters",
            PageHeader::VALUE / 1_000,
            PageHeader::VALUE % 1_000
        ),
        ValuePath::PARTS.to_string(),
        format!(
            "{}; {} in one that filters the sitemap",
            LookupLimits::LOOKUPS,
            LookupLimits::LOOKUPS_OF_FILTERS
        ),
        LookupLimits::ITEMS.to_string(),
        LookupLimits::BODIES.to_string(),
        mib(LookupLimits::BODY_BYTES),
        LookupLimits::CONDITIONS.to_string(),
    ];
    assert_eq!(column("\n## Limits\n", 1), limits);
}

/// The names of the public fields of the struct `name` in `source`, as the host writes them.
fn members(source: &'static str, name: &str) -> BTreeSet<&'static str> {
    let (_, after) = source
        .split_once(&format!("\npub struct {name} {{\n"))
        .unwrap();
    let (body, _) = after.split_once("\n}").unwrap();
    body.lines()
        .filter_map(|line| line.trim().strip_prefix("pub ")?.split_once(':'))
        .map(|(field, _)| if field == "type_name" { "type" } else { field })
        .collect()
}

/// The SDK's types have every value, as the tests of parity show.
#[test]
fn the_values_are_those_that_the_sdk_has() {
    let found = include_str!("../../../sdk/src/theme/found.rs");
    let request = include_str!("../../../sdk/src/theme/request.rs");
    let named = |heading: &str| -> BTreeSet<&str> {
        let first = column(heading, 0).into_iter();
        first.map(|cell| codes(cell).next().unwrap()).collect()
    };
    assert_eq!(named("\n### The request\n"), members(request, "Request"));
    assert_eq!(named("`found.item`:\n"), members(found, "Item"));
    // Beside its listing, a page has what was typed and the addresses of its feeds.
    let mut listing = members(found, "Listing");
    listing.extend(["search", "feeds"]);
    assert_eq!(named("in `found` itself:\n"), listing);
}
