//! A server that ends while it takes up a commit, at whatever point, starts normally afterwards and serves a whole
//! commit (specs/039-live-content-updates SC-006, FR-022).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::thread;
use std::time::{Duration, Instant};

use crate::living::{go_to, prepared, taken_up};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// How many posts each commit changes: so few that they are written into the index there is.
const POSTS: usize = 50;

/// How many there are.
const ALL: usize = 200;

/// What the commit `number` has: all posts at first, and then some that differ, and a file.
fn files(number: usize) -> Vec<(String, String)> {
    let posts = if number == 0 { ALL } else { POSTS };
    let post = |post: usize| {
        let text = format!(
            "---\ntitle: Post {post} of v{number}\nauthor: ana\nstatus: published\n\
             date: 2026-01-02T00:00:00Z\ntags: [t]\n---\nIt is v{number}.\n"
        );
        (format!("content/posts/p{post}.md"), text)
    };
    let file = ("media/a.txt".to_owned(), format!("v{number}"));
    (0..posts).map(post).chain([file]).collect()
}

/// Ends servers of a site at `points` points of taking up a commit, spread over the whole time that it takes.
pub fn ended_at(points: usize) {
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, points + 2, files);
    let start = || Serving::start(&site, &["--log", "info", "--minute", "20"]);
    let [first, second, others @ ..] = commits.as_slice() else {
        return;
    };
    go_to(&site, first);
    let server = start();
    let began = Instant::now();
    go_to(&site, second);
    taken_up(&server, second);
    // Until the sitemap is written too.
    let whole = began.elapsed() + Duration::from_millis(50);
    server.kill();
    let mut seen = (0, 0);
    for (point, commit) in (2..).zip(others) {
        let server = start();
        let after = whole * u32::try_from(point - 2).unwrap() / u32::try_from(points).unwrap();
        go_to(&site, commit);
        thread::sleep(after);
        server.kill();
        let server = start();
        assert_eq!(
            server.report.get("commit").unwrap(),
            commit.as_str(),
            "after {after:?}"
        );
        if server.report.get("index").unwrap() == "reused" {
            seen.0 += 1;
        } else {
            seen.1 += 1;
        }
        let version = format!("v{point}");
        for post in (0..POSTS).step_by(7).chain([POSTS - 1]) {
            let page = server.get(&format!("/2026/01/02/p{post}/")).text();
            let is_whole = page.contains(&format!("Post {post} of {version}"))
                && page.contains(&format!("It is {version}."));
            assert!(is_whole, "after {after:?}: {page}");
        }
        assert_eq!(server.get("/media/a.txt").text(), version);
        assert!(
            server
                .get(&format!("/2026/01/02/p{}/", ALL - 1))
                .text()
                .contains("of v0")
        );
        assert!(!server.log().contains("ERROR"), "{}", server.log());
        server.kill();
    }
    println!(
        "{} were ended after the index had the commit, {} before; it takes {whole:?}",
        seen.0, seen.1
    );
    assert!(seen.1 > 0 && seen.0 + seen.1 == points, "{seen:?}");
}

#[test]
fn a_server_ended_while_it_takes_up_a_commit_serves_a_whole_one_afterwards() {
    ended_at(10);
}
