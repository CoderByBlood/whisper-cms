//! Process tests of `whisper search` (specs/030-site-search US7, contracts/whisper-cli.md).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::process::Output;

use serde_json::{Value, json};

use crate::process::{command, text};
use crate::searching::{post, results, settings};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, short};
use crate::type_list::conforms;

/// A site in English of four posts with the word "boat", one of them from the 25th on, a page, and a type
/// that its search leaves out.
fn boats() -> Site {
    let site = Site::new(ONE);
    let types = "\n[types.notices]\nname = \"Notices\"\n\n[search]\nleave_out = [\"notices\"]\n";
    let page = "---\ntitle: About boats\nauthor: ana\nstatus: published\n---\nWho we are\n";
    let files = [
        ("site.toml", settings("en", types)),
        (
            "content/posts/text.md",
            post(9, "In the harbour", "", "Many boats."),
        ),
        (
            "content/posts/title.md",
            post(1, "The boat", "", "Of wood."),
        ),
        ("content/posts/later.md", post(25, "Later", "", "A boat.")),
        (
            "content/posts/draft.md",
            post(2, "Boat", "", "").replace("published", "draft"),
        ),
        ("content/pages/about.md", page.to_owned()),
        (
            "content/notices/one.md",
            post(3, "Boat notice", "", "Closed."),
        ),
    ];
    let files = files
        .each_ref()
        .map(|(path, text)| (*path, text.as_bytes()));
    site.commit("main", &files);
    site
}

/// [`boats`], pulled and indexed.
fn indexed() -> Site {
    let site = boats();
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    site
}

fn search(site: &Site, args: &[&str]) -> Output {
    // The options come first: what the helper of `Site` adds at the end would be words after `--`.
    let args = [&["search", "--settings", "settings.toml"], args].concat();
    let home = site.work.join("home").display().to_string();
    let mut command = command(&args, &[("HOME", &home)]);
    command.current_dir(&site.work).output().unwrap()
}

/// The JSON report of a search with `args`, checked against its schema.
fn report(site: &Site, args: &[&str]) -> Value {
    let output = search(site, &[&["--format", "json"], args].concat());
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema = include_str!("../../../../docs/schemas/search.schema.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    conforms(&schema, &schema, &report, "$");
    report
}

/// The titles of what a search with `args` finds, in order.
fn titles(site: &Site, args: &[&str]) -> Vec<String> {
    let found = report(site, args);
    let items = found["items"].as_array().unwrap().iter();
    items
        .map(|item| item["title"].as_str().unwrap().to_owned())
        .collect()
}

const AT: [&str; 2] = ["--at", "2025-12-20"];

#[test]
fn it_shows_what_visitors_find_at_the_moment() {
    let site = indexed();
    let output = search(&site, &["the", "Boats", "--at", "2025-12-20"]);
    assert_status(&output, 0);
    let commit = site.head("main");
    let expected = format!(
        "at 2025-12-20T00:00:00+00:00 [UTC], commit {}\n\n3 results\n\
         \x20   1  About boats\n       http://localhost:8080/about/\n\
         \x20   2  The boat\n       http://localhost:8080/2025/12/01/title/\n\
         \x20   3  In the harbour\n       http://localhost:8080/2025/12/09/text/\n\n\
         not looked for, as they are very common or too many: the\n",
        short(&commit)
    );
    assert_eq!(text(&output.stdout), expected);
    let output = search(&site, &[&AT[..], &["harbour"]].concat());
    assert!(text(&output.stdout).contains("\n\n1 result\n"));
    assert!(!text(&output.stdout).contains("looked for"));
    let output = search(&site, &["airplane"]);
    assert_status(&output, 0);
    assert!(text(&output.stdout).ends_with("\n\n0 results\n"));
    // From its moment on, the last post is there too.
    assert_eq!(titles(&site, &["boat"]).len(), 4);
}

#[test]
fn the_json_report_follows_its_schema() {
    let site = indexed();
    let mut found = report(&site, &["--at", "2025-12-20", "of", "harbour"]);
    let score = found["items"][0]["score"].take();
    assert!(score.as_u64().unwrap() > 0);
    assert_eq!(
        found,
        json!({
            "outcome": "searched",
            "commit": site.head("main"),
            "moment": "2025-12-20T00:00:00Z",
            "total": 1,
            "items": [{
                "kind": "posts",
                "path": "text",
                "title": "In the harbour",
                "address": "http://localhost:8080/2025/12/09/text/",
                "date": "2025-12-09T00:00:00Z",
                "score": null,
            }],
            "ignored": ["of"],
        })
    );
    let page = report(&site, &["--type", "pages", "boat"]);
    assert_eq!(page["items"][0]["date"], Value::Null);
}

#[test]
fn kinds_a_limit_and_words_with_a_dash_are_options() {
    let site = indexed();
    let at = |args: &[&str]| titles(&site, &[&AT[..], args].concat());
    // A kind that the search page leaves out is found by name.
    assert_eq!(at(&["--type", "notices", "boat"]), ["Boat notice"]);
    let both = at(&[
        "--type", "pages", "--type", "notices", "--type", "pages", "boat",
    ]);
    assert_eq!(both.len(), 2);
    let one = report(&site, &["--at", "2025-12-20", "--limit", "1", "boat"]);
    assert_eq!(
        (
            one["total"].as_u64(),
            one["items"].as_array().unwrap().len()
        ),
        (Some(3), 1)
    );
    assert_eq!(at(&["--", "boat", "-harbour", "-about"]), ["The boat"]);
    assert_eq!(at(&["\"the boat\""]), ["The boat"]);

    for wrong in [
        &["search"][..],
        &["search", "boat", "--limit", "0"],
        &["search", "boat", "--limit", "101"],
        &["search", "boat", "-wood"],
        &["search", "boat", "--at", "soon"],
        &["search", "boat", "--type", "recipes"],
    ] {
        assert_status(&site.whisper(wrong, &[], None), 2);
    }
    let output = search(&site, &["boat", "--type", "recipes", "--format", "json"]);
    let refused: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(refused["reason"], "unknown_kind");
}

/// The results are those of the search page, in its order, and it works while a server runs.
#[test]
fn the_order_is_that_of_the_page_beside_a_running_server() {
    let site = boats();
    let server = Serving::start(&site, &[]);
    for words in ["boat", "harbour boats", "about", "wood -harbour"] {
        let query = words.replace(' ', "+");
        let page = server.get(&format!("/search/?q={query}"));
        let shown: Vec<_> = results(&page).into_iter().map(|(_, title)| title).collect();
        assert_eq!(titles(&site, &["--", words]), shown, "{words}");
    }
}

#[test]
fn a_site_without_a_search_or_an_index_is_refused() {
    let site = Site::new(ONE);
    let refused = |status, reason: &str| {
        let output = search(&site, &["boat", "--format", "json"]);
        assert_status(&output, status);
        let refused: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            (&refused["outcome"], &refused["reason"]),
            (&json!("refused"), &json!(reason))
        );
        refused["message"].as_str().unwrap().to_owned()
    };
    let toml = settings("en", "\n[search]\nenabled = false\n");
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    refused(65, "no_index");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let message = refused(65, "search_off");
    assert!(message.contains("`search.enabled`"), "{message}");
}
