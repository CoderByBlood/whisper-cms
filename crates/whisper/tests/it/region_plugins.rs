//! Widgets of plugins beside those of the core (specs/035-theme-regions-widgets US5, SC-009).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use serde_json::{Value, json};
use testkit::packages::Package;

use crate::accessibility::{Element, elements};
use crate::child::{CHILD, child, show};
use crate::default_theme::{DEFAULT, test_site};
use crate::extension_load::commit;
use crate::extensions::{Shop, acme, publishers};
use crate::menu_pages::{change, serve, site_with};
use crate::proposals::{RequestReceived, ResponseAnswering, ending};
use crate::region_pages::sidebar;
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};

/// Each core widget once, and those of two plugins before, among, and after them.
const PLACED: &str = "
[menus]
links = [{ item = \"pages/about\" }]

[regions]
sidebar = [
  { widget = \"acme/a:offers\" },
  { widget = \"recent-posts\" },
  { widget = \"categories\" },
  { widget = \"acme/b:offers\", title = \"Mine\" },
  { widget = \"tag-cloud\" },
  { widget = \"search\" },
  { widget = \"archives\" },
  { widget = \"menu\", menu = \"links\", title = \"Links\" },
  { widget = \"html\", title = \"About us\", html = \"<p>We sail.</p>\" },
  { widget = \"acme/a:offers\", title = \"\" },
]
";
const CORE: [&str; 7] = [
    "Recent posts",
    "Categories",
    "Tags",
    "Search",
    "Archives",
    "Links",
    "About us",
];

/// What each of two plugins does.
const DOES: [&str; 5] = ["gives", "is refused", "fails", "is missing", "has no right"];

fn widget(name: &str, title: &str, html: &str, when: &str) -> String {
    json!({"widget": name, "title": title, "html": html, "when": serde_json::from_str::<Value>(when).unwrap()})
        .to_string()
}

/// The package `id` that offers `offers` and `note`, gives `all`, and then does what `end` says.
fn offering(id: &str, all: &[&str], end: &str) -> Package {
    let all: Vec<_> = all.iter().map(|one| (RequestReceived, *one)).collect();
    let more = "\n[widgets.note]\ndescription = \"A note\"\n\n[widgets.offers]\ndescription = \"The offers\"\n";
    ending(id, &all, end)
        .manifest_with("host_interface = \"^0.3\"", "host_interface = \"^0.3.12\"")
        .stating(more)
        .signed(&acme())
        .unwrap()
}

/// The plugin `id` that gives its offers, and does what `does` says.
pub fn doing(id: &str, does: &str) -> Package {
    let html = if does == "is refused" {
        "<p id=\"a\">Rope</p>".to_owned()
    } else {
        format!("<p>Rope of {id}</p>")
    };
    let end = if does == "fails" { "unreachable" } else { "" };
    offering(id, &[&widget("offers", id, &html, "{}")], end)
}

/// The test site with `more` in its settings, and `plugins`, of which those named in `granted` may propose.
pub fn site(more: &str, plugins: &[(&str, Package)], granted: &[&str]) -> Site {
    let site = site_with(&test_site(), more);
    let grants = plugins.iter().map(|(id, _)| {
        let propose = if granted.contains(id) {
            ", \"propose-responses\""
        } else {
            ""
        };
        format!("\n[grants.\"{id}\"]\ncapabilities = [\"observe-requests\"{propose}]\n")
    });
    let grants: String = grants.collect();
    let grants = format!("schema = 1\nkind = \"grants\"\n{grants}");
    let trusted = publishers(&[("acme", &acme())]);
    for (id, package) in plugins {
        commit(&site, id, package);
    }
    if plugins.is_empty() {
        return site;
    }
    let files = [
        ("policy/acme.toml", trusted.as_bytes()),
        ("policy/acme-grants.toml", grants.as_bytes()),
    ];
    site.commit("main", &files);
    site
}

fn development(site: &Site) -> Serving {
    assert_status(&site.pull(&[]), 0);
    Serving::start(site, &["--development"])
}

/// The titles of the widgets in the sidebar of `address`, each after the plugin whose HTML is above it, and what
/// a developer is told of the proposals.
fn shown(server: &Serving, address: &str) -> (Vec<String>, String) {
    let reply = server.get(address);
    let told = reply.header("x-whisper-proposals").unwrap_or_default();
    let page = reply.text();
    let found = elements(&format!("<aside>{}</aside>", sidebar(&page).unwrap()));
    let of_plugins = |one: &&Element| {
        one.name == "h3" || (one.name == "p" && one.read().starts_with("Rope of "))
    };
    let shown = found.iter().filter(of_plugins).map(Element::read);
    (shown.collect(), told.to_owned())
}

/// SC-009 for the first plugin that does what `first` says, with each that the second can do.
fn combined(first: &str) {
    for second in DOES {
        let both = [("acme/a", first), ("acme/b", second)];
        let there = both.into_iter().filter(|(_, does)| *does != "is missing");
        let plugins: Vec<_> = there.map(|(id, does)| (id, doing(id, does))).collect();
        let may = both.into_iter().filter(|(_, does)| *does != "has no right");
        let may: Vec<_> = may.map(|(id, _)| id).collect();
        let site = site(PLACED, &plugins, &may);
        let server = development(&site);
        let html = |id: &str| format!("Rope of {id}");
        let own = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
        let (mut start, mut middle, mut end) = (Vec::new(), Vec::new(), Vec::new());
        if first == "gives" {
            start = vec!["acme/a".to_owned(), html("acme/a")];
            end = vec![html("acme/a")];
        }
        if second == "gives" {
            middle = vec!["Mine".to_owned(), html("acme/b")];
        }
        let expected = [start, own(&CORE[..2]), middle, own(&CORE[2..]), end].concat();
        for address in ["/", "/category/boats/", "/nothing/", "/search/?q=one"] {
            let (shown, told) = shown(&server, address);
            assert_eq!(shown, expected, "{first}, {second}: {address}");
            for (id, does) in both {
                let applied = told.contains(&format!("{id} widget offers applied"));
                assert_eq!(applied, does == "gives", "{first}, {second}: {told}");
                let refused = told.contains(&format!("{id} refused:markup"));
                assert_eq!(refused, does == "is refused", "{first}, {second}: {told}");
            }
        }
    }
}

#[test]
fn beside_a_plugin_that_gives_every_widget_stays() {
    combined("gives");
}

#[test]
fn beside_a_plugin_that_is_refused_every_widget_stays() {
    combined("is refused");
}

#[test]
fn beside_a_plugin_that_fails_every_widget_stays() {
    combined("fails");
}

#[test]
fn beside_a_plugin_that_is_missing_every_widget_stays() {
    combined("is missing");
}

#[test]
fn beside_a_plugin_without_the_right_every_widget_stays() {
    combined("has no right");
}

/// FR-030, FR-032: the owner's title goes first, empty HTML leaves nothing behind, and a widget without a place is
/// told to a developer alone.
#[test]
fn what_is_shown_is_what_the_plugin_gives_for_the_page() {
    let all = [
        widget(
            "offers",
            "Home",
            "<p>Rope of home</p>",
            r#"{"kinds":["home"]}"#,
        ),
        widget(
            "offers",
            "Below",
            "<p>Rope of about</p>",
            r#"{"path":"/about/"}"#,
        ),
        widget("offers", "Late", "<p>Rope of all</p>", "{}"),
        widget("note", "Note", "<p>Rope of note</p>", "{}"),
    ];
    let all = all.each_ref().map(String::as_str);
    let empty = widget("offers", "Empty", " \n", "{}");
    let plugins = [
        ("acme/a", offering("acme/a", &all, "")),
        ("acme/b", offering("acme/b", &[&empty], "")),
    ];
    let more = "\n[regions]\nsidebar = [{ widget = \"acme/b:offers\", title = \"Never\" }, { widget = \"acme/a:offers\" }]\n";
    let site = site(more, &plugins, &["acme/a", "acme/b"]);
    let server = development(&site);
    let of = |address| shown(&server, address).0;
    assert_eq!(of("/"), ["Home", "Rope of home"]);
    assert_eq!(of("/about/team/"), ["Below", "Rope of about"]);
    assert_eq!(of("/recipes/"), ["Late", "Rope of all"]);
    let (_, told) = shown(&server, "/about/");
    assert_eq!(
        told,
        "acme/a widget offers not-here, acme/a widget offers applied, acme/a widget offers conflict, \
         acme/a widget note no-place, acme/b widget offers applied"
    );
}

/// What the owner lets content have, widgets may have too, and at the end of the answer it is too late.
#[test]
fn a_widget_may_have_what_content_of_the_site_may_have() {
    let map = widget(
        "offers",
        "Map",
        "<iframe src=\"https://maps.example/\"></iframe>",
        "{}",
    );
    let late = widget("offers", "Late", "<p>Rope of late</p>", "{}");
    let both = [
        (RequestReceived, map.as_str()),
        (ResponseAnswering, late.as_str()),
    ];
    let package = ending("acme/a", &both, "")
        .manifest_with("host_interface = \"^0.3\"", "host_interface = \"^0.3.12\"")
        .stating("\n[widgets.offers]\ndescription = \"A map\"\n")
        .signed(&acme())
        .unwrap();
    let more = "\n[regions]\nsidebar = [{ widget = \"acme/a:offers\" }]\n";
    let site = site(more, &[("acme/a", package)], &["acme/a"]);
    let refused = development(&site).get("/about/");
    let told = refused.header("x-whisper-proposals").unwrap_or_default();
    assert_eq!(told, "acme/a refused:markup, acme/a refused:too-late");
    assert_eq!(sidebar(&refused.text()), None);
    change(&site, |settings| {
        format!("{settings}\n[html.elements]\niframe = [\"src\"]\n")
    });
    let page = development(&site).get("/about/").text();
    let inner = sidebar(&page).unwrap();
    assert!(
        inner.contains("<iframe src=\"https://maps.example/\"></iframe>"),
        "{inner}"
    );
}

/// FR-031: a child says otherwise than the theme that it is of.
#[test]
fn a_theme_that_refuses_widgets_shows_those_of_the_core_alone() {
    let site = site(PLACED, &[("acme/a", doing("acme/a", "gives"))], &["acme/a"]);
    let needs = "host_interface = \"^0.3.12\"";
    let theme =
        child("[accepts]\nwidgets = false\n").manifest_with("host_interface = \"^0.3.10\"", needs);
    show(&site, theme);
    let server = development(&site);
    assert_eq!(server.report["theme"]["id"], CHILD);
    let (shown, told) = shown(&server, "/");
    assert_eq!(shown, CORE);
    assert_eq!(told, "acme/a widget offers discarded");
}

/// The built-in pages show no widgets, and those of plugins neither.
#[test]
fn a_built_in_page_has_no_widgets_of_plugins() {
    let site = site(PLACED, &[("acme/a", doing("acme/a", "gives"))], &["acme/a"]);
    change(&site, |settings| {
        settings.replace(&format!("theme = \"{DEFAULT}\"\n"), "")
    });
    let server = serve(&site);
    assert_eq!(server.report["theme"]["state"], "none");
    let page = server.get("/2026/12/17/first/").text();
    assert!(!page.contains("Rope of"), "{page}");
}

/// FR-029: owners find what to write in the reports on a package, and when the server starts.
#[test]
fn the_reports_list_the_widgets_of_a_plugin() {
    let shop = Shop::new();
    shop.trust(&publishers(&[("acme", &acme())]));
    let folder = shop.offer("some", &doing("acme/a", "gives"));
    let lines = "\nwidgets of plugins\n  acme/a:note    A note\n  acme/a:offers  The offers\n";
    let listed = json!([
        {"name": "note", "description": "A note"},
        {"name": "offers", "description": "The offers"},
    ]);
    let site_of = ["--site", "site/repository"];
    for (command, more) in [("validate", &[][..]), ("install", &site_of[..])] {
        let args = [&[command, &folder], more].concat();
        let (output, _) = shop.run(&args, 0);
        assert!(output.contains(lines), "{command}: {output}");
        let report = shop.report(&args, 0);
        assert_eq!(report["extension"]["widgets"], listed, "{command}");
    }
    let site = site(PLACED, &[("acme/a", doing("acme/a", "gives"))], &["acme/a"]);
    let server = serve(&site);
    follows_the_schema(&server.report);
    let loaded = server.report["extensions"]["loaded"].as_array().unwrap();
    let plugin = loaded.iter().find(|one| one["id"] == "acme/a").unwrap();
    assert_eq!(plugin["widgets"], listed);
}
