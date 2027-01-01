//! What a thousand commits leave behind (specs/039-live-content-updates SC-007, FR-023). Unix only, for `ps`.
#![cfg(unix)]

use std::thread;
use std::time::{Duration, Instant};

use crate::living::{go_to, prepared, taken_up};
use crate::measuring::{memory, post, site_with, size};
use crate::serving::Serving;
use crate::site_repository::{ONE, assert_status, site_toml};

/// SC-007, and FR-023 for the disk.
#[test]
fn a_thousand_commits_take_no_memory_and_no_space() {
    let site = site_with(&site_toml(ONE), 100, 1);
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, 1_000, |number| {
        let file = format!("v{number:03} ").repeat(20_000);
        // The first changes every post, so that the site has as much text after ten as after all.
        let changed = if number == 0 {
            0..100
        } else {
            number % 100..number % 100 + 1
        };
        let posts = changed.map(|at| post(at, number));
        posts.chain([("media/a.txt".to_owned(), file)]).collect()
    });
    let server = Serving::start(&site, &["--log", "info", "--minute", "10"]);
    let folder = site.work.join("site");
    let measured = |number: usize| {
        // What visitors read is prepared again after each commit.
        for index in 0..100 {
            assert_eq!(server.get(&format!("/2026/01/01/p{index}/")).status, 200);
        }
        assert!(
            server
                .get("/media/a.txt")
                .text()
                .starts_with(&format!("v{number:03} "))
        );
        thread::sleep(Duration::from_millis(500));
        let space = size(&folder.join("index")) + size(&folder.join("cache"));
        (memory(server.child.id()), space)
    };
    let mut after_ten = (0, 0);
    let began = Instant::now();
    for (number, commit) in commits.iter().enumerate() {
        go_to(&site, commit);
        taken_up(&server, commit);
        assert!(
            server
                .get("/media/a.txt")
                .text()
                .starts_with(&format!("v{number:03} "))
        );
        if number == 9 {
            after_ten = measured(number);
        }
    }
    let (memory, space) = measured(commits.len() - 1);
    println!(
        "{} commits in {:?}: from {} KB to {memory} KB, and from {} to {space} bytes",
        commits.len(),
        began.elapsed(),
        after_ten.0,
        after_ten.1
    );
    assert!(memory < after_ten.0 * 11 / 10, "{after_ten:?} {memory}");
    assert!(space < after_ten.1 * 11 / 10, "{after_ten:?} {space}");
}
