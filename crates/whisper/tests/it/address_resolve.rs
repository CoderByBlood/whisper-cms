//! Process tests of `whisper address resolve` (specs/014-permalinks-url-resolution
//! contracts/whisper-cli.md, US5).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use crate::process;
use crate::site;
use crate::site_repository;
use crate::type_list::conforms;

use std::fs;
use std::process::Output;

use adapter_index::SiteIndex;
use application::index::IndexStore;
use process::text;
use serde_json::Value;
use site_repository::{ONE, Site, assert_status, site_toml};

const HELLO: &[u8] = b"+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\ncategories = [\"guides\"]\ntags = [\"release\"]\n+++\nBody\n";
const SECOND: &[u8] = b"---\ntitle: Second\nauthor: ana\nstatus: published\ndate: 2026-12-18T00:00:00Z\ncategories: [guides]\n---\n";
const DRAFT: &[u8] = b"---\ntitle: Draft\nauthor: ana\n---\n";
const ABOUT: &[u8] = b"---\ntitle: About\nauthor: ana\nstatus: published\n---\n";
const CATEGORIES: &[u8] = b"[[terms]]\npath = \"guides\"\nname = \"Guides\"\n";
const BASE: &str = "http://localhost:8080";

/// A site in London of one post a page, two published posts in the category `guides`, a draft,
/// and a page, pulled and indexed.
fn indexed() -> Site {
    let site = Site::new(ONE);
    let toml = site_toml(ONE).replace("[site]\n", "[site]\ntime_zone = \"Europe/London\"\n")
        + "\n[permalinks]\nper_page = 1\n";
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2026/hello.md", HELLO),
            ("content/posts/2026/second.md", SECOND),
            ("content/posts/2027/draft.md", DRAFT),
            ("content/pages/about.md", ABOUT),
            ("content/taxonomies/categories.toml", CATEGORIES),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    site
}

fn resolve(site: &Site, args: &[&str]) -> Output {
    let mut all = vec!["address", "resolve"];
    all.extend(args);
    site.whisper(&all, &[], None)
}

const AT: &str = "2026-12-20";

/// The human answer for `request` at [`AT`].
fn human(site: &Site, request: &str) -> String {
    let output = resolve(site, &[request, "--at", AT]);
    assert_status(&output, 0);
    text(&output.stdout)
}

/// The JSON answer for `request` at `at`, checked against its schema.
fn json(site: &Site, request: &str, at: &str) -> Value {
    let output = resolve(site, &[request, "--at", at, "--format", "json"]);
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../docs/schemas/address-resolution.schema.json"
    ))
    .unwrap();
    conforms(&schema, &schema, &report, "$");
    if let Some(target) = report.get("target") {
        // The schema's `oneOf`: the definition the target's type names.
        let name = target["type"].as_str().unwrap();
        let reference = format!("#/$defs/{name}");
        assert!(
            schema["properties"]["target"]["oneOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|one| one["$ref"] == reference.as_str())
        );
        conforms(&schema, &schema["$defs"][name], target, "$.target");
    }
    report
}

#[test]
fn every_kind_of_target_is_reported_in_words_with_its_full_address() {
    let site = indexed();
    for (request, expected) in [
        (
            "/2026/12/17/Hello",
            "redirect  canonical, permanent  post 2026/hello  http://localhost:8080/2026/12/17/hello/\n",
        ),
        (
            "/category/guides/page/2/",
            "found  category guides, page 2  http://localhost:8080/category/guides/page/2/\n",
        ),
        (
            "/2026/12/",
            "found  posts of December 2026  http://localhost:8080/2026/12/\n",
        ),
        (
            "/2026/12/17/",
            "found  posts of 17 December 2026  http://localhost:8080/2026/12/17/\n",
        ),
        (
            "/2026/",
            "found  posts of 2026  http://localhost:8080/2026/\n",
        ),
        (
            "/tag/release/",
            "found  tag release  http://localhost:8080/tag/release/\n",
        ),
        (
            "/author/ana/",
            "found  posts by ana  http://localhost:8080/author/ana/\n",
        ),
        (
            "/page/2/",
            "found  listing of posts, page 2  http://localhost:8080/page/2/\n",
        ),
        ("/", "found  listing of posts  http://localhost:8080/\n"),
        (
            "http://localhost:8080/about/?x=1#top",
            "found  page about  http://localhost:8080/about/\n",
        ),
        (
            "/search/?q=x",
            "found  search  http://localhost:8080/search/\n",
        ),
        (
            "/feed/",
            "found  RSS feed of listing of posts  http://localhost:8080/feed/\n",
        ),
        (
            "/category/guides/feed/atom/",
            "found  Atom feed of category guides  http://localhost:8080/category/guides/feed/atom/\n",
        ),
        (
            "/author/ana/feed/rss2",
            "redirect  canonical, permanent  RSS feed of posts by ana  http://localhost:8080/author/ana/feed/\n",
        ),
        (
            "/sitemap.xml",
            "found  sitemap  http://localhost:8080/sitemap.xml\n",
        ),
        (
            "/sitemap-terms-categories-2.xml",
            "found  sitemap  http://localhost:8080/sitemap-terms-categories-2.xml\n",
        ),
        (
            "/robots.txt",
            "found  robots  http://localhost:8080/robots.txt\n",
        ),
        (
            "/wp-sitemap-posts-post-1.xml",
            "redirect  wordpress, permanent  sitemap  http://localhost:8080/sitemap.xml\n",
        ),
        ("/favicon.ico", "not found\n"),
        ("/about/feed/", "not found\n"),
        ("/page/3/", "not found\n"),
        ("/2027/", "not found\n"),
        ("/a//b/", "not found\n"),
    ] {
        assert_eq!(human(&site, request), expected, "{request}");
    }
}

#[test]
fn the_json_answer_follows_its_schema_for_every_target_and_outcome() {
    let site = indexed();
    let commit = site.head("main");
    let report = json(&site, "/category/guides/page/2/", AT);
    assert_eq!(
        report,
        serde_json::json!({
            "outcome": "found",
            "commit": commit,
            "moment": "2026-12-20T00:00:00Z",
            "target": {"type": "term", "taxonomy": "categories", "path": "guides"},
            "page": 2,
            "address": format!("{BASE}/category/guides/page/2/"),
        })
    );
    let target = |request: &str| json(&site, request, AT)["target"].clone();
    assert_eq!(
        target("/2026/12/17/hello/"),
        serde_json::json!({"type": "item", "kind": "posts", "path": "2026/hello"})
    );
    assert_eq!(
        target("/2026/12/17/"),
        serde_json::json!({"type": "date", "kind": "posts", "year": 2026, "month": 12, "day": 17})
    );
    assert_eq!(
        target("/2026/"),
        serde_json::json!({"type": "date", "kind": "posts", "year": 2026})
    );
    assert_eq!(
        target("/author/ana/"),
        serde_json::json!({"type": "author", "kind": "posts", "name": "ana"})
    );
    assert_eq!(
        target("/category/guides/feed/atom/"),
        serde_json::json!({
            "type": "feed",
            "format": "atom",
            "of": {"type": "term", "taxonomy": "categories", "path": "guides"},
        })
    );
    assert_eq!(target("/search/"), serde_json::json!({"type": "search"}));
    assert_eq!(
        target("/robots.txt"),
        serde_json::json!({"type": "file", "file": "robots"})
    );
    let former = json(&site, "/wp-sitemap.xml", AT);
    assert_eq!(former["outcome"], "redirect");
    assert_eq!(former["address"], format!("{BASE}/sitemap.xml"));
    assert_eq!(former["reason"], "wordpress");
    assert_eq!(former["permanent"], true);
    assert_eq!(
        former["target"],
        serde_json::json!({"type": "file", "file": "sitemap"})
    );
    assert_eq!(
        target("/"),
        serde_json::json!({"type": "listing", "kind": "posts"})
    );
    let redirect = json(&site, "/ABOUT", AT);
    assert_eq!(redirect["outcome"], "redirect");
    assert_eq!(redirect["address"], format!("{BASE}/about/"));
    assert_eq!(redirect["reason"], "canonical");
    assert_eq!(redirect["permanent"], true);
    let missing = json(&site, "/nothing/", AT);
    assert_eq!(
        missing,
        serde_json::json!({
            "outcome": "not_found",
            "commit": commit,
            "moment": "2026-12-20T00:00:00Z",
        })
    );
}

#[test]
fn an_item_is_found_only_from_the_moment_visitors_see_it() {
    let site = indexed();
    // 2026-12-17 in London is from midnight, 00:00Z in December.
    assert_eq!(
        json(&site, "/2026/12/17/hello/", "2026-12-16T23:59:59Z")["outcome"],
        "not_found"
    );
    assert_eq!(
        json(&site, "/2026/12/17/hello/", "2026-12-17")["outcome"],
        "found"
    );
    // Without `--at`, the answer is for now.
    let output = resolve(&site, &["/about/"]);
    assert_status(&output, 0);
    assert!(text(&output.stdout).starts_with("found  page about"));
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
    let asked = |args: &[&str]| {
        let mut all = vec!["/", "--format", "json"];
        all.extend(args);
        resolve(&site, &all)
    };
    // Bad options.
    assert_status(&asked(&["--at", "soon"]), 2);
    assert_status(&resolve(&site, &[]), 2);
    // An index of another commit.
    site.commit("main", &[("content/pages/more.md", ABOUT)]);
    assert_status(&site.pull(&[]), 0);
    refused(&asked(&[]), 65, "other_commit");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    assert_status(&asked(&[]), 0);
    // Read while it is rebuilt, damaged, and missing.
    let file = site.work.join("site/index/meta.json");
    {
        let held = SiteIndex::new(site.work.join("site/index"));
        let _rebuild = held
            .rebuild(&domain::content::ContentTypes::default())
            .unwrap();
        assert_status(&asked(&[]), 0);
    }
    fs::write(&file, "not an index").unwrap();
    refused(&asked(&[]), 65, "damaged_index");
    fs::remove_file(&file).unwrap();
    refused(&asked(&[]), 65, "no_index");
    // A malformed request reads no index, so is answered even without one.
    let output = resolve(&site, &["/a//b/", "--at", AT]);
    assert_status(&output, 0);
    assert_eq!(text(&output.stdout), "not found\n");
    // Invalid settings, and no repository.
    site.settings(&site.origin.display().to_string(), "unknown_setting = 1");
    refused(&asked(&[]), 78, "invalid");
    let bare = Site::new(ONE);
    fs::create_dir_all(bare.repository()).unwrap();
    fs::write(bare.repository().join("site.toml"), site_toml(ONE)).unwrap();
    refused(
        &resolve(&bare, &["/", "--format", "json"]),
        66,
        "no_repository",
    );
    let sandbox = site::Sandbox::new().unwrap();
    let output = sandbox
        .run(&["init", "--admin", "ana", "--no-theme", "site"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let output = sandbox
        .run(&["address", "resolve", "/", "--format", "json"], &[])
        .unwrap();
    refused(&output, 65, "nothing_checked_out");
}

const FILED: &[u8] = b"+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\ncategories = [\"guides/rust\"]\naudience = [\"beginners\"]\n+++\n";
const SOUP: &[u8] =
    b"---\ntitle: Soup\nauthor: ana\nstatus: published\ndate: 2026-11-02T00:00:00Z\n---\n";
const GUIDES: &[u8] = b"[[terms]]\npath = \"guides\"\nname = \"Guides\"\n\n[[terms]]\npath = \"guides/rust\"\nname = \"Rust\"\n";

/// The `site.toml` of a site under `https://example.com/blog/` whose posts are at `posts`, with
/// the taxonomy `audience` at the base `for` and the dated type `recipes`.
fn settings(posts: &str) -> String {
    site_toml(ONE).replace("http://localhost:8080/", "https://example.com/blog/")
        + &format!(
            "\n[permalinks]\nposts = \"{posts}\"\n\n[taxonomies.audience]\nname = \"Audience\"\n\
             kinds = [\"posts\"]\nbase = \"for\"\n\n[types.recipes]\nname = \"Recipes\"\n"
        )
}

#[test]
fn the_site_s_settings_shape_every_address_and_an_index_built_with_others_is_refused() {
    let site = Site::new(ONE);
    site.commit(
        "main",
        &[
            ("site.toml", settings("/{category}/{slug}/").as_bytes()),
            ("content/posts/hello.md", FILED),
            ("content/recipes/soup.md", SOUP),
            ("content/taxonomies/categories.toml", GUIDES),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let base = "https://example.com/blog";
    for (request, expected) in [
        (
            "/blog/guides/rust/hello/".to_owned(),
            format!("found  post hello  {base}/guides/rust/hello/\n"),
        ),
        (
            format!("{base}/for/beginners/"),
            format!("found  audience beginners  {base}/for/beginners/\n"),
        ),
        (
            "/blog/category/guides/".to_owned(),
            format!("found  category guides  {base}/category/guides/\n"),
        ),
        (
            "/blog/recipes/".to_owned(),
            format!("found  listing of recipes  {base}/recipes/\n"),
        ),
        (
            "/blog/recipes/soup/".to_owned(),
            format!("found  recipes soup  {base}/recipes/soup/\n"),
        ),
        (
            "/blog/recipes/2026/11/".to_owned(),
            format!("found  recipes of November 2026  {base}/recipes/2026/11/\n"),
        ),
        // Outside the base address's path.
        ("/guides/rust/hello/".to_owned(), "not found\n".to_owned()),
    ] {
        assert_eq!(human(&site, &request), expected, "{request}");
    }
    let report = json(&site, "/blog/recipes/2026/", AT);
    assert_eq!(
        report["target"],
        serde_json::json!({"type": "date", "kind": "recipes", "year": 2026})
    );
    // Other permalinks in the working copy, which the index was not built with.
    let file = site.repository().join("site.toml");
    let committed = fs::read_to_string(&file).unwrap();
    fs::write(&file, settings("/{year}/{slug}/")).unwrap();
    let message = refused(
        &resolve(&site, &["/blog/", "--format", "json"]),
        65,
        "other_configuration",
    );
    fs::write(&file, committed).unwrap();
    site.commit(
        "main",
        &[("site.toml", settings("/{year}/{slug}/").as_bytes())],
    );
    assert_status(&site.pull(&[]), 0);
    assert!(message.contains("whisper rebuild-index"), "{message}");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    assert_eq!(
        human(&site, "/blog/2026/hello/"),
        format!("found  post hello  {base}/2026/hello/\n")
    );
}

#[test]
fn a_redirect_is_reported_with_its_kind_and_its_last_address() {
    let site = Site::new(ONE);
    // Visible when it was committed: the fixture's commits are of the start of 2026.
    let seen = text(HELLO)
        .replace("2026-12-17", "2025-12-17")
        .replace("categories = [\"guides\"]\n", "");
    site.commit("main", &[("content/posts/2026/hello.md", seen.as_bytes())]);
    let toml = format!(
        "{}\n[[redirects]]\nfrom = \"/sale/\"\nto = \"https://shop.example.net/winter/\"\npermanent = false\n",
        site_toml(ONE)
    );
    let moved = seen.replace("title", "slug = \"hello-world\"\ntitle");
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2026/hello.md", moved.as_bytes()),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let there = format!("{BASE}/2025/12/17/hello-world/");
    assert_eq!(
        human(&site, "/2025/12/17/hello/"),
        format!("redirect  automatic, permanent  post 2026/hello  {there}\n")
    );
    assert_eq!(
        human(&site, "/sale/"),
        "redirect  declared, temporary  https://shop.example.net/winter/\n"
    );
    let report = json(&site, "/2025/12/17/hello/", AT);
    assert_eq!(report["outcome"], "redirect");
    assert_eq!(report["reason"], "automatic");
    assert_eq!(report["permanent"], true);
    assert_eq!(report["address"], there);
    assert_eq!(
        report["target"],
        serde_json::json!({"type": "item", "kind": "posts", "path": "2026/hello"})
    );
    assert_eq!(
        json(&site, "/sale/", AT),
        serde_json::json!({
            "outcome": "redirect",
            "commit": site.head("main"),
            "moment": "2026-12-20T00:00:00Z",
            "reason": "declared",
            "permanent": false,
            "address": "https://shop.example.net/winter/",
        })
    );
}
