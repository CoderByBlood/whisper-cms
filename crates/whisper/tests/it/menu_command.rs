//! Process tests of `whisper menu show` (specs/034-navigation-menus contracts/whisper-cli.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::process::Output;

use serde_json::{Value, json};

use crate::default_theme::test_site;
use crate::indexed::present_folder;
use crate::menu_pages::{change, site_with};
use crate::process::text;
use crate::site_repository::{Site, assert_status};
use crate::type_list::conforms;

const MENUS: &str = "
[menus]
main = [
  { front_page = true },
  { item = \"pages/about\", below = [{ item = \"pages/team\" }, { item = \"pages/later\" }] },
  { item = \"pages/draft\", below = [{ item = \"posts/first\", label = \"One\" }] },
  { item = \"pages/private\" },
  { item = \"pages/below\" },
  { item = \"pages/gone\" },
  { term = \"tags:hidden\" },
  { label = \"More\", below = [{ item = \"pages/draft\" }] },
]
spare = []

[menu_locations]
primary = \"main\"
footer = \"main\"
";

/// A site with [`MENUS`], pulled and indexed.
fn indexed() -> Site {
    let site = site_with(&test_site(), MENUS);
    let page = |title: &str, fields: &str| {
        format!("---\ntitle: {title}\nauthor: ana\nstatus: {fields}\n---\nText.\n")
    };
    let files = [
        (
            "pages/later",
            page(
                "Our history",
                "scheduled\ndate: 2999-01-01T08:00:00Z\nparent: about",
            ),
        ),
        ("pages/draft", page("Plans", "draft")),
        ("pages/private", page("Ours", "private")),
        ("pages/below", page("Below", "published\nparent: private")),
        ("posts/hidden", page("Hidden", "draft\ntags: [hidden]")),
    ];
    let files = files.map(|(path, text)| (format!("content/{path}.md"), text));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    site
}

fn show(site: &Site, args: &[&str]) -> Output {
    site.whisper(&[&["menu", "show"], args].concat(), &[], None)
}

/// The JSON listing of `site`, which is as its schema says.
fn listing(site: &Site, args: &[&str]) -> Value {
    let output = show(site, &[args, &["--format", "json"]].concat());
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema = include_str!("../../../../docs/schemas/menu-show.schema.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    conforms(&schema, &schema, &report, "$");
    report
}

#[test]
fn every_menu_is_shown_with_what_is_left_out_and_why() {
    let site = indexed();
    let output = show(&site, &["--at", "2026-12-27T09:00:00Z"]);
    assert_status(&output, 0);
    let expected = "moment: 2026-12-27T09:00:00+00:00 [UTC]

main (footer, primary)
  Sea & Salt       /
  About            /about/
    Team           /about/team/
    - Our history  pages/later: left out, its date has not come; visitors see it from 2999-01-01T08:00:00Z on
  - Plans          pages/draft: left out, it is a draft
    - One          /2026/12/17/first/: left out, the entry above it in the menu is left out
  - Ours           pages/private: left out, it is private
  - Below          pages/below: left out, what is above it is hidden
  - (no label)     pages/gone: left out, it is not there
  - hidden         tags:hidden: left out, there is nothing to list yet
  - More           left out, it leads nowhere, and nothing below it is shown
    - Plans        pages/draft: left out, it is a draft

spare (shown nowhere)
";
    assert_eq!(text(&output.stdout), expected);
    let later = show(&site, &["main", "--at", "2999-01-01T08:00:00Z"]);
    assert_status(&later, 0);
    let later = text(&later.stdout);
    assert!(
        later.contains("\n    Our history  /about/later/\n"),
        "{later}"
    );
    assert!(!later.contains("spare"), "{later}");
}

#[test]
fn the_json_has_the_same() {
    let site = indexed();
    let report = listing(&site, &["main", "--at", "2026-12-27"]);
    assert_eq!(report["moment"], "2026-12-27T00:00:00Z");
    let there = |name: &str| json!({ "name": name, "there": true });
    let menu = &report["menus"][0];
    assert_eq!(
        menu["locations"],
        json!([there("footer"), there("primary")])
    );
    let entries = menu["entries"].as_array().unwrap();
    let left_out = entries.iter().map(|entry| &entry["left_out"]["reason"]);
    let left_out: Vec<_> = left_out.map(|why| why.as_str().unwrap_or("-")).collect();
    assert_eq!(
        left_out,
        [
            "-",
            "-",
            "-",
            "scheduled",
            "draft",
            "below-left-out",
            "private",
            "parent-hidden",
            "missing",
            "unlisted",
            "empty-heading",
            "draft"
        ]
    );
    assert_eq!(
        entries[3],
        json!({
            "place": "[1].below[1]",
            "level": 2,
            "label": "Our history",
            "leads_to": "pages/later",
            "left_out": { "reason": "scheduled", "from": "2999-01-01T08:00:00Z" },
        })
    );
}

/// Without a theme the built-in pages show `primary`; with one that cannot be read, nobody knows.
#[test]
fn the_locations_are_those_of_what_shows_the_site() {
    let site = indexed();
    let again = || {
        assert_status(&site.pull(&[]), 0);
        assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    };
    let widget = "[{ widget = \"menu\", menu = \"spare\" }]";
    change(&site, |text| {
        format!("{text}\n[regions]\naside = {widget}\nsidebar = {widget}\n")
    });
    again();
    let shown = text(&show(&site, &["spare"]).stdout);
    let expected = "spare (widget in aside: not in the theme, widget in sidebar)\n";
    assert!(shown.contains(expected), "{shown}");
    let report = listing(&site, &["spare"]);
    let regions =
        json!([{ "name": "aside", "there": false }, { "name": "sidebar", "there": true }]);
    assert_eq!(report["menus"][0]["regions"], regions);
    change(&site, |text| text.replace("theme = \"", "# theme = \""));
    again();
    let shown = text(&show(&site, &["spare"]).stdout);
    assert!(
        shown.contains("widget in sidebar: not on the built-in pages"),
        "{shown}"
    );
    let shown = show(&site, &["main"]);
    let shown = text(&shown.stdout);
    let expected = "main (footer: not on the built-in pages, primary)\n";
    assert!(shown.contains(expected), "{shown}");
    change(&site, |text| {
        text.replace("# theme = \"", "theme = \"acme/")
    });
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let settings = settings.replace("acme/whispercms/default", "acme/gone");
    site.commit("main", &[("site.toml", settings.as_bytes())]);
    again();
    let report = listing(&site, &["main"]);
    let there = &report["menus"][0]["locations"][0]["there"];
    assert_eq!(*there, Value::Null);
    let shown = text(&show(&site, &["main"]).stdout);
    assert!(shown.contains("main (footer, primary)\n"), "{shown}");
}

#[test]
fn a_site_without_menus_says_so() {
    let site = site_with(&test_site(), "\n[menus]\n");
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let shown = text(&show(&site, &["--at", "2026-12-27"]).stdout);
    let expected = "moment: 2026-12-27T00:00:00+00:00 [UTC]\n\nthe site has no menus\n";
    assert_eq!(shown, expected);
    assert_eq!(listing(&site, &[])["menus"], json!([]));
}

#[test]
fn every_refusal_has_its_status() {
    let site = indexed();
    let refused = |args: &[&str], status: i32, reason: &str| {
        let output = show(&site, &[args, &["--format", "json"]].concat());
        assert_status(&output, status);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["outcome"], "refused");
        assert_eq!(report["reason"], reason);
        report["message"].as_str().unwrap().to_owned()
    };
    let message = refused(&["mian"], 1, "unknown-menu");
    assert!(message.contains("did you mean `main`?"), "{message}");
    refused(&["x"], 1, "unknown-menu");
    assert_status(&show(&site, &["--at", "soon"]), 2);
    fs::remove_file(present_folder(&site).join("meta.json")).unwrap();
    refused(&[], 65, "no_index");
}
