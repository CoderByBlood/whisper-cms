//! docs/guide/components.md says what is true: its post and its pattern are shown, its plugin builds in both
//! languages, and its template shows a component in a theme (specs/036-content-components FR-030).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use domain::setting::SettingType;
use serde_json::Value;
use testkit::packages::Package;

use crate::child::{child, show};
use crate::components::{add, commit_texts, plain};
use crate::default_theme::{shown_by_default, test_site};
use crate::extensions::Shop;
use crate::menu_pages::serve;
use crate::process::text;
use crate::searching::post;
use crate::site::arg;
use crate::site_repository::{Site, assert_status};
use crate::starter::{build, project};
use crate::theme_docs::{blocks, codes, column_of};

const DOCS: &str = include_str!("../../../../docs/guide/components.md");
const EXTENSIONS: &str = include_str!("../../../../docs/guide/extensions.md");
const STARTER: &str = include_str!("../../starters/rust/Cargo.toml");
const PATTERN: &str = "content/patterns/letters.md";

/// The block `name` of the guide.
fn block(name: &str) -> String {
    let mut all = blocks(DOCS, "component").into_iter();
    all.find(|(one, _)| *one == name).unwrap().1
}

/// What the guide adds to the settings of a project in Rust.
fn facts() -> String {
    block("rust Cargo.toml")
}

/// The plugin `acme/hello` with the component of the starter and that of the guide, not signed.
fn hello() -> Package {
    let (_, notice) = STARTER
        .split_once("[package.metadata.whispercms.components")
        .unwrap();
    let (notice, _) = notice.split_once("\n# A project").unwrap();
    let both = format!(
        "[package.metadata.whispercms.components{notice}\n{}",
        facts()
    );
    let plugin = Package::plugin("acme/hello", "1.0.0").manifest_with("\"^0.3\"", "\"^0.3.13\"");
    plugin.stating(&both.replace("package.metadata.whispercms.", ""))
}

/// The files of the guide, and what its links lead to.
fn guided(site: &Site) {
    let soup = "content/posts/soup.md";
    let used = post(19, "Letters", "", &block("use"));
    commit_texts(
        site,
        &[
            (soup.to_owned(), block(soup)),
            ("content/posts/letters.md".to_owned(), used),
            (PATTERN.to_owned(), block(PATTERN)),
            (
                "content/pages/about.md".to_owned(),
                post(1, "About", "", "Us\n"),
            ),
        ],
    );
    add(site, "acme/hello", hello());
}

#[test]
fn the_post_and_the_pattern_of_the_guide_are_shown() {
    let site = plain(&[], &[]);
    add(&site, "acme/hello", hello());
    assert_status(&site.pull(&[]), 0);
    let list = block("commands");
    let list: Vec<_> = list.trim_end().split(' ').skip(1).collect();
    let listed = site.whisper(&list, &[], None);
    assert_status(&listed, 0);
    assert_eq!(text(&listed.stdout), block("list"));

    guided(&site);
    assert_status(&site.pull(&[]), 0);
    let checked = site.whisper(&["validate"], &[], None);
    let said = text(&checked.stdout) + &text(&checked.stderr);
    assert_status(&checked, 0);
    assert!(!said.contains("component"), "{said}");
    let server = serve(&site);
    let soup = server.get("/2026/12/20/soup/").text();
    for part in [
        "<li>Time: 25 minutes</li>",
        "<li>Servings: 4</li>",
        "<li>easy</li>",
        "<strong>Warning</strong>",
        "<p>Do not <strong>shake</strong> the tin. See <a href=\"/about/\">who we are</a>.</p>",
        "<p>Serve it hot.</p>",
    ] {
        assert!(soup.contains(part), "{part}: {soup}");
    }
    let letters = server.get("/2025/12/19/letters/").text();
    let expected = "<p>A new recipe every Friday: <a href=\"/about/\">write to us</a>.</p>";
    assert!(letters.contains(expected), "{letters}");
}

#[test]
fn the_template_of_the_guide_shows_a_component() {
    let site = shown_by_default(&test_site());
    guided(&site);
    let file = "templates/components/acme-hello-notice.html";
    show(&site, child("").with(file, block(file).as_bytes()));
    let soup = serve(&site).get("/2026/12/20/soup/").text();
    let (_, aside) = soup
        .split_once("<aside class=\"notice notice-warning\">")
        .unwrap();
    assert!(
        aside.trim_start().starts_with("<p>Do not <strong>"),
        "{aside}"
    );
}

/// Writes the component of the guide and its test into the project of `language` in `folder`.
fn follow(language: &str, folder: &Path) {
    if language == "rust" {
        let file = folder.join("Cargo.toml");
        let settings = fs::read_to_string(&file).unwrap();
        fs::write(file, format!("{settings}\n{}", facts())).unwrap();
    } else {
        let file = folder.join("package.json");
        let mut settings: Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let mut added: Value = serde_json::from_str(&block("assemblyscript package.json")).unwrap();
        let there = settings.pointer_mut("/whispercms/components").unwrap();
        there
            .as_object_mut()
            .unwrap()
            .append(added.as_object_mut().unwrap());
        fs::write(file, serde_json::to_string_pretty(&settings).unwrap()).unwrap();
    }
    // The project of these tests has another name than that of the guide.
    let tests = block("both tests/facts.toml");
    let tests = tests.replace("acme-hello", &format!("fixtures-starter-{language}"));
    fs::write(folder.join("tests/facts.toml"), tests).unwrap();
}

fn the_plugin_is_built_and_tested(language: &str) {
    let shop = Shop::new();
    let folder = project(&shop, "plugin", language);
    follow(language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(
        tested.contains("ok    shows the facts of a recipe"),
        "{tested}"
    );
    assert!(tested.ends_with("5 tests, 0 failed\n"), "{tested}");
}

#[test]
fn the_plugin_in_rust_is_built_and_tested() {
    the_plugin_is_built_and_tested("rust");
}

#[test]
fn the_plugin_in_assemblyscript_is_built_and_tested() {
    the_plugin_is_built_and_tested("assemblyscript");
}

/// The problems and the types in the tables are those that there are.
#[test]
fn the_tables_of_the_guide_are_complete() {
    let problems = column_of(DOCS, "## Problems", 0)
        .into_iter()
        .flat_map(codes);
    let expected = [
        "component-taken",
        "invalid-component-value",
        "misplaced-component",
        "missing-value",
        "pattern-loop",
        "too-many-components",
        "unknown-component",
        "unknown-library",
        "unknown-media",
        "unknown-pattern",
        "unknown-value",
    ];
    assert_eq!(problems.collect::<BTreeSet<_>>(), expected.into());
    let (_, components) = EXTENSIONS.split_once("\n### Components\n").unwrap();
    let types = components.lines().find(|line| line.starts_with("| `type`"));
    let types: BTreeSet<_> = codes(types.unwrap()).skip(1).collect();
    let all = SettingType::ALL.iter().map(|one| one.as_str());
    let of_components = all.filter(|one| !["long_text", "color"].contains(one));
    assert_eq!(types, of_components.collect());
}
