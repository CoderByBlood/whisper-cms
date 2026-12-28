//! Process tests of `whisper rebuild-index` (specs/010-content-index/contracts/whisper-cli.md;
//! FR-001, FR-002, FR-006, FR-011, FR-016, FR-017).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::indexed::{indexes, present, present_folder};
use crate::process;

use crate::site_repository;

use std::fs;
use std::process::Output;

use application::index::{ContentIndex, IndexStore, ancestors};
use domain::content::{ContentId, ContentKind, ContentPath, Slug, TaxonomySlug, TermId, TermPath};
use process::{command, text};
use site_repository::{ONE, Site, assert_status, short, site_toml};

const POST: &[u8] = b"+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\ncategories = [\"rust\"]\ntags = [\"release\", \"news\"]\n+++\nBody\n";
const CATEGORIES: &[u8] = b"[[terms]]\npath = \"guides\"\nname = \"Guides\"\n\n[[terms]]\npath = \"guides/rust\"\nname = \"Rust\"\n";
const SECOND: &[u8] = b"---\ntitle: Second\nauthor: ana\n---\nMore\n";
const SOUP: &[u8] = b"+++\ntitle = \"Soup\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\n+++\nBody\n";
const ABOUT: &[u8] = b"---\ntitle: About\nauthor: ana\n---\n";

/// A site whose `main` holds two posts and a page, pulled.
fn pulled() -> Site {
    let site = Site::new(ONE);
    site.commit(
        "main",
        &[
            ("content/posts/2026/hello.md", POST),
            ("content/posts/second.md", SECOND),
            ("content/pages/about.md", ABOUT),
            ("content/taxonomies/categories.toml", CATEGORIES),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    site
}

fn rebuild(site: &Site, args: &[&str]) -> Output {
    let mut all = vec!["rebuild-index"];
    all.extend(args);
    site.whisper(&all, &[], None)
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_verified_site_is_indexed_and_reported() {
    let site = pulled();
    let output = rebuild(&site, &[]);
    assert_status(&output, 0);
    let commit = site.head("main");
    let report = text(&output.stdout);
    let expected = format!(
        // The dated post, the page, the 4 term archives, and the posts' listing at home; the
        // undated post has no `{year}` for the default structure.
        "indexed 2 posts, 1 page, 4 terms, 7 addresses, 0 declared and 0 automatic redirects from {} (schema {}) in ",
        short(&commit),
        application::index::INDEX_SCHEMA_VERSION
    );
    assert!(report.starts_with(&expected), "{report}");
    assert!(report.ends_with(" s\n"), "{report}");
    assert!(present_folder(&site).join("meta.json").is_file());
    let output = rebuild(&site, &["--format", "json"]);
    assert_status(&output, 0);
    let report = json(&output);
    assert_eq!(report["outcome"], "built");
    assert_eq!(report["commit"], commit.as_str());
    assert_eq!(
        report["schema_version"],
        application::index::INDEX_SCHEMA_VERSION
    );
    assert_eq!(
        (report["posts"].as_u64(), report["pages"].as_u64()),
        (Some(2), Some(1))
    );
    assert_eq!(report["terms"].as_u64(), Some(4));
    assert_eq!(report["addresses"].as_u64(), Some(7));
    assert!(report["seconds"].as_f64().is_some());
}

#[test]
fn the_redirects_stored_are_counted() {
    let site = pulled();
    let toml = format!(
        "{}\n[[redirects]]\nfrom = \"/old/\"\nto = \"/about/\"\n",
        site_toml(ONE)
    );
    // Visible when it was committed: the fixture's commits are of the start of 2026.
    let seen = text(POST).replace("2026-12-17", "2025-12-17");
    let moved = seen.replace("title", "slug = \"moved\"\ntitle");
    let hello = "content/posts/2026/hello.md";
    site.commit("main", &[(hello, seen.as_bytes())]);
    site.commit(
        "main",
        &[("site.toml", toml.as_bytes()), (hello, moved.as_bytes())],
    );
    assert_status(&site.pull(&[]), 0);
    let output = rebuild(&site, &[]);
    assert_status(&output, 0);
    let report = text(&output.stdout);
    assert!(
        report.contains(", 7 addresses, 1 declared and 1 automatic redirects from "),
        "{report}"
    );
    let report = json(&rebuild(&site, &["--format", "json"]));
    assert_eq!(report["declared_redirects"], 1);
    assert_eq!(report["automatic_redirects"], 1);
}

#[test]
fn a_declared_redirect_with_a_mistake_is_refused() {
    let site = pulled();
    let toml = format!(
        "{}\n[[redirects]]\nfrom = \"/about/\"\nto = \"/\"\n",
        site_toml(ONE)
    );
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    let output = rebuild(&site, &["--format", "json"]);
    assert_status(&output, 78);
    let report = json(&output);
    assert_eq!(report["outcome"], "refused");
    assert_eq!(
        report["files"][0]["problems"][0]["code"],
        "redirect-hides-content"
    );
}

#[test]
fn one_post_and_one_page_are_counted_in_the_singular() {
    let site = Site::new(ONE);
    site.commit(
        "main",
        &[
            ("content/posts/hello.md", SECOND),
            ("content/pages/about.md", ABOUT),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    let output = rebuild(&site, &[]);
    assert_status(&output, 0);
    let report = text(&output.stdout);
    assert!(
        report.starts_with("indexed 1 post, 1 page, 0 terms, 2 addresses, 0 declared and 0 automatic redirects from "),
        "{report}"
    );
}

/// The site configuration of a site declaring `recipes`, dated, and `docs`, hierarchical.
fn typed_site_toml() -> String {
    format!(
        "{}\n[types.recipes]\nname = \"Recipes\"\n\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n",
        site_toml(ONE)
    )
}

#[test]
fn custom_items_are_indexed_counted_and_reported_by_kind() {
    let site = Site::new(ONE);
    let toml = typed_site_toml();
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2026/hello.md", POST),
            ("content/recipes/2026/soup.md", SOUP),
            ("content/recipes/stew.md", SECOND),
            ("content/docs/intro.md", ABOUT),
            (
                "content/docs/intro/start.md",
                b"---\ntitle: Start\nauthor: ana\nparent: intro\n---\n",
            ),
            ("content/taxonomies/categories.toml", CATEGORIES),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    let output = rebuild(&site, &[]);
    assert_status(&output, 0);
    let report = text(&output.stdout);
    assert!(
        // The post, both recipes (a type's structure needs no date), both docs, the 4 term
        // archives, and the listings of posts, recipes, and docs.
        report.starts_with(
            "indexed 1 post, 0 pages, 2 docs, 2 recipes, 4 terms, 12 addresses, 0 declared and 0 automatic redirects from "
        ),
        "{report}"
    );
    assert!(report.contains("(schema 18)"), "{report}");
    let report = json(&rebuild(&site, &["--format", "json"]));
    assert_eq!(report["schema_version"], 18);
    assert_eq!(
        report["custom"],
        serde_json::json!({ "docs": 2, "recipes": 2 })
    );
    let index = present(&site).open().unwrap();
    let recipes = index.build().types.kind_of("recipes").unwrap();
    let docs = index.build().types.kind_of("docs").unwrap();
    let soup = index
        .by_slug(recipes, None, &Slug::new("soup").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(soup.item.kind(), recipes);
    assert_eq!(soup.item.details().title.as_str(), "Soup");
    assert_eq!(
        index.newest_first(recipes, 0, 10).unwrap(),
        [
            ContentId::new(recipes, ContentPath::new("2026/soup").unwrap()),
            ContentId::new(recipes, ContentPath::new("stew").unwrap()),
        ]
    );
    let intro = ContentPath::new("intro").unwrap();
    assert_eq!(
        index.children(docs, Some(&intro), None).unwrap(),
        [ContentId::new(
            docs,
            ContentPath::new("intro/start").unwrap()
        )]
    );
    assert_eq!(index.children(ContentKind::Page, None, None).unwrap(), []);
}

#[test]
fn the_site_directory_can_be_given_as_an_option_or_variable() {
    let site = pulled();
    let directory = site.work.join("site").display().to_string();
    assert_status(&rebuild(&site, &["--site-dir", &directory]), 0);
    let output = site.whisper(
        &["rebuild-index"],
        &[("WHISPER_SITE_DIR", directory.as_str())],
        None,
    );
    assert_status(&output, 0);
}

#[test]
fn a_site_without_a_repository_is_refused_with_66() {
    let site = Site::new(ONE);
    // The site configuration is there, but no Git repository holds it.
    fs::create_dir_all(site.repository()).unwrap();
    fs::write(site.repository().join("site.toml"), site_toml(ONE)).unwrap();
    let output = rebuild(&site, &[]);
    assert_status(&output, 66);
    assert!(text(&output.stderr).contains("holds no repository"));
    let output = rebuild(&site, &["--format", "json"]);
    assert_status(&output, 66);
    let report = json(&output);
    assert_eq!(report["outcome"], "refused");
    assert_eq!(report["reason"], "no_repository");
}

#[test]
fn uncommitted_changes_are_listed_and_refused_with_65() {
    let site = pulled();
    fs::write(site.repository().join("content/posts/new.md"), POST).unwrap();
    fs::write(site.repository().join("content/posts/second.md"), POST).unwrap();
    let output = rebuild(&site, &[]);
    assert_status(&output, 65);
    assert_eq!(
        text(&output.stderr),
        "the working copy has uncommitted changes:\n  added: content/posts/new.md\n  \
         changed: content/posts/second.md\ncommit or discard them, then run \
         `whisper rebuild-index` again\n"
    );
    let output = rebuild(&site, &["--format", "json"]);
    assert_status(&output, 65);
    let report = json(&output);
    assert_eq!(report["reason"], "uncommitted");
    assert_eq!(report["changes"][0]["kind"], "added");
    assert_eq!(report["changes"][1]["path"], "content/posts/second.md");
    assert!(indexes(&site).present().unwrap().is_none());
    // What it began is gone.
    let left = fs::read_dir(site.work.join("site/index")).unwrap();
    let left: Vec<_> = left.map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left, ["folders.lock"]);
}

#[test]
fn invalid_content_is_reported_as_validate_reports_it_and_refused_with_78() {
    let site = pulled();
    assert_status(&rebuild(&site, &[]), 0);
    site.commit("main", &[("content/posts/broken.md", b"no front matter\n")]);
    assert_status(&site.pull(&[]), 0);
    let output = rebuild(&site, &[]);
    assert_status(&output, 78);
    let report = text(&output.stderr);
    // The human report names files with the platform's separator.
    let broken = std::path::Path::new("content")
        .join("posts")
        .join("broken.md");
    assert!(report.contains(&broken.display().to_string()), "{report}");
    assert!(report.contains("error: "), "{report}");
    let output = rebuild(&site, &["--format", "json"]);
    assert_status(&output, 78);
    let report = json(&output);
    assert_eq!(report["reason"], "invalid");
    assert_eq!(report["valid"], false);
    assert_eq!(report["files"][0]["path"], broken.display().to_string());
}

#[test]
fn a_site_with_an_address_problem_is_refused_with_78() {
    let site = pulled();
    // A page at the author base, which author archives keep.
    site.commit("main", &[("content/pages/author.md", ABOUT)]);
    assert_status(&site.pull(&[]), 0);
    let output = rebuild(&site, &["--format", "json"]);
    assert_status(&output, 78);
    let report = json(&output);
    assert_eq!(report["reason"], "invalid");
    assert_eq!(
        report["files"][0]["problems"][0]["code"],
        "reserved-address"
    );
}

#[test]
fn a_site_with_a_broken_link_is_refused_with_78() {
    let site = pulled();
    let body = format!("{}[gone](../pages/gone.md)\n", text(ABOUT));
    site.commit("main", &[("content/pages/links.md", body.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    let output = rebuild(&site, &["--format", "json"]);
    assert_status(&output, 78);
    let report = json(&output);
    assert_eq!(report["reason"], "invalid");
    assert_eq!(report["files"][0]["problems"][0]["code"], "unknown-link");
}

#[test]
fn an_invalid_policy_is_refused_with_78() {
    let site = pulled();
    fs::write(site.repository().join("policy/roles.toml"), "not = [toml").unwrap();
    let output = rebuild(&site, &[]);
    assert_status(&output, 78);
    let roles = std::path::Path::new("policy").join("roles.toml");
    let report = text(&output.stderr);
    assert!(report.contains(&roles.display().to_string()), "{report}");
}

#[test]
fn invalid_settings_are_refused_with_78() {
    let site = pulled();
    site.settings(&site.origin.display().to_string(), "unknown_setting = 1");
    let output = rebuild(&site, &["--format", "json"]);
    assert_status(&output, 78);
    let report = json(&output);
    assert_eq!(report["reason"], "invalid");
    assert!(
        report["message"]
            .as_str()
            .unwrap()
            .contains("configuration")
    );
}

#[test]
fn bad_options_are_refused_with_2() {
    let site = pulled();
    assert_status(&rebuild(&site, &["--format", "xml"]), 2);
}

#[test]
fn a_damaged_repository_is_refused_with_65() {
    let site = pulled();
    fs::write(site.repository().join(".git/HEAD"), "garbage").unwrap();
    let output = rebuild(&site, &[]);
    assert_status(&output, 65);
    assert!(text(&output.stderr).starts_with("error: "));
}

/// It touches nothing that somebody else uses (specs/040-blue-green-swaps research R3).
#[test]
fn a_rebuild_goes_on_while_another_process_writes_the_present_index() {
    let site = pulled();
    assert_status(&rebuild(&site, &[]), 0);
    let (held, folder) = (present(&site), present_folder(&site));
    let before = held.open().unwrap();
    let writing = held
        .rebuild(&domain::content::ContentTypes::default())
        .unwrap();
    assert_status(&rebuild(&site, &[]), 0);
    assert_ne!(present_folder(&site), folder);
    assert!(folder.exists());
    assert_eq!(present(&site).open().unwrap().build(), before.build());
    drop((writing, before, held));
    assert_status(&rebuild(&site, &[]), 0);
    assert!(!folder.exists());
}

#[test]
fn an_index_folder_that_cannot_be_made_is_refused_with_73() {
    let site = pulled();
    fs::create_dir_all(site.work.join("site")).unwrap();
    fs::write(site.work.join("site/index"), "a file").unwrap();
    let output = rebuild(&site, &[]);
    assert_status(&output, 73);
}

#[test]
fn the_built_index_answers_queries() {
    let site = pulled();
    assert_status(&rebuild(&site, &[]), 0);
    let index = present(&site).open().unwrap();
    let id = |kind, text: &str| ContentId::new(kind, ContentPath::new(text).unwrap());
    let hello = index
        .by_slug(ContentKind::Post, None, &Slug::new("hello").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(hello.item.id(), id(ContentKind::Post, "2026/hello"));
    assert_eq!(hello.item.details().title.as_str(), "Hello");
    assert_eq!(hello.body, "Body\n");
    assert_eq!(
        index.newest_first(ContentKind::Post, 0, 10).unwrap(),
        [
            id(ContentKind::Post, "2026/hello"),
            id(ContentKind::Post, "second")
        ]
    );
    assert_eq!(
        index.children(ContentKind::Page, None, None).unwrap(),
        [id(ContentKind::Page, "about")]
    );
    let about = index
        .by_slug(ContentKind::Page, None, &Slug::new("about").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(about.body, "");
    assert_eq!(
        ancestors(&index, &ContentPath::new("about").unwrap()).unwrap(),
        Vec::<ContentId>::new()
    );
    assert_eq!(index.build().commit.as_str(), site.head("main"));
    // The post's `rust` is the category `guides/rust`, and is in the archive of `guides` too.
    let guides = TermId::new(TaxonomySlug::categories(), TermPath::new("guides").unwrap());
    let moment = jiff::Timestamp::now();
    assert_eq!(
        index
            .term_items(moment, &guides, ContentKind::Post, 0, 10)
            .unwrap(),
        [id(ContentKind::Post, "2026/hello")]
    );
    let tags: Vec<String> = index
        .terms(&TaxonomySlug::tags())
        .unwrap()
        .iter()
        .map(|term| format!("{} {}", term.term.id(), term.posts))
        .collect();
    assert_eq!(tags, ["tags:news 1", "tags:release 1"]);
}

#[test]
fn no_settings_location_is_a_usage_error() {
    let site = pulled();
    // No option, no variable, and no home to find the default settings in.
    let output = command(&["rebuild-index"], &[])
        .current_dir(&site.work)
        .output()
        .unwrap();
    assert_status(&output, 2);
    assert!(text(&output.stderr).contains("give --settings or WHISPER_SETTINGS"));
}

#[test]
fn a_repository_that_cannot_be_opened_is_refused() {
    let site = pulled();
    let repository = site.repository();
    fs::remove_dir_all(repository.join(".git")).unwrap();
    fs::write(repository.join(".git"), "not a repository").unwrap();
    let output = rebuild(&site, &["--format", "json"]);
    assert_ne!(output.status.code(), Some(0));
    let report = json(&output);
    assert_eq!(report["outcome"], "failed");
}
