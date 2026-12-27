//! Process tests of `whisper content render` (specs/016-content-rendering
//! contracts/whisper-cli.md, US5).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use crate::process;
use crate::site_repository;
use crate::type_list::conforms;

use std::fs;
use std::process::Output;

use adapter_index::SiteIndex;
use application::index::IndexStore;
use process::text;
use serde_json::Value;
use site_repository::{ONE, Site, assert_status, site_toml};

const HELLO: &str = "+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\n+++\nSee [us](../../pages/about.md#team), and [later](later.md).\n\n![A soup](../../../media/2026/soup one.jpg)\n";
const LATER: &str = "+++\ntitle = \"Later\"\nauthor = \"ana\"\nstatus = \"scheduled\"\ndate = 2026-12-24T00:00:00Z\n+++\n## Soon\n";
const ABOUT: &str = "---\ntitle: About\nauthor: ana\nstatus: published\n---\n## Team\n\nWrite to [us](../posts/2026/hello.md).\n\n### Überblick & Ziele\n";
const SOUP: &str = "---\ntitle: Soup\nauthor: ana\n---\n*Hot*.\n";

/// A site under `https://example.com/blog/` with two posts, a page, and a draft recipe, pulled and
/// indexed.
fn indexed() -> Site {
    let site = Site::new(ONE);
    let toml = site_toml(ONE).replace("http://localhost:8080/", "https://example.com/blog/")
        + "\n[types.recipes]\nname = \"Recipes\"\n";
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            (
                "content/posts/2026/hello.md",
                HELLO.replace("soup one", "soup%20one").as_bytes(),
            ),
            ("content/posts/2026/later.md", LATER.as_bytes()),
            ("content/pages/about.md", ABOUT.as_bytes()),
            ("content/recipes/soup.md", SOUP.as_bytes()),
            ("media/2026/soup one.jpg", b"jpeg"),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    site
}

fn render(site: &Site, args: &[&str]) -> Output {
    let mut all = vec!["content", "render"];
    all.extend(args);
    site.whisper(&all, &[], None)
}

/// The HTML of `item` at `at`.
fn html(site: &Site, item: &str, at: &str) -> String {
    let output = render(site, &[item, "--at", at]);
    assert_status(&output, 0);
    text(&output.stdout)
}

#[test]
fn an_item_is_printed_as_visitors_get_it_at_the_moment() {
    let site = indexed();
    let image = "<p><img src=\"/blog/media/2026/soup%20one.jpg\" alt=\"A soup\"></p>\n";
    assert_eq!(
        html(&site, "posts/2026/hello", "2026-12-20"),
        format!("<p>See <a href=\"/blog/about/#team\">us</a>, and later.</p>\n{image}")
    );
    assert_eq!(
        html(&site, "posts/2026/hello", "2026-12-24"),
        format!(
            "<p>See <a href=\"/blog/about/#team\">us</a>, and \
             <a href=\"/blog/2026/12/24/later/\">later</a>.</p>\n{image}"
        )
    );
    // Without `--at`, for now; and a draft, which visitors do not see.
    let output = render(&site, &["recipes/soup"]);
    assert_status(&output, 0);
    assert_eq!(text(&output.stdout), "<p><em>Hot</em>.</p>\n");
}

#[test]
fn the_json_report_follows_its_schema_and_is_the_same_each_time() {
    let site = indexed();
    let args = ["pages/about", "--at", "2026-12-20", "--format", "json"];
    let output = render(&site, &args);
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../docs/schemas/content-render.schema.json"
    ))
    .unwrap();
    conforms(&schema, &schema, &report, "$");
    assert_eq!(
        report,
        serde_json::json!({
            "outcome": "rendered",
            "commit": site.head("main"),
            "moment": "2026-12-20T00:00:00Z",
            "item": "pages/about",
            "html": "<h2 id=\"team\">Team</h2>\n\
                <p>Write to <a href=\"/blog/2026/12/17/hello/\">us</a>.</p>\n\
                <h3 id=\"überblick-ziele\">Überblick &amp; Ziele</h3>\n",
            "outline": [
                {"level": 2, "text": "Team", "anchor": "team"},
                {"level": 3, "text": "Überblick & Ziele", "anchor": "überblick-ziele"},
            ],
        })
    );
    assert_eq!(render(&site, &args).stdout, output.stdout);
}

fn refused(output: &Output, status: i32, reason: &str) -> String {
    assert_status(output, status);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["outcome"], "refused");
    assert_eq!(report["reason"], reason);
    report["message"].as_str().unwrap().to_owned()
}

#[test]
fn every_refusal_has_its_status() {
    let site = indexed();
    let json = |item: &str| render(&site, &[item, "--format", "json"]);
    for item in [
        "posts/gone",
        "events/party",
        "about",
        "pages/../about",
        "pages/about.md",
    ] {
        let message = refused(&json(item), 65, "not_found");
        assert!(message.contains("whisper content list"), "{message}");
    }
    let output = render(&site, &["pages/gone"]);
    assert_status(&output, 65);
    assert_eq!(text(&output.stdout), "");
    assert!(text(&output.stderr).contains("no such item"));
    assert_status(&render(&site, &["pages/about", "--at", "soon"]), 2);
    assert_status(&render(&site, &[]), 2);
    // An index of another commit, read while it is rebuilt, damaged, and missing.
    site.commit("main", &[("content/pages/more.md", ABOUT.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    refused(&json("pages/about"), 65, "other_commit");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let file = site.work.join("site/index/meta.json");
    {
        let held = SiteIndex::new(site.work.join("site/index"));
        let _rebuild = held
            .rebuild(&domain::content::ContentTypes::default())
            .unwrap();
        assert_status(&json("pages/about"), 0);
    }
    fs::write(&file, "not an index").unwrap();
    refused(&json("pages/about"), 65, "damaged_index");
    fs::remove_file(&file).unwrap();
    refused(&json("pages/about"), 65, "no_index");
    site.settings(&site.origin.display().to_string(), "unknown_setting = 1");
    refused(&json("pages/about"), 78, "invalid");
}
