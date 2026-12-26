//! Regions of themes: what owners are told of them, a theme's own way to show widgets, and what a change of the
//! theme means for them (specs/035-theme-regions-widgets US4).

use std::fs;

use serde_json::{Value, json};

use crate::child::{CHILD, child, show, validated};
use crate::default_theme::{DEFAULT, test_site};
use crate::extensions::{Shop, acme, publishers};
use crate::menu_locations::{plain, show_through};
use crate::menu_pages::{change, serve, site_with};
use crate::region_pages::{EACH, sidebar};
use crate::serve::follows_the_schema;
use crate::site_repository::{Site, assert_status};

const BOTH: [(&str, &str); 2] = [("below", "Below a post"), ("sidebar", "Beside a post")];

/// `[templates.regions]` with each of `all`: a name and what it is for.
fn regions(all: &[(&str, &str)]) -> String {
    let all = all
        .iter()
        .map(|(name, text)| format!("\n[templates.regions.{name}]\ndescription = \"{text}\"\n"));
    all.collect()
}

/// The same in a report in JSON.
fn listed(all: &[(&str, &str)]) -> Value {
    all.iter()
        .map(|(name, text)| json!({"name": name, "description": text}))
        .collect()
}

/// The lines of contracts/host-interface.md that show every widget.
const FOUR: &str = "{% for widget in regions.sidebar.widgets %}
<section>{% if widget.title %}<h2>{{ widget.title }}</h2>{% endif %}
{{ widget.html }}</section>
{% endfor %}
";

#[test]
fn the_reports_on_a_package_list_its_regions() {
    let shop = Shop::new();
    shop.trust(&publishers(&[("acme", &acme())]));
    let folder = shop.offer("some", &plain(&regions(&BOTH), "x"));
    let lines = "\nregions for widgets\n  below    Below a post\n  sidebar  Beside a post\n";
    let site = ["--site", "site/repository"];
    for (command, more) in [("validate", &[][..]), ("install", &site[..])] {
        let args = [&[command, &folder], more].concat();
        let (output, _) = shop.run(&args, 0);
        assert!(output.contains(lines), "{command}: {output}");
        let report = shop.report(&args, 0);
        assert_eq!(report["extension"]["regions"], listed(&BOTH), "{command}");
    }
    let folder = shop.offer("none", &plain("", "x"));
    let (output, _) = shop.run(&["validate", &folder], 0);
    assert!(!output.contains("regions for widgets"), "{output}");
    let report = shop.report(&["validate", &folder], 0);
    assert_eq!(report["extension"]["regions"], json!([]));
}

#[test]
fn theme_add_says_where_the_default_theme_can_show_widgets() {
    let shop = Shop::new();
    let output = shop.whisper(&["theme", "add", "--format", "json"], &[]);
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let text = "Beside the content, and after it on a narrow screen";
    assert_eq!(report["regions"], listed(&[("sidebar", text)]));
}

/// Those of the parent included, as the child describes them (FR-018, FR-023).
#[test]
fn the_start_lists_the_regions_of_the_theme_that_shows_the_site() {
    let site = site_with(&test_site(), EACH);
    let own = child(&regions(&BOTH)).manifest_with("^0.3.10", "^0.3.12");
    show(&site, own);
    let server = serve(&site);
    follows_the_schema(&server.report);
    assert_eq!(server.report["theme"]["regions"], listed(&BOTH));
    let page = server.get("/about/").text();
    assert!(sidebar(&page).is_some(), "{page}");
    drop(server);
    change(&site, |settings| {
        settings.replace(&format!("theme = \"{CHILD}\"\n"), "")
    });
    let server = serve(&site);
    follows_the_schema(&server.report);
    assert_eq!(server.report["theme"]["regions"], json!([]));
}

/// SC-008, FR-017, FR-020: a theme with the four lines shows every kind of widget, and the way back changes nothing.
#[test]
fn another_theme_shows_every_widget_and_the_way_back_changes_nothing() {
    let site = site_with(&test_site(), EACH);
    let settings = fs::read(site.origin.join("site.toml")).unwrap();
    let pages = ["/", "/about/team/", "/tag/rope-1/", "/nothing/"];
    let seen = |site: &Site| {
        let server = serve(site);
        pages.map(|page| server.get(page).body)
    };
    let before = seen(&site);
    let other = plain(&regions(&[("sidebar", "Beside a post")]), FOUR);
    show_through(&site, "acme/plain", &other);
    let server = serve(&site);
    let page = server.get("/tag/rope-1/").text();
    drop(server);
    let titles = page.split("<h2>").skip(1);
    let titles: Vec<_> = titles
        .map(|rest| rest.split_once("</h2>").unwrap().0)
        .collect();
    let all = [
        "Recent posts",
        "Categories",
        "Tags",
        "Search",
        "Archives",
        "Links",
        "About us",
    ];
    assert_eq!(titles, all);
    for part in [
        "<time datetime=\"2026-12-19T00:00:00Z\">2026-12-19</time>",
        "<a href=\"/category/boats/sails/\"><bdi>Sails</bdi></a> (1)",
        "<a href=\"/tag/rope-1/\" aria-current=\"page\"><bdi>rope-1</bdi></a>",
        "<form action=\"/search/\">",
        "<a href=\"/2026/12/\"><bdi>2026-12</bdi></a>",
        "<a href=\"/about/team/\"><bdi>Team</bdi></a>",
        "<p>We <a href=\"/about/\">sail</a>.</p>",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    change(&site, |settings| settings.replace("acme/plain", DEFAULT));
    assert_eq!(fs::read(site.origin.join("site.toml")).unwrap(), settings);
    assert_eq!(before, seen(&site));
}

/// FR-027.
#[test]
fn a_child_of_the_default_theme_changes_the_form_of_one_kind() {
    let site = site_with(&test_site(), EACH);
    let before = serve(&site).get("/about/").text();
    let own = "<p class=\"mine\">{% for one in widget.terms %}{{ one.name }}, {{ one.count }}; {% endfor %}</p>";
    let own = child("").with("templates/parts/widgets/tag-cloud.html", own.as_bytes());
    show(&site, own);
    let after = serve(&site).get("/about/").text();
    let mine = "<p class=\"mine\">rope-1, 1; rope-10, 1; rope-100, 1; </p>";
    assert!(after.contains(mine), "{after}");
    let parts = |page: &str| -> Vec<String> {
        let shown = sidebar(page).unwrap();
        shown.split("<section>").map(str::to_owned).collect()
    };
    let (before, after) = (parts(&before), parts(&after));
    let changed = before.iter().zip(&after).enumerate();
    let changed: Vec<_> = changed
        .filter(|(_, (one, other))| one != other)
        .map(|(at, _)| at)
        .collect();
    assert_eq!((before.len(), after.len(), changed), (8, 8, vec![3]));
    let (words, _) = validated(&site, 0);
    assert!(!words.contains("region"), "{words}");
}
