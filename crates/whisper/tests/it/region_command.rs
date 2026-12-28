//! Process tests of `whisper region show` (specs/035-theme-regions-widgets contracts/whisper-cli.md; US6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::process::Output;

use serde_json::{Value, json};

use crate::child::{child, show as show_child};
use crate::default_theme::DEFAULT;
use crate::indexed::present_folder;
use crate::menu_pages::change;
use crate::process::text;
use crate::region_plugins::{doing, site};
use crate::site_repository::{Site, assert_status};
use crate::type_list::conforms;

const REGIONS: &str = "
[menus]
links = [{ item = \"pages/about\" }]
none = [{ item = \"pages/draft\" }]

[regions]
sidebar = [
  { widget = \"search\" },
  { widget = \"recent-posts\", count = 2 },
  { widget = \"tag-cloud\", taxonomy = \"places\" },
  { widget = \"acme/shop:offers\", title = \"Offers\" },
  { widget = \"acme/mute:offers\" },
  { widget = \"acme/gone:offers\" },
  { widget = \"recent-posts\", type = \"events\", title = \"\" },
]
footer = [
  { widget = \"html\", html = \"<p>We sail.</p>\" },
  { widget = \"html\", html = \"<script>a()</script>\", title = \"Bad\" },
  { widget = \"menu\", menu = \"links\", title = \"Links\" },
  { widget = \"menu\", menu = \"none\" },
  { widget = \"categories\" },
  { widget = \"archives\", by = \"year\" },
]
[taxonomies.places]
name = \"Places\"
kinds = [\"posts\"]
[types.events]
name = \"Events\"
";

/// A site with [`REGIONS`], pulled and indexed.
fn indexed() -> Site {
    let plugins = [
        ("acme/shop", doing("acme/shop", "gives")),
        ("acme/mute", doing("acme/mute", "gives")),
    ];
    let site = site(REGIONS, &plugins, &["acme/shop"]);
    let event =
        "---\ntitle: Race\nauthor: ana\nstatus: scheduled\ndate: 2999-01-01T08:00:00Z\n---\nRun.\n";
    let draft = "---\ntitle: Plans\nauthor: ana\nstatus: draft\n---\nText.\n";
    let files = [
        ("content/events/race.md", event.as_bytes()),
        ("content/pages/draft.md", draft.as_bytes()),
    ];
    site.commit("main", &files);
    index(&site);
    site
}

fn index(site: &Site) {
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
}

fn show(site: &Site, args: &[&str]) -> Output {
    site.whisper(&[&["region", "show"], args].concat(), &[], None)
}

/// The words of a listing of `site`.
fn words(site: &Site, args: &[&str]) -> String {
    let output = show(site, args);
    assert_status(&output, 0);
    text(&output.stdout)
}

/// The JSON listing of `site`, which is as its schema says.
fn listing(site: &Site, args: &[&str]) -> Value {
    let output = show(site, &[args, &["--format", "json"]].concat());
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema = include_str!("../../../../docs/schemas/region-show.schema.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    conforms(&schema, &schema, &report, "$");
    report
}

#[test]
fn every_region_is_shown_with_what_is_left_out_and_why() {
    let site = indexed();
    let expected = "moment: 2026-12-27T09:00:00+00:00 [UTC]

sidebar
  search             Search
  recent-posts       Recent posts: 2 items
  - tag-cloud        Places: left out, there is nothing to list yet
  acme/shop:offers   Offers: given for each page
  - acme/mute:offers left out, the site does not let its plugin propose anything
  - acme/gone:offers left out, what it names is not there
  - recent-posts     (no title): left out, there is nothing to list yet

footer (not in the theme)
  html       (no title)
  - html     Bad: left out, its HTML is not permitted
  menu       Links: 1 link
  - menu     (no title): left out, the menu shows nothing
  categories Categories: 2 terms
  archives   Archives: 1 period
";
    assert_eq!(words(&site, &["--at", "2026-12-27T09:00:00Z"]), expected);
    // Later there is something to list, and one region can be asked for.
    let later = words(&site, &["sidebar", "--at", "2999-01-01T08:00:00Z"]);
    assert!(
        later.contains("  recent-posts       (no title): 1 item\n"),
        "{later}"
    );
    assert!(!later.contains("footer"), "{later}");
}

#[test]
fn the_json_has_the_same() {
    let site = indexed();
    let report = listing(&site, &["--at", "2026-12-27"]);
    assert_eq!(report["moment"], "2026-12-27T00:00:00Z");
    let [sidebar, footer] = [&report["regions"][0], &report["regions"][1]];
    assert_eq!([&sidebar["name"], &footer["name"]], ["sidebar", "footer"]);
    assert_eq!(
        [&sidebar["there"], &footer["there"]],
        [&json!(true), &json!(false)]
    );
    let widget = |widget: &str, title: Value, links: Value, each_page: bool, left_out: Value| {
        json!({
            "widget": widget, "title": title, "links": links, "each_page": each_page, "left_out": left_out,
        })
    };
    let null = Value::Null;
    let expected = [
        widget("search", json!("Search"), null.clone(), false, null.clone()),
        widget(
            "recent-posts",
            json!("Recent posts"),
            json!(2),
            false,
            null.clone(),
        ),
        widget(
            "tag-cloud",
            json!("Places"),
            null.clone(),
            false,
            json!("nothing-to-list"),
        ),
        widget(
            "acme/shop:offers",
            json!("Offers"),
            null.clone(),
            true,
            null.clone(),
        ),
        widget(
            "acme/mute:offers",
            null.clone(),
            null.clone(),
            false,
            json!("not-granted"),
        ),
        widget(
            "acme/gone:offers",
            null.clone(),
            null.clone(),
            false,
            json!("missing"),
        ),
        widget(
            "recent-posts",
            null.clone(),
            null,
            false,
            json!("nothing-to-list"),
        ),
    ];
    assert_eq!(sidebar["widgets"], json!(expected));
}

/// The theme decides what there is: one that refuses, one that has problems, and none at all.
#[test]
fn what_is_shown_depends_on_the_theme() {
    let site = indexed();
    let needs = "host_interface = \"^0.3.12\"";
    let more = "[accepts]\nwidgets = false\n[templates.regions.aside]\ndescription = \"More\"\n";
    let theme = child(more).manifest_with("host_interface = \"^0.3.10\"", needs);
    show_child(&site, theme);
    index(&site);
    let refusing = words(&site, &[]);
    let told = "  - acme/shop:offers Offers: left out, the theme refuses widgets of plugins\n";
    assert!(refusing.contains(told), "{refusing}");
    assert!(refusing.contains("\naside\n  (no widgets)\n"), "{refusing}");

    let old = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let theme = old
        .lines()
        .find(|line| line.starts_with("theme = "))
        .unwrap();
    change(&site, |settings| {
        settings.replace(theme, "theme = \"acme/gone\"")
    });
    index(&site);
    assert_eq!(listing(&site, &[])["regions"][0]["there"], Value::Null);
    assert!(words(&site, &[]).contains("\nfooter\n"));

    change(&site, |settings| {
        settings.replace("theme = \"acme/gone\"\n", "")
    });
    index(&site);
    let built_in = words(&site, &[]);
    assert!(
        built_in.contains("\nsidebar (not on the built-in pages)\n"),
        "{built_in}"
    );
    let (_, only) = REGIONS.split_once("[regions]").unwrap();
    let (only, _) = only.split_once("[taxonomies").unwrap();
    change(&site, |settings| {
        settings.replace(&format!("[regions]{only}"), "")
    });
    index(&site);
    let none = words(&site, &[]);
    assert!(
        none.ends_with("\nthe site and its theme have no regions\n"),
        "{none}"
    );
}

#[test]
fn every_refusal_has_its_status() {
    let site = indexed();
    assert!(
        fs::read_to_string(site.origin.join("site.toml"))
            .unwrap()
            .contains(DEFAULT)
    );
    let refused = |args: &[&str], status: i32, reason: &str| {
        let output = show(&site, &[args, &["--format", "json"]].concat());
        assert_status(&output, status);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["outcome"], "refused");
        assert_eq!(report["reason"], reason);
        report["message"].as_str().unwrap().to_owned()
    };
    let message = refused(&["sidbar"], 1, "unknown-region");
    assert!(message.contains("did you mean `sidebar`?"), "{message}");
    refused(&["x"], 1, "unknown-region");
    assert_status(&show(&site, &["--at", "soon"]), 2);
    fs::remove_file(present_folder(&site).join("meta.json")).unwrap();
    refused(&[], 65, "no_index");
}
