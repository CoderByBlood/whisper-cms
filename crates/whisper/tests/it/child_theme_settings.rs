//! The settings of a parent, with other defaults of its child (specs/033-child-themes US4).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fs;

use serde_json::Value;
use testkit::packages::Package;

use crate::child::CHILD;
use crate::extension_load::commit;
use crate::extensions::{Shop, acme};
use crate::process::text;
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::settings_theme::{site, theme};
use crate::site_repository::{Site, assert_status};
use crate::themes::THEME;

/// What the child has instead of the defaults of its parent.
const DEFAULTS: &str = "[defaults]\naccent = \"#c00\"\ncolumns = 4\nopens = 2026-03-28T08:00:00Z\n";

/// Has `site` show the theme `to` and not `from`.
fn choose(site: &Site, [from, to]: [&str; 2]) {
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let named = settings.replace(from, to);
    assert_ne!(named, settings);
    site.commit("main", &[("site.toml", named.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
}

/// The front page of `site`, and where each setting of the parent has its value from.
fn shown(site: &Site) -> (String, Vec<(String, String)>) {
    let server = Serving::start(site, &[]);
    follows_the_schema(&server.report);
    let page = server.get("/");
    assert_eq!(page.status, 200, "{}", server.log());
    let word = |value: &Value| value.as_str().unwrap().to_owned();
    let settings = server.report["extensions"]["settings"].as_array().unwrap();
    let own = settings.iter().filter(|one| one["extension"] == THEME);
    let own = own.map(|one| (word(&one["name"]), word(&one["sources"][0]["source"])));
    (page.text(), own.collect())
}

/// Scenarios 1 to 3 and FR-014: the site's values stay, and the child's count where it says nothing.
#[test]
fn values_stay_when_a_site_changes_between_a_parent_and_its_child() {
    let site = site("http://localhost:8080/", "Europe/Vienna", "columns = 2\n");
    let own = Package::child(CHILD, "0.1.0", (THEME, "^1")).stating(DEFAULTS);
    commit(&site, CHILD, &own.signed(&acme()).unwrap());
    assert_status(&site.pull(&[]), 0);
    let before = shown(&site);
    assert!(
        before
            .0
            .contains(":root { --accent: #0a84ff; --columns: 2 }")
    );

    choose(&site, [THEME, CHILD]);
    let (page, sources) = shown(&site);
    for wanted in [
        ":root { --accent: #cc0000; --columns: 2 }",
        "<i>2026-03-28 09:00 CET</i>",
        // The parent's code reads the same.
        "<u>2026-03-28T08:00:00Z</u>",
    ] {
        assert!(page.contains(wanted), "{wanted}: {page}");
    }
    let source = |name: &str| {
        let found = sources.iter().find(|(one, _)| one == name);
        found.map(|(_, source)| source.as_str())
    };
    let all = ["accent", "columns", "opens", "closes"].map(source);
    assert_eq!(all, ["child", "shared", "child", "none"].map(Some));

    choose(&site, [CHILD, THEME]);
    assert_eq!(shown(&site), before);
}

/// `whisper extension test` has the child's defaults too.
#[test]
fn a_test_of_a_child_has_its_defaults() {
    let shop = Shop::new();
    let parent = shop.offer("plain", &theme());
    let whisper = |args: &[&str]| assert_status(&shop.whisper(args, &[("PATH", "")]), 0);
    let new = ["extension", "new", "harbour", "--id", CHILD, "--parent"];
    whisper(&[&new[..], &[&parent]].concat());
    let project = shop.work().join("harbour");
    let manifest = project.join("extension.toml");
    let written = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, format!("{written}\n{DEFAULTS}")).unwrap();
    let test = "format = 1\nsite = \"site\"\n\n[[test]]\nname = \"values\"\nmoment = 2026-12-21T09:00:00Z\n\n\
                [[test.step]]\nget = \"/\"\nexpect = { page = [\"--accent: #cc0000; --columns: 4\"] }\n";
    fs::write(project.join("tests/pages.toml"), test).unwrap();
    let place = ["harbour", "--parent", &parent];
    let parts = shop.whisper(&[&["theme", "parts"], &place[..]].concat(), &[("PATH", "")]);
    assert_status(&parts, 0);
    let parts = text(&parts.stdout);
    for line in ["overridden setting accent\n", "inherited  setting logo\n"] {
        assert!(parts.contains(line), "{parts}");
    }
    whisper(&[&["extension", "build"], &place[..]].concat());
    whisper(&[&["extension", "test"], &place[..]].concat());
}
