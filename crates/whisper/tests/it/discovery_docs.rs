//! What docs/guide/discovery.md says is true: its settings do what it says, its line shows what it lists, and
//! its theme and its SEO plugin build and pass their tests in both languages (specs/038-sitemaps-discovery
//! SC-014, FR-016, FR-017).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fmt::Write as _;
use std::fs;

use domain::discovery::NotAdded;
use testkit::conformance::picture_reader::png;
use testkit::packages::modules;

use crate::crawling::{addresses, crawled, start};
use crate::extensions::{Shop, acme};
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::{Site, assert_status, site_toml};
use crate::starter::{build, project};
use crate::theme_docs::{blocks, codes, column_of, write};
use crate::themes::{THEME, configuration, everything, shown, theme};

const DOCS: &str = include_str!("../../../../docs/guide/discovery.md");
const EXTENSIONS: &str = include_str!("../../../../docs/guide/extensions.md");

/// The environment that the guide calls the public one.
const LIVE: &str = "live = \"main\"\n";

/// The block `name` for `reader` of the guide.
fn block(reader: &str, name: &str) -> String {
    let mut all = blocks(DOCS, reader).into_iter();
    all.find(|(one, _)| *one == name).unwrap().1
}

/// The site of the tests with `toml` as its settings and an icon, checked.
fn site(toml: &str) -> Site {
    let site = shown(None, &[]);
    let icon = png(512, 512);
    let files = [
        ("site.toml", toml.as_bytes()),
        ("media/icon.png", icon.as_slice()),
    ];
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["validate"], &[], None), 0);
    site
}

#[test]
fn the_settings_for_owners_do_what_the_guide_says() {
    let icon = format!("[site]\n{}", block("owner", "icon"));
    let toml = configuration(None).replacen("[site]\n", &icon, 1);
    let toml = format!(
        "{toml}\n{}\n{}",
        block("owner", "sitemap"),
        block("owner", "robots")
    );
    let site = site(&toml);
    let server = start(&site);
    let files = addresses(&crawled(&server, "/sitemap.xml").text());
    assert_ne!(files, [] as [&str; 0]);
    for gone in ["pages", "tags", "authors"] {
        assert!(!files.iter().any(|file| file.contains(gone)), "{files:?}");
    }
    let robots = server.get("/robots.txt").text();
    assert!(robots.contains("Disallow: /internal/\n"), "{robots}");
    assert!(
        robots.contains("User-agent: GPTBot\nDisallow: /\n"),
        "{robots}"
    );
    assert_eq!(server.get("/favicon.ico").status, 302);
}

#[test]
fn a_site_can_be_kept_out_as_the_guide_says() {
    let site = Site::new(LIVE);
    let toml = format!("{}\n{}", site_toml(LIVE), block("owner", "discovery"));
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let server = Serving::start(&site, &["--environment", "live"]);
    assert_eq!(server.report["kept_out"], "setting");
    let page = server.get("/");
    assert_eq!(page.header("x-robots-tag"), Some("noindex, nofollow"));
    assert_eq!(server.get("/sitemap.xml").status, 404);
}

/// The guide's line for themes shows what belongs to a page, and each value of its table is there.
#[test]
fn the_line_and_the_values_for_themes_are_there() {
    let line = block("theme", "line");
    let values = column_of(DOCS, "\n## For authors of themes\n", 0);
    let values: Vec<_> = values.into_iter().flat_map(codes).collect();
    assert_eq!(values.len(), 4);
    let mut each = String::new();
    for value in &values {
        writeln!(each, "<p>{{% if {value} %}}has {value}{{% endif %}}</p>").unwrap();
    }
    let page = format!(
        "<!DOCTYPE html><html lang=\"en\"><head><title>x</title>\n{line}</head><body>\n{each}</body></html>\n"
    );
    let module = modules::answering(&[], &[&everything("page")]);
    let package = theme(&["GET fallback"], &module).with("templates/page.html", page.as_bytes());
    let package = package.signed(&acme()).unwrap();
    let site = shown(Some(THEME), &[(THEME, &package)]);
    let icon = format!("[site]\n{}", block("owner", "icon"));
    let toml = configuration(Some(THEME)).replacen("[site]\n", &icon, 1);
    let picture = png(512, 512);
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("media/icon.png", picture.as_slice()),
        ],
    );
    let page = start(&site).get("/about/").text();
    for part in ["rel=\"canonical\"", "name=\"robots\"", "rel=\"icon\""] {
        assert!(page.contains(part), "{part}: {page}");
    }
    for value in values {
        assert!(page.contains(&format!("has {value}<")), "{value}: {page}");
    }
}

/// The example `kind` of the guide, in a new project of a `project` in `language`, builds and passes its test.
fn is_built_and_tested(of: &str, kind: &str, language: &str, passed: &str) {
    let shop = Shop::new();
    let folder = project(&shop, of, language);
    let tests = folder.join("tests");
    // What the guide says to delete. The theme keeps the site that its tests are about.
    for entry in fs::read_dir(&tests).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            fs::remove_file(path).unwrap();
        }
    }
    for (name, _) in blocks(DOCS, kind) {
        let (_, path) = name.split_once(' ').unwrap();
        let path = folder.join(path);
        if path.starts_with(&tests) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
    }
    write(DOCS, kind, language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with(passed), "{tested}");
}

#[test]
fn the_theme_in_rust_is_built_and_tested() {
    is_built_and_tested("theme", "shop", "rust", "1 test, 0 failed\n");
}

#[test]
fn the_theme_in_assemblyscript_is_built_and_tested() {
    is_built_and_tested("theme", "shop", "assemblyscript", "1 test, 0 failed\n");
}

#[test]
fn the_plugin_in_rust_is_built_and_tested() {
    is_built_and_tested("plugin", "discovery", "rust", "2 tests, 0 failed\n");
}

#[test]
fn the_plugin_in_assemblyscript_is_built_and_tested() {
    is_built_and_tested(
        "plugin",
        "discovery",
        "assemblyscript",
        "2 tests, 0 failed\n",
    );
}

#[test]
fn every_reason_against_an_address_is_told() {
    let heading = "\nAn address that an extension adds is not in the sitemap";
    let told = column_of(EXTENSIONS, heading, 0)
        .into_iter()
        .flat_map(codes);
    assert!(told.eq(NotAdded::ALL.iter().map(|one| one.as_str())));
}
