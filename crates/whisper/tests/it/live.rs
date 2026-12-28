//! A server takes up what is committed to its repository, without a restart
//! (specs/039-live-content-updates US1; FR-001, FR-013 to FR-019).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fs;

use testkit::http::Reply;

use crate::crawling::{crawled, writings};
use crate::default_theme::test_site;
use crate::living::{Way, bring, everything, fresh, git, living, same, taken_up};
use crate::menu_pages::site_with;
use crate::plugin_content::{at, serving};
use crate::process::text;
use crate::region_pages::EACH;
use crate::sdk_serve::built;
use crate::site_repository::{ONE, Site, assert_status};
use crate::theme_parity::example;

/// Where the tests begin to look, beside what the pages lead to.
const FIRST: [&str; 9] = [
    "/",
    "/feed/",
    "/feed/atom/",
    "/search/?q=one",
    "/sitemap.xml",
    "/robots.txt",
    "/favicon.ico",
    "/media/tides.csv",
    "/nothing/",
];

fn first() -> BTreeSet<String> {
    FIRST.map(str::to_owned).into()
}

fn page(front: &str, body: &str) -> String {
    format!("---\nauthor: ana\nstatus: published\n{front}\n---\n{body}\n")
}

/// `text` of the file at `path` of the origin of `site`, with `old` replaced by `new`.
fn edited(site: &Site, path: &str, old: &str, new: &str) -> Vec<u8> {
    let text = fs::read_to_string(site.origin.join(path)).unwrap();
    assert!(text.contains(old), "{path}: {old}");
    text.replacen(old, new, 1).into_bytes()
}

const OLD: &str = "content/posts/old.md";
const FOURTH: &str = "content/posts/fourth.md";
const TEAM: &str = "content/pages/team.md";
const ABOUT: &str = "content/pages/about.md";
const THIRD: &str = "content/posts/third.md";
const TERMS: &str = "content/taxonomies/categories.toml";

/// A post that was public before the first commit, which is of the start of 2026: only then its address was ever one.
fn old() -> String {
    page(
        "title: Old\ndate: 2025-12-01T00:00:00Z\ntags: [wood]",
        "The one of old.",
    )
}

/// What the commit `step` changes, after those before it.
fn files(site: &Site, step: usize) -> Vec<(&'static str, Vec<u8>)> {
    let fourth = page(
        "title: Fourth\ndate: 2026-12-21T00:00:00Z\ncategories: [boats]\ntags: [new]",
        "With ![a new picture](/media/new.svg) and [the first](/2026/12/17/first/).",
    );
    let new = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    match step {
        1 => vec![
            (FOURTH, fourth.into_bytes()),
            ("media/new.svg", new.into()),
            (TEAM, edited(site, TEAM, "Ana and Bo.", "The crew.")),
        ],
        2 => vec![(
            OLD,
            edited(site, OLD, "title: Old", "title: Old\nslug: one"),
        )],
        3 => vec![
            (THIRD, edited(site, THIRD, "published", "draft")),
            (ABOUT, edited(site, ABOUT, "published", "draft")),
        ],
        4 => vec![
            (TERMS, edited(site, TERMS, "\"Boats\"", "\"Ships\"")),
            ("content/patterns/note.md", "A pattern.\n".into()),
            (
                FOURTH,
                (fourth + "\n<use-pattern name=\"note\" />\n").into_bytes(),
            ),
            ("media/boat.svg", "<svg/>".into()),
        ],
        _ => vec![(ABOUT, edited(site, ABOUT, "draft", "published"))],
    }
}

/// What visitors find in `all` after the commit `step`.
fn found_after(step: usize, all: &[(String, Reply)]) {
    let at = |address: &str| {
        all.iter()
            .find(|(one, _)| one == address)
            .map(|(_, reply)| reply)
    };
    let of = |address: &str| at(address).unwrap();
    let has = |address: &str, part: &str| of(address).text().contains(part);
    match step {
        1 => {
            assert_eq!(of("/2026/12/21/fourth/").status, 200);
            assert!(has("/", "Fourth") && has("/about/team/", "The crew"));
        }
        2 => {
            let moved = of("/2025/12/01/old/");
            let one = "/2025/12/01/one/";
            assert_eq!((moved.status, moved.header("location")), (301, Some(one)));
            assert!(has("/search/?q=one", one));
        }
        3 => {
            assert_eq!(of("/2026/12/19/third/").status, 404);
            // What is below a page that is gone has gone with it.
            assert_eq!(
                (of("/about/").status, of("/about/team/").status),
                (404, 404)
            );
            assert!(!has("/sitemap.xml", "/about/"));
        }
        4 => {
            assert!(has("/category/boats/", "Ships"));
            assert!(has("/2026/12/21/fourth/", "A pattern."));
            assert_eq!(of("/media/boat.svg").text(), "<svg/>");
        }
        _ => assert_eq!(of("/about/team/").status, 200),
    }
}

/// Acceptance scenarios 1 to 5, with each way in which a commit gets there.
#[test]
fn after_each_commit_it_answers_as_a_server_that_was_started_on_it() {
    let site = site_with(&test_site(), EACH);
    site.commit("main", &[(OLD, old().as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    let server = living(&site);
    let mut known = first();
    let mut before = everything(&server, &known);
    let ways = [Way::WhisperPull, Way::GitPull, Way::GitCommit];
    for (step, way) in (1..=5).zip(ways.into_iter().cycle()) {
        let files = files(&site, step);
        let files: Vec<(&str, &[u8])> = { files.iter() }
            .map(|(path, bytes)| (*path, bytes.as_slice()))
            .collect();
        let commit = bring(&site, way, &files);
        let line = taken_up(&server, &commit);
        let other = fresh(&site, &format!("site-{step}"));
        assert_eq!(other.report["commit"], commit);
        let fingerprint = other.report["fingerprint"].as_str().unwrap();
        assert!(
            line.contains(&format!("fingerprint={fingerprint}")),
            "{line}"
        );
        before = same((&server, &other), &mut known, &before);
        found_after(step, &before);
    }

    // Nobody was asked anything, and nothing failed.
    let log = server.log();
    assert_eq!(log.matches("a commit was taken up").count(), 5, "{log}");
    // It listens on this machine only, behind a proxy that says nothing. A busy computer can hold up a theme, which is
    // said and is no failure (AD-158).
    let expected = ["a trusted proxy does not say", "which is not its fault"];
    let mut bad = log
        .lines()
        .filter(|line| line.contains("WARN") || line.contains("ERROR"));
    assert!(
        bad.all(|line| expected.iter().any(|part| line.contains(part))),
        "{log}"
    );
    // Each has its own sitemap, and no more than that one.
    server.log_when(|_| writings(&server) > 5);
    assert_eq!(writings(&server), 6, "{log}");
    server.stop();
}

/// Commits that come faster than their sitemap is written: visitors get the one of the last, and none is written twice.
#[test]
fn the_sitemap_follows_the_last_of_many_commits() {
    let site = Site::new(ONE);
    let server = living(&site);
    let post = |number: usize| page("title: T\ndate: 2026-01-02T00:00:00Z", &number.to_string());
    for number in 0..10 {
        let path = format!("content/posts/p{number}.md");
        bring(&site, Way::GitPull, &[(&path, post(number).as_bytes())]);
    }
    let last = bring(
        &site,
        Way::GitPull,
        &[("content/posts/last.md", post(10).as_bytes())],
    );
    taken_up(&server, &last);
    let text = crawled(&server, "/sitemap.xml").text();
    assert_eq!(text.matches("/2026/01/02/").count(), 11, "{text}");
    let changes = server.log().matches("a commit was taken up").count();
    server.log_when(|_| writings(&server) > changes);
    assert!(writings(&server) <= changes + 1, "{}", server.log());
    server.stop();
}

/// What a plugin reads is what visitors see, at each moment.
#[test]
fn a_plugin_reads_the_new_content() {
    let package = built("rust", "content");
    let (site, first) = serving(&example(), &package, true);
    drop(first);
    let server = living(&site);
    let soup = "content/recipes/soup.md";
    let before = text(&at(&server, "item"));
    assert!(before.contains("Soup"), "{before}");
    let changed = edited(&site, soup, "title: Soup", "title: Stew");
    let commit = bring(&site, Way::WhisperPull, &[(soup, &changed)]);
    taken_up(&server, &commit);
    let after = text(&at(&server, "item"));
    assert_eq!(after, before.replacen("Soup", "Stew", 1));
    let shown = server.get("/recipes/soup/").text();
    assert!(shown.contains("content=\"Stew: Hot\""), "{shown}");
}

/// Several commits at once, of which only the last is served; one that changes no content; and what looks without news
/// do: nothing (acceptance scenario 6).
#[test]
fn what_is_not_new_costs_nothing() {
    let site = Site::new(ONE);
    let text = page("title: One\ndate: 2026-01-01T00:00:00Z", "One.");
    site.commit("main", &[("content/posts/one.md", text.as_bytes())]);
    let server = living(&site);
    assert_eq!(server.get("/2026/01/01/one/").status, 200);
    let index = || {
        let folder = site.work.join("site").join("index");
        let files = fs::read_dir(folder).unwrap().map(|file| {
            let file = file.unwrap();
            let changed = file.metadata().unwrap().modified().unwrap();
            (file.file_name(), changed)
        });
        files.collect::<BTreeSet<_>>()
    };
    // The sitemap is written after the start.
    crawled(&server, "/sitemap.xml");
    let before = index();
    // The remote has something new, which nobody pulled: five looks do not ask it.
    let two = page("title: Two\ndate: 2026-01-02T00:00:00Z", "Two.");
    let ahead = site.commit("main", &[("content/posts/two.md", two.as_bytes())]);
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!(server.get("/2026/01/02/two/").status, 404);
    assert_eq!(index(), before);
    assert_eq!(server.log().matches("taken up").count(), 0);

    for number in 0..5 {
        let title = format!("title: Two, {number}\ndate: 2026-01-02T00:00:00Z");
        site.commit(
            "main",
            &[("content/posts/two.md", page(&title, "2.").as_bytes())],
        );
    }
    let last = bring(&site, Way::GitPull, &[("README.md", b"Read me.\n")]);
    taken_up(&server, &last);
    assert!(server.get("/2026/01/02/two/").text().contains("Two, 4"));
    let log = server.log();
    assert_eq!(log.matches("taken up").count(), 1, "{log}");
    assert!(!log.contains(&ahead), "{log}");
}

/// Another program has the working copy of the repository locked. The commit is served all the same, and the copy
/// brought up to date once it can be.
#[test]
fn a_locked_working_copy_does_not_hold_the_content_up() {
    let site = Site::new(ONE);
    let server = living(&site);
    let origin = site.origin.display().to_string();
    let lock = site.repository().join(".git/index.lock");
    let to = |name: &str| {
        let text = page("title: One\ndate: 2026-01-01T00:00:00Z", name);
        let commit = site.commit("main", &[("content/posts/one.md", text.as_bytes())]);
        git(&site, &["fetch", "--quiet", &origin, "main"]);
        git(&site, &["update-ref", "refs/heads/main", &commit]);
        commit
    };
    fs::write(&lock, "").unwrap();
    let first = to("first");
    taken_up(&server, &first);
    assert!(server.get("/2026/01/01/one/").text().contains("first"));
    fs::remove_file(&lock).unwrap();
    let second = to("second");
    taken_up(&server, &second);
    let copy = site.repository().join("content/posts/one.md");
    assert!(fs::read_to_string(copy).unwrap().contains("second"));
}

/// A repository that cannot be opened is tried again with the next look.
#[test]
fn what_could_not_be_read_is_taken_up_later() {
    let site = Site::new(ONE);
    let server = living(&site);
    let git = site.repository().join(".git");
    let away = site.work.join("away");
    fs::rename(&git, &away).unwrap();
    server.log_with(&["a change could not be taken up, and is tried again"]);
    assert_eq!(server.get("/").status, 200);
    fs::rename(&away, &git).unwrap();
    let text = page("title: One\ndate: 2026-01-01T00:00:00Z", "One.");
    let commit = bring(
        &site,
        Way::WhisperPull,
        &[("content/posts/one.md", text.as_bytes())],
    );
    taken_up(&server, &commit);
    assert_eq!(server.get("/2026/01/01/one/").status, 200);
}
