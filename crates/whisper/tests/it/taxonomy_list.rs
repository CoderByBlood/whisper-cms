//! Process tests of `whisper taxonomy list` (specs/012-taxonomies/contracts/whisper-cli.md; US5,
//! FR-011).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::indexed::{present, present_folder};
use crate::process;
use crate::site_repository;

use std::process::Output;

use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexRebuild, IndexStore};
use domain::configuration::TimeZoneName;
use domain::repository::CommitId;
use process::text;
use site_repository::{ONE, Site, assert_status, site_toml};

const HELLO: &[u8] = b"+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\ncategories = [\"rust\"]\ntags = [\"release\"]\n+++\nBody\n";
const LAUNCH: &[u8] = b"+++\ntitle = \"Launch\"\nauthor = \"ana\"\nstatus = \"scheduled\"\ndate = 2026-12-21T09:00Z\ncategories = [\"guides\", \"news\"]\n+++\n";
const NOTES: &[u8] =
    b"---\ntitle: Notes\nauthor: ana\ncategories: [news]\naudience: [experts]\n---\n";
const ABOUT: &[u8] =
    b"---\ntitle: About\nauthor: ana\nstatus: published\naudience: [beginners]\n---\n";
const CATEGORIES: &[u8] = b"[[terms]]\npath = \"guides\"\nname = \"Guides\"\ndescription = \"How to do things.\"\n\n[[terms]]\npath = \"guides/rust\"\nname = \"Rust\"\n\n[[terms]]\npath = \"news\"\nname = \"News\"\n";
const DECLARED: &str = "\n[taxonomies.audience]\nname = \"Audience\"\nkinds = [\"posts\", \"pages\"]\n\n[taxonomies.series]\nname = \"Series\"\nhierarchical = true\nkinds = [\"posts\"]\n";

/// A site in London declaring `audience` and `series`, with categories, tags, and an audience,
/// pulled and indexed.
fn indexed() -> Site {
    let site = Site::new(ONE);
    let toml =
        site_toml(ONE).replace("[site]\n", "[site]\ntime_zone = \"Europe/London\"\n") + DECLARED;
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2026/hello.md", HELLO),
            ("content/posts/2026/launch.md", LAUNCH),
            ("content/posts/2026/notes.md", NOTES),
            ("content/pages/about.md", ABOUT),
            ("content/taxonomies/categories.toml", CATEGORIES),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    site
}

fn list(site: &Site, args: &[&str]) -> Output {
    let mut all = vec!["taxonomy", "list"];
    all.extend(args);
    site.whisper(&all, &[], None)
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn every_taxonomy_is_listed_with_its_terms_and_what_visitors_see() {
    let site = indexed();
    let output = list(&site, &["--at", "2026-12-21T08:00:00Z"]);
    assert_status(&output, 0);
    let expected = "moment: 2026-12-21T08:00:00+00:00 [Europe/London]\n\
         \n\
         categories (Categories, hierarchical)\n\
         \x20 guides     Guides     2 posts (1 visible)\n\
         \x20   rust     Rust       1 post (1 visible)\n\
         \x20 news       News       2 posts (0 visible)\n\
         \n\
         tags (Tags)\n\
         \x20 release    release    1 post (1 visible)  undefined\n\
         \n\
         audience (Audience, posts and pages)\n\
         \x20 beginners  beginners  0 posts (0 visible), 1 page (1 visible)  undefined\n\
         \x20 experts    experts    1 post (0 visible), 0 pages (0 visible)  undefined\n\
         \n\
         series (Series, hierarchical)\n\
         \x20 (no terms)\n";
    assert_eq!(text(&output.stdout), expected);
    // At the scheduled post's instant, it is counted as visible.
    let output = list(&site, &["--at", "2026-12-21T09:00"]);
    assert_status(&output, 0);
    let listed = text(&output.stdout);
    assert!(
        listed.contains("Guides     2 posts (2 visible)\n"),
        "{listed}"
    );
    assert!(
        listed.contains("News       2 posts (1 visible)\n"),
        "{listed}"
    );
}

#[test]
fn the_json_listing_holds_every_field() {
    let site = indexed();
    let output = list(&site, &["--at", "2026-12-21T08:00:00Z", "--format", "json"]);
    assert_status(&output, 0);
    let report = json(&output);
    assert_eq!(report["outcome"], "listed");
    assert_eq!(report["commit"], site.head("main"));
    assert_eq!(report["moment"], "2026-12-21T08:00:00Z");
    let taxonomies = report["taxonomies"].as_array().unwrap();
    let slugs: Vec<&str> = taxonomies
        .iter()
        .map(|t| t["slug"].as_str().unwrap())
        .collect();
    assert_eq!(slugs, ["categories", "tags", "audience", "series"]);
    assert_eq!(
        taxonomies[0],
        serde_json::json!({
            "slug": "categories",
            "name": "Categories",
            "hierarchical": true,
            "kinds": ["posts"],
            "terms": [
                { "path": "guides", "name": "Guides", "description": "How to do things.",
                  "defined": true, "posts": 2, "pages": 0, "visible_posts": 1,
                  "visible_pages": 0, "custom": {} },
                { "path": "guides/rust", "name": "Rust", "description": null,
                  "defined": true, "posts": 1, "pages": 0, "visible_posts": 1,
                  "visible_pages": 0, "custom": {} },
                { "path": "news", "name": "News", "description": null,
                  "defined": true, "posts": 2, "pages": 0, "visible_posts": 0,
                  "visible_pages": 0, "custom": {} },
            ],
        })
    );
    assert_eq!(taxonomies[1]["terms"][0]["defined"], false);
    assert_eq!(
        taxonomies[2]["kinds"],
        serde_json::json!(["posts", "pages"])
    );
    assert_eq!(taxonomies[2]["terms"][0]["visible_pages"], 1);
    assert_eq!(taxonomies[3]["terms"], serde_json::json!([]));
}

/// The JSON refusal of `output`, after checking its exit status.
fn refused(output: &Output, status: i32, reason: &str) -> String {
    assert_status(output, status);
    let report = json(output);
    let field = |name: &str| report.get(name).and_then(serde_json::Value::as_str);
    assert_eq!(field("outcome"), Some("refused"));
    assert_eq!(field("reason"), Some(reason));
    field("message").unwrap().to_owned()
}

#[test]
fn an_index_built_with_other_taxonomies_is_refused_with_65() {
    let site = indexed();
    // An index of this commit and time zone, built with the built-in taxonomies only.
    {
        let index = present(&site);
        let rebuild = index
            .rebuild(&domain::content::ContentTypes::default())
            .unwrap();
        rebuild
            .commit(&IndexBuild {
                schema_version: INDEX_SCHEMA_VERSION,
                program: application::index::PROGRAM.to_owned(),
                commit: CommitId::parse(&site.head("main")).unwrap(),
                zone: TimeZoneName::parse("Europe/London").unwrap(),
                posts: 0,
                pages: 0,
                taxonomies: domain::content::Taxonomies::default(),
                types: domain::content::ContentTypes::default(),
                custom: std::collections::BTreeMap::new(),
                permalinks: domain::address::Permalinks::default(),
                redirects: testkit::content::default_redirects()
                    .digest(testkit::content::sample_base()),
                html: domain::html::PermittedHtml::built_in().digest(),
                components: domain::component::Components::NONE.digest(),
                library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
                authors: domain::configuration::Fingerprint::of(b"ana"),
                from_library: std::collections::BTreeMap::new(),
                not_shown: application::index::UsesNotShown::default(),
                language: None,
                former_page_bases: Vec::new(),
                line: 1,
                digest: domain::configuration::Fingerprint::of(b"index"),
            })
            .unwrap();
    }
    let message = refused(
        &list(&site, &["--format", "json"]),
        65,
        "other_configuration",
    );
    assert!(message.contains("run `whisper rebuild-index`"), "{message}");
    let output = list(&site, &[]);
    assert_status(&output, 65);
    assert!(
        text(&output.stderr)
            .starts_with("error: the content index was built with another configuration"),
        "{}",
        text(&output.stderr)
    );
    // Rebuilt, it lists again.
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    assert_status(&list(&site, &[]), 0);
}

#[test]
fn the_refusals_of_content_list_are_those_of_taxonomy_list() {
    let site = indexed();
    // A later commit, pulled but not indexed.
    site.commit("main", &[("content/posts/later.md", NOTES)]);
    assert_status(&site.pull(&[]), 0);
    refused(&list(&site, &["--format", "json"]), 65, "other_commit");
    std::fs::remove_file(present_folder(&site).join("meta.json")).unwrap();
    refused(&list(&site, &["--format", "json"]), 65, "no_index");
    let output = list(&site, &["--at", "yesterday"]);
    // A usage error, as for `content list`.
    assert_status(&output, 2);
    assert!(text(&output.stderr).contains("is not a moment"));
}

const TYPES: &str = "\n[types.recipes]\nname = \"Recipes\"\n\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n\n[taxonomies.cuisines]\nname = \"Cuisines\"\nkinds = [\"recipes\"]\n";
const SOUP: &[u8] = b"+++\ntitle = \"Soup\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-10T00:00:00Z\nsticky = true\ncuisines = [\"thai\"]\n+++\n";
const STEW: &[u8] =
    b"---\ntitle: Stew\nauthor: ana\ndate: 2026-12-12T00:00:00Z\ncuisines: [thai]\n---\n";
const INTRO: &[u8] = b"---\ntitle: Intro\nauthor: ana\nstatus: published\n---\n";
const START: &[u8] = b"---\ntitle: Start\nauthor: ana\nparent: intro\n---\n";

/// A site in London declaring `recipes`, dated, `docs`, hierarchical, and `cuisines` for
/// recipes, with a post, recipes, and docs, pulled and indexed.
fn typed() -> Site {
    let site = Site::new(ONE);
    let toml =
        site_toml(ONE).replace("[site]\n", "[site]\ntime_zone = \"Europe/London\"\n") + TYPES;
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2026/hello.md", HELLO),
            ("content/taxonomies/categories.toml", CATEGORIES),
            ("content/recipes/soup.md", SOUP),
            ("content/recipes/stew.md", STEW),
            ("content/docs/intro.md", INTRO),
            ("content/docs/intro/start.md", START),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    site
}

#[test]
fn a_term_counts_the_items_of_each_declared_type_its_taxonomy_classifies() {
    let site = typed();
    let output = list(&site, &["--at", "2026-12-21"]);
    assert_status(&output, 0);
    let shown = text(&output.stdout);
    assert!(
        shown.contains("\ncuisines (Cuisines, recipes)\n"),
        "{shown}"
    );
    assert!(
        shown.contains("\n  thai     thai     2 recipes (1 visible)  undefined\n"),
        "{shown}"
    );
    let report = json(&list(&site, &["--at", "2026-12-21", "--format", "json"]));
    let cuisines = report["taxonomies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|taxonomy| taxonomy["slug"] == "cuisines")
        .unwrap();
    assert_eq!(
        cuisines["terms"][0]["custom"],
        serde_json::json!({ "recipes": { "total": 2, "visible": 1 } })
    );
}
