//! Process tests of `whisper content list` (specs/011-publishing-states/contracts/whisper-cli.md;
//! FR-012 – FR-014, SC-006).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::indexed::{present, present_folder};
use crate::process;
use crate::site;
use crate::site_repository;

use std::fs;
use std::process::Output;

use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexRebuild, IndexStore};
use domain::configuration::TimeZoneName;
use domain::repository::CommitId;
use process::text;
use site_repository::{ONE, Site, assert_status, short, site_toml};

const HELLO: &[u8] = b"+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\nsticky = true\n+++\nBody\n";
const LAUNCH: &[u8] = b"+++\ntitle = \"Launch\"\nauthor = \"ana\"\nstatus = \"scheduled\"\ndate = 2026-12-21T09:00Z\n+++\n";
const NOTES: &[u8] = b"---\ntitle: Notes\nauthor: ana\n---\n";
const INTERNAL: &[u8] =
    b"---\ntitle: Internal\nauthor: ana\nstatus: private\ndate: 2026-12-01T00:00:00Z\n---\n";
const ABOUT: &[u8] = b"---\ntitle: About\nauthor: ana\nstatus: published\n---\n";
const TEAM: &[u8] = b"---\ntitle: Team\nauthor: ana\nparent: about\n---\n";

/// A site in London whose `main` holds content of every status, pulled and indexed.
fn indexed() -> Site {
    let site = Site::new(ONE);
    let toml = site_toml(ONE).replace("[site]\n", "[site]\ntime_zone = \"Europe/London\"\n");
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/2026/hello.md", HELLO),
            ("content/posts/2026/launch.md", LAUNCH),
            ("content/posts/2026/notes.md", NOTES),
            ("content/posts/2026/internal.md", INTERNAL),
            ("content/pages/about.md", ABOUT),
            ("content/pages/about/team.md", TEAM),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    site
}

fn list(site: &Site, args: &[&str]) -> Output {
    let mut all = vec!["content", "list"];
    all.extend(args);
    site.whisper(&all, &[], None)
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn every_item_is_listed_with_what_visitors_see_at_the_moment() {
    let site = indexed();
    let output = list(&site, &["--at", "2026-12-21T08:00:00Z"]);
    assert_status(&output, 0);
    let commit = site.head("main");
    let expected = format!(
        "at 2026-12-21T08:00:00+00:00 [Europe/London], commit {}\n\
         \n\
         posts\n\
         \x20 hidden   scheduled  2026-12-21T09:00:00+00:00  -       2026/launch    \
         http://localhost:8080/2026/12/21/launch/\n\
         \x20 visible  published  2026-12-17T00:00:00+00:00  sticky  2026/hello     \
         http://localhost:8080/2026/12/17/hello/\n\
         \x20 hidden   private    2026-12-01T00:00:00+00:00  -       2026/internal  \
         http://localhost:8080/2026/12/01/internal/\n\
         \x20 hidden   draft      -                          -       2026/notes     (no address)\n\
         \n\
         pages\n\
         \x20 visible  published  -                          about          \
         http://localhost:8080/about/\n\
         \x20 hidden   draft      -                          about/team     \
         http://localhost:8080/about/team/\n\
         \n\
         next change: 2026-12-21T09:00:00+00:00 [Europe/London]\n",
        short(&commit)
    );
    assert_eq!(text(&output.stdout), expected);
    // Once the scheduled post is out, nothing is waiting.
    let output = list(&site, &["--at", "2026-12-22"]);
    assert_status(&output, 0);
    assert!(text(&output.stdout).ends_with("\nnext change: none\n"));
}

#[test]
fn a_scheduled_post_is_visible_from_its_instant_and_json_says_so() {
    let site = indexed();
    let launch = |at: &str| {
        let output = list(&site, &["--at", at, "--format", "json"]);
        assert_status(&output, 0);
        let report = json(&output);
        let posts = report["posts"].as_array().unwrap().clone();
        let launch = posts
            .into_iter()
            .find(|post| post["path"] == "2026/launch")
            .unwrap();
        (report, launch)
    };
    let (report, before) = launch("2026-12-21T08:59:59.999999999Z");
    assert_eq!(before["visible"], false);
    assert_eq!(report["outcome"], "listed");
    assert_eq!(report["commit"], site.head("main"));
    assert_eq!(report["moment"], "2026-12-21T08:59:59.999999999Z");
    assert_eq!(report["next_change"], "2026-12-21T09:00:00Z");
    assert_eq!(
        before,
        serde_json::json!({
            "kind": "posts",
            "path": "2026/launch",
            "status": "scheduled",
            "date": "2026-12-21T09:00:00Z",
            "sticky": false,
            "visible": false,
            "address": "http://localhost:8080/2026/12/21/launch/",
        })
    );
    let posts = report["posts"].as_array().unwrap();
    let notes = posts
        .iter()
        .find(|post| post["path"] == "2026/notes")
        .unwrap();
    assert_eq!(notes["address"], serde_json::Value::Null);
    // The same instant as a local time in the site's time zone, and with an offset.
    for at in ["2026-12-21T09:00", "2026-12-21T10:00:00+01:00"] {
        let (report, at_instant) = launch(at);
        assert_eq!(at_instant["visible"], true, "{at}");
        assert_eq!(report["next_change"], serde_json::Value::Null, "{at}");
    }
    // A day means its first instant.
    let (report, day) = launch("2026-12-21");
    assert_eq!(day["visible"], false);
    assert_eq!(report["moment"], "2026-12-21T00:00:00Z");
    let (report, _) = launch("2026-12-22");
    let pages = report["pages"].as_array().unwrap();
    assert_eq!(
        pages.first().unwrap(),
        &serde_json::json!({
            "kind": "pages",
            "path": "about",
            "status": "published",
            "date": null,
            "visible": true,
            "address": "http://localhost:8080/about/",
        })
    );
}

#[test]
fn an_index_built_with_other_permalinks_is_refused_with_65_until_rebuilt() {
    let site = indexed();
    // The working copy's `site.toml` changes the structure of posts after the index was built.
    let path = site.work.join("site/repository/site.toml");
    let toml = fs::read_to_string(&path).unwrap() + "\n[permalinks]\nposts = \"/{year}/{slug}/\"\n";
    fs::write(&path, toml).unwrap();
    let message = refused(
        &list(&site, &["--format", "json"]),
        65,
        "other_configuration",
    );
    assert!(message.contains("run `whisper rebuild-index`"), "{message}");
}

#[test]
fn without_a_moment_it_lists_at_now() {
    let site = indexed();
    let output = list(&site, &["--format", "json"]);
    assert_status(&output, 0);
    let report = json(&output);
    let moment: jiff::Timestamp = report["moment"].as_str().unwrap().parse().unwrap();
    assert!(moment > "2026-01-01T00:00:00Z".parse().unwrap());
}

#[test]
fn a_moment_that_cannot_be_read_is_a_usage_error() {
    let site = indexed();
    for at in ["tomorrow", "2026-13-01", "2026-03-29T01:30"] {
        let output = list(&site, &["--at", at]);
        assert_status(&output, 2);
        let message = text(&output.stderr);
        assert!(
            message.contains(&format!("`--at {at}` is not a moment")),
            "{message}"
        );
        assert!(message.contains("2026-12-21T09:00:00+01:00"), "{message}");
    }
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
fn an_index_that_does_not_match_the_working_copy_is_refused_with_65() {
    let site = indexed();
    // A later commit, pulled but not indexed.
    site.commit("main", &[("content/posts/later.md", NOTES)]);
    assert_status(&site.pull(&[]), 0);
    let message = refused(&list(&site, &["--format", "json"]), 65, "other_commit");
    assert!(message.contains("run `whisper rebuild-index`"), "{message}");
    let output = list(&site, &[]);
    assert_status(&output, 65);
    assert!(text(&output.stderr).starts_with("error: the content index was built from commit"));
    // An index of this commit, built with another time zone.
    let write = |schema_version, zone: &str| {
        let index = present(&site);
        let rebuild = index
            .rebuild(&domain::content::ContentTypes::default())
            .unwrap();
        rebuild
            .commit(&IndexBuild {
                schema_version,
                program: application::index::PROGRAM.to_owned(),
                commit: CommitId::parse(&site.head("main")).unwrap(),
                zone: TimeZoneName::parse(zone).unwrap(),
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
    };
    write(INDEX_SCHEMA_VERSION, "UTC");
    refused(&list(&site, &["--format", "json"]), 65, "other_time_zone");
    write(1, "Europe/London");
    refused(&list(&site, &["--format", "json"]), 65, "stale_index");
}

#[test]
fn an_index_is_read_while_it_is_rebuilt_and_a_missing_or_damaged_one_is_refused() {
    let site = indexed();
    let file = present_folder(&site).join("meta.json");
    {
        let held = present(&site);
        let _rebuild = held
            .rebuild(&domain::content::ContentTypes::default())
            .unwrap();
        assert_status(&list(&site, &["--format", "json"]), 0);
    }
    fs::write(&file, "not an index").unwrap();
    refused(&list(&site, &["--format", "json"]), 65, "damaged_index");
    fs::remove_file(&file).unwrap();
    refused(&list(&site, &["--format", "json"]), 65, "no_index");
    let output = list(&site, &[]);
    assert_status(&output, 65);
    assert!(text(&output.stderr).contains("there is no content index yet"));
    // What says which index is the present one can be damaged too.
    fs::write(site.work.join("site/index/present"), "none").unwrap();
    refused(&list(&site, &["--format", "json"]), 65, "damaged_index");
}

#[test]
fn a_site_without_a_repository_or_commit_is_refused() {
    let site = Site::new(ONE);
    fs::create_dir_all(site.repository()).unwrap();
    fs::write(site.repository().join("site.toml"), site_toml(ONE)).unwrap();
    refused(&list(&site, &["--format", "json"]), 66, "no_repository");
    let sandbox = site::Sandbox::new().unwrap();
    let output = sandbox
        .run(&["init", "--admin", "ana", "--no-theme", "site"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let output = sandbox
        .run(&["content", "list", "--format", "json"], &[])
        .unwrap();
    refused(&output, 65, "nothing_checked_out");
}

#[test]
fn a_damaged_repository_is_refused() {
    let site = indexed();
    fs::write(site.repository().join(".git/HEAD"), "garbage").unwrap();
    let output = list(&site, &[]);
    assert_status(&output, 65);
    assert!(text(&output.stderr).starts_with("error: "));
    refused(&list(&site, &["--format", "json"]), 65, "damaged");
}

#[test]
fn invalid_settings_or_options_are_refused() {
    let site = indexed();
    assert_status(&list(&site, &["--format", "xml"]), 2);
    site.settings(&site.origin.display().to_string(), "unknown_setting = 1");
    let message = refused(&list(&site, &["--format", "json"]), 78, "invalid");
    assert!(message.contains("configuration"), "{message}");
    let output = process::command(&["content", "list"], &[])
        .current_dir(&site.work)
        .output()
        .unwrap();
    assert_status(&output, 2);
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
fn declared_types_follow_pages_by_slug_and_type_lists_one_kind() {
    let site = typed();
    let output = list(&site, &["--at", "2026-12-21T08:00:00Z"]);
    assert_status(&output, 0);
    let expected = format!(
        "at 2026-12-21T08:00:00+00:00 [Europe/London], commit {}\n\
         \n\
         posts\n\
         \x20 visible  published  2026-12-17T00:00:00+00:00  sticky  2026/hello   \
         http://localhost:8080/2026/12/17/hello/\n\
         \n\
         pages\n\
         \n\
         docs\n\
         \x20 visible  published  -                          intro        http://localhost:8080/docs/intro/\n\
         \x20 hidden   draft      -                          intro/start  \
         http://localhost:8080/docs/intro/start/\n\
         \n\
         recipes\n\
         \x20 hidden   draft      2026-12-12T00:00:00+00:00  -       stew         \
         http://localhost:8080/recipes/stew/\n\
         \x20 visible  published  2026-12-10T00:00:00+00:00  sticky  soup         \
         http://localhost:8080/recipes/soup/\n\
         \n\
         next change: none\n",
        short(&site.head("main"))
    );
    assert_eq!(text(&output.stdout), expected);

    let output = list(&site, &["--at", "2026-12-21", "--type", "recipes"]);
    assert_status(&output, 0);
    let shown = text(&output.stdout);
    assert!(shown.contains("\nrecipes\n"), "{shown}");
    for other in ["\nposts\n", "\npages\n", "\ndocs\n"] {
        assert!(!shown.contains(other), "{other} in {shown}");
    }
    let output = list(&site, &["--type", "pages"]);
    assert_status(&output, 0);
    assert!(text(&output.stdout).contains("\npages\n\nnext change"));

    let report = json(&list(&site, &["--at", "2026-12-21", "--format", "json"]));
    assert_eq!(report["posts"][0]["kind"], "posts");
    assert_eq!(report["custom"]["recipes"][0]["kind"], "recipes");
    assert_eq!(report["custom"]["recipes"][0]["path"], "stew");
    assert_eq!(report["custom"]["recipes"][1]["sticky"], true);
    assert_eq!(report["custom"]["docs"][1]["path"], "intro/start");
    assert_eq!(report["custom"]["docs"][0].get("sticky"), None);
}

#[test]
fn a_type_the_site_does_not_declare_is_a_usage_error() {
    let site = typed();
    let message = refused(
        &list(&site, &["--type", "events", "--format", "json"]),
        2,
        "unknown_kind",
    );
    assert_eq!(
        message,
        "`--type events` names no kind of this site; use `posts`, `pages`, `docs`, `recipes`"
    );
    let output = list(&site, &["--type", "Recipes"]);
    assert_status(&output, 2);
    assert!(text(&output.stderr).starts_with("error: `--type Recipes`"));
}

#[test]
fn an_index_built_with_other_types_is_refused_with_65() {
    let site = typed();
    // An index of this commit and time zone, built with no declared types.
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
}
