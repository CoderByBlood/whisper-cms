//! Where a theme can show menus: what owners are told of it, and what a change of the theme means for the menus
//! of a site (specs/034-navigation-menus US4).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use serde_json::{Value, json};
use testkit::packages::Package;

use crate::child::{CHILD, child, show, validated};
use crate::default_theme::{DEFAULT, test_site};
use crate::extension_load;
use crate::extensions::{Shop, acme, publishers};
use crate::menu_pages::{change, links, serve, site_with};
use crate::process::text;
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};

/// A menu in each location that these tests know.
const MENUS: &str = "
[menus]
main = [{ item = \"pages/about\", below = [{ item = \"pages/team\" }] }, { listing = \"recipes\" }]
end = [{ address = \"https://example.org/\", label = \"Elsewhere\" }]

[menu_locations]
primary = \"main\"
footer = \"end\"
side = \"main\"
";

/// A theme without code of its own to speak of, with `more` in its manifest and the page `shown`.
pub fn plain(more: &str, shown: &str) -> Package {
    let module = testkit::packages::modules::answering(&[], &[&crate::themes::everything("page")]);
    crate::themes::theme(&["GET fallback"], &module)
        .manifest_with("host_interface = \"^0.3\"", "host_interface = \"^0.3.12\"")
        .with("templates/page.html", shown.as_bytes())
        .stating(more)
        .signed(&acme())
        .unwrap()
}

/// `[templates.locations]` with each of `all`: a name and what it is for.
fn locations(all: &[(&str, &str)]) -> String {
    let all = all
        .iter()
        .map(|(name, text)| format!("\n[templates.locations.{name}]\ndescription = \"{text}\"\n"));
    all.collect()
}

/// The lines of a report in words on `all`.
fn lines(all: &[(&str, &str)]) -> String {
    let width = all.iter().map(|(name, _)| name.len()).max().unwrap();
    let all = all
        .iter()
        .map(|(name, text)| format!("  {name:<width$}  {text}\n"));
    format!("menu locations\n{}", all.collect::<String>())
}

/// The same in JSON.
fn listed(all: &[(&str, &str)]) -> Value {
    all.iter()
        .map(|(name, text)| json!({"name": name, "description": text}))
        .collect()
}

/// Has `site` show `package`, which is of `acme`, under `id`.
pub fn show_through(site: &Site, id: &str, package: &Package) {
    extension_load::commit(site, id, package);
    let trusted = publishers(&[("acme", &acme())]);
    site.commit("main", &[("policy/acme.toml", trusted.as_bytes())]);
    change(site, |settings| settings.replace(DEFAULT, id));
}

const BOTH: [(&str, &str); 2] = [("above", "Over every page"), ("side", "Beside a post")];

#[test]
fn the_reports_on_a_package_list_its_locations() {
    let shop = Shop::new();
    shop.trust(&publishers(&[("acme", &acme())]));
    let folder = shop.offer("some", &plain(&locations(&BOTH), "x"));
    let site = ["--site", "site/repository"];
    for (command, more) in [("validate", &[][..]), ("install", &site[..])] {
        let args = [&[command, &folder], more].concat();
        let (output, _) = shop.run(&args, 0);
        assert!(output.contains(&lines(&BOTH)), "{command}: {output}");
        let report = shop.report(&args, 0);
        assert_eq!(report["extension"]["locations"], listed(&BOTH), "{command}");
    }
    let folder = shop.offer("none", &plain("", "x"));
    let (output, _) = shop.run(&["validate", &folder], 0);
    assert!(!output.contains("menu locations"), "{output}");
    let report = shop.report(&["validate", &folder], 0);
    assert_eq!(report["extension"]["locations"], json!([]));
}

#[test]
fn theme_add_says_where_the_default_theme_can_show_menus() {
    let shop = Shop::new();
    let args = ["theme", "add"];
    let output = shop.whisper(&args, &[]);
    assert_status(&output, 0);
    let output = text(&output.stdout);
    assert!(output.contains("\nmenu locations\n  footer   "), "{output}");
    let again = shop.whisper(&["theme", "add", "--format", "json"], &[]);
    let report: Value = serde_json::from_slice(&again.stdout).unwrap();
    let all = report["locations"].as_array().unwrap();
    let names: Vec<_> = all
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["footer", "primary"]);
}

/// Those of the parent included, as the child describes them.
#[test]
fn the_start_lists_the_locations_of_the_theme_that_shows_the_site() {
    let site = site_with(&test_site(), MENUS);
    let own = child(&locations(&[
        ("footer", "Below all"),
        ("side", "Beside a post"),
    ]))
    .manifest_with("^0.3.10", "^0.3.11");
    show(&site, own);
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    let all = server.report["theme"]["locations"].as_array().unwrap();
    let told = |at: usize, field: &str| all[at][field].as_str().unwrap();
    let names: Vec<_> = (0..all.len()).map(|at| told(at, "name")).collect();
    assert_eq!(names, ["footer", "primary", "side"]);
    assert_eq!(told(0, "description"), "Below all");
    drop(server);
    change(&site, |settings| {
        settings.replace(&format!("theme = \"{CHILD}\"\n"), "")
    });
    let server = serve(&site);
    follows_the_schema(&server.report);
    assert_eq!(server.report["theme"]["locations"], json!([]));
}

/// SC-009, FR-022.
#[test]
fn another_theme_shows_what_it_has_a_place_for_and_the_way_back_changes_nothing() {
    let site = site_with(&test_site(), MENUS);
    let settings = fs::read(site.origin.join("site.toml")).unwrap();
    let pages = ["/", "/about/team/", "/recipes/", "/nothing/"];
    let seen = |site: &Site| {
        let server = serve(site);
        pages.map(|page| server.get(page).body)
    };
    let before = seen(&site);

    let shown =
        "{% for one in menus.side.entries %}{{ one.label }};{% endfor %}{{ menus.primary }}";
    let other = plain(&locations(&[("side", "Beside a post")]), shown);
    show_through(&site, "acme/plain", &other);
    let server = serve(&site);
    assert_eq!(
        server.get("/about/").text(),
        "About;Recipes;",
        "{}",
        server.log()
    );
    drop(server);
    let (words, _) = validated(&site, 0);
    assert_eq!(words.matches("location-not-in-theme").count(), 2, "{words}");

    change(&site, |settings| settings.replace("acme/plain", DEFAULT));
    assert_eq!(fs::read(site.origin.join("site.toml")).unwrap(), settings);
    assert_eq!(before, seen(&site));

    // A theme that declares none shows the bytes that it shows on a site without menus.
    let deaf = plain("", "{{ site.title }}{% if menus %}menus{% endif %}");
    let bare = site_with(&test_site(), "\n# No menus.\n");
    let shown = [&site, &bare].map(|site| {
        show_through(site, "acme/plain", &deaf);
        seen(site)
    });
    assert_eq!(shown[0], shown[1]);
    assert_eq!(shown[0][0], b"Sea &amp; Salt");
}

/// FR-026.
#[test]
fn a_child_of_the_default_theme_replaces_the_part_that_shows_a_menu() {
    let (above, below) = (
        "<p>{{ menus.primary.entries | length }} above</p>",
        "<p>{{ menus.footer.entries | length }} below</p>",
    );
    for (part, own, gone, kept, count) in [
        ("menu", above, "menu", "foot", "<p>2 above</p>"),
        ("footer-menu", below, "foot", "menu", "<p>1 below</p>"),
    ] {
        let site = site_with(&test_site(), MENUS);
        let own = child("").with(&format!("templates/parts/{part}.html"), own.as_bytes());
        show(&site, own);
        let page = Serving::start(&site, &[]).get("/about/team/").text();
        assert!(page.contains(count), "{page}");
        assert_eq!(links(&page, gone), None);
        assert!(links(&page, kept).is_some(), "{page}");
    }
}
