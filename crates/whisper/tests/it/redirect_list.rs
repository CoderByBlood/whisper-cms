//! Process tests of `whisper redirect list` (specs/015-redirects contracts/whisper-cli.md, US4).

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
use serde_json::{Value, json};
use site_repository::{ONE, Site, assert_status, short, site_toml};

const HELLO: &str = "+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2025-12-17T00:00:00Z\n+++\nBody\n";
const DOCS: &[u8] = b"---\ntitle: Docs\nauthor: ana\nstatus: published\n---\n";
const REDIRECTS: &str = "
[[redirects]]
from = \"/blog/docs/v1/\"
to = \"/blog/docs/\"
below = true

[[redirects]]
from = \"/blog/old-shop/\"
to = \"/blog/shop/\"
permanent = false
";

/// A site, its commits of the start of 2026, under `https://example.com/blog/` whose post has another slug than in its first commit,
/// with two declared redirects, pulled and indexed; and the commit that changed the slug.
fn indexed() -> (Site, String) {
    let site = Site::new(ONE);
    let toml = site_toml(ONE).replace("http://localhost:8080/", "https://example.com/blog/");
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2026/hello.md", HELLO.as_bytes()),
            ("content/pages/docs.md", DOCS),
        ],
    );
    let moved = HELLO.replace("title", "slug = \"hello-world\"\ntitle");
    let changed = site.commit("main", &[("content/posts/2026/hello.md", moved.as_bytes())]);
    let toml = toml + REDIRECTS;
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    (site, changed)
}

fn list(site: &Site, args: &[&str]) -> Output {
    let mut all = vec!["redirect", "list"];
    all.extend(args);
    site.whisper(&all, &[], None)
}

/// The JSON listing at `at`, checked against its schema.
fn listing(site: &Site, at: &str) -> Value {
    let output = list(site, &["--at", at, "--format", "json"]);
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../docs/schemas/redirect-list.schema.json"
    ))
    .unwrap();
    conforms(&schema, &schema, &report, "$");
    report
}

#[test]
fn every_redirect_is_a_line_of_aligned_columns() {
    let (site, changed) = indexed();
    let output = list(&site, &["--at", "2026-12-20"]);
    assert_status(&output, 0);
    assert_eq!(
        text(&output.stdout),
        format!(
            "/blog/2025/12/17/hello/  automatic  permanent  https://example.com/blog/2025/12/17/hello-world/  since {}\n\
             /blog/docs/v1/*          declared   permanent  https://example.com/blog/docs/\n\
             /blog/old-shop/          declared   temporary  https://example.com/blog/shop/  (leads nowhere)\n",
            short(&changed)
        )
    );
    // Before the post is seen, its old address leads nowhere.
    let output = list(&site, &["--at", "2025-12-01"]);
    let expected = format!(
        "/blog/2025/12/17/hello/  automatic  permanent  (leads nowhere)  since {}\n",
        short(&changed)
    );
    let report = text(&output.stdout);
    assert!(report.starts_with(&expected), "{report}");
}

#[test]
fn the_json_listing_follows_its_schema() {
    let (site, changed) = indexed();
    let base = "https://example.com/blog";
    let declared = json!([
        {"from": format!("{base}/docs/v1/"), "reason": "declared", "permanent": true,
         "below": true, "to": format!("{base}/docs/"), "leads": true},
        {"from": format!("{base}/old-shop/"), "reason": "declared", "permanent": false,
         "below": false, "to": format!("{base}/shop/"), "leads": false},
    ]);
    let report = listing(&site, "2026-12-20");
    let redirects = report["redirects"].as_array().unwrap();
    let (first, rest) = redirects.split_first().unwrap();
    assert_eq!(
        first,
        &json!({
            "from": format!("{base}/2025/12/17/hello/"), "reason": "automatic", "permanent": true,
            "below": false, "to": format!("{base}/2025/12/17/hello-world/"), "leads": true,
            "since": changed,
        })
    );
    assert_eq!(rest, declared.as_array().unwrap());
    assert_eq!(report["outcome"], "listed");
    assert_eq!(report["commit"], site.head("main"));
    assert_eq!(report["moment"], "2026-12-20T00:00:00Z");
    let before = listing(&site, "2025-12-01");
    let first = before["redirects"].as_array().unwrap().first().unwrap();
    assert_eq!(first["leads"], false);
    assert_eq!(first.get("to"), None);
}

#[test]
fn a_site_without_redirects_says_so() {
    let site = Site::new(ONE);
    site.commit("main", &[("content/pages/docs.md", DOCS)]);
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let output = list(&site, &[]);
    assert_status(&output, 0);
    assert_eq!(text(&output.stdout), "no redirects\n");
    assert_eq!(listing(&site, "2026-12-20")["redirects"], json!([]));
}

fn refused(output: &Output, status: i32, reason: &str) {
    assert_status(output, status);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["outcome"], "refused");
    assert_eq!(report["reason"], reason);
}

#[test]
fn every_refusal_has_its_status() {
    let (site, _) = indexed();
    let asked = || list(&site, &["--format", "json"]);
    assert_status(&list(&site, &["--at", "soon"]), 2);
    // Other redirects in the working copy than the index was built with.
    let file = site.repository().join("site.toml");
    let committed = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        committed.replace("\"/blog/shop/\"", "\"/blog/store/\""),
    )
    .unwrap();
    refused(&asked(), 65, "other_configuration");
    fs::write(&file, &committed).unwrap();
    assert_status(&asked(), 0);
    // Another commit than the one checked out.
    site.commit("main", &[("content/pages/more.md", DOCS)]);
    assert_status(&site.pull(&[]), 0);
    refused(&asked(), 65, "other_commit");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    // Read while it is rebuilt, damaged, and missing.
    {
        let held = SiteIndex::new(site.work.join("site/index"));
        let _rebuild = held
            .rebuild(&domain::content::ContentTypes::default())
            .unwrap();
        assert_status(&asked(), 0);
    }
    let index = site.work.join("site/index/meta.json");
    fs::write(&index, "not an index").unwrap();
    refused(&asked(), 65, "damaged_index");
    fs::remove_file(&index).unwrap();
    refused(&asked(), 65, "no_index");
    site.settings(&site.origin.display().to_string(), "unknown_setting = 1");
    refused(&asked(), 78, "invalid");
}
