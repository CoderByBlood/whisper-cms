//! How soon a change of the configuration is in force, and how visitors are answered meanwhile
//! (specs/040-blue-green-swaps SC-003, SC-004). Unix only, as `measuring` is.
#![cfg(unix)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Connection;

use crate::living::{Done, QUIETLY, go_to, prepared, titled};
use crate::measuring::{fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, assert_status, site_toml};

/// SC-003: from the moment at which the branch is there until a visitor sees it.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn a_change_of_the_configuration_of_ten_thousand_posts_is_soon_in_force() {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    assert_status(&site.pull(&[]), 0);
    let moved = "\n[permalinks]\nposts = \"/{slug}/\"\n";
    let commits = prepared(&site, 3, |number| {
        vec![match number {
            0 => titled("Second", ""),
            1 => titled("Second", moved),
            _ => titled("Third", moved),
        }]
    });
    let server = Serving::start(&site, &QUIETLY);
    let mut took = Vec::new();
    for (commit, (at, shows)) in
        commits
            .iter()
            .zip([("/", "Second"), ("/p9999/", "Post 9999"), ("/", "Third")])
    {
        go_to(&site, commit);
        let began = Instant::now();
        while !server.get(at).text().contains(shows) {
            assert!(began.elapsed() < Duration::from_mins(2), "{}", server.log());
            thread::sleep(Duration::from_millis(10));
        }
        took.push(began.elapsed());
    }
    println!("a title, all addresses, and a title again were in force after {took:?}");
    for (took, seconds) in took.into_iter().zip([10, 60, 10]) {
        assert!(took < Duration::from_secs(seconds), "{took:?}");
    }
}

/// SC-004: 50 visitors, while one instance after the other is made.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn fifty_visitors_are_answered_in_fifty_milliseconds_while_instances_are_made() {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    assert_status(&site.pull(&[]), 0);
    // Limits of the text in listings concern every post, so the index is made anew.
    let commits = prepared(&site, 40, |number| {
        let limits = format!("\n[feeds]\nentries = {}\n", 10 + number % 2);
        vec![titled(&format!("Title {number}"), &limits)]
    });
    let server = Serving::start(&site, &QUIETLY);
    let visited = AtomicBool::new(false);
    let slow = thread::scope(|scope| {
        scope.spawn(|| {
            for commit in &commits {
                if visited.load(Ordering::SeqCst) {
                    break;
                }
                go_to(&site, commit);
                thread::sleep(Duration::from_millis(500));
            }
        });
        let finished = Done(&visited);
        let began = Instant::now();
        let mut slow = Duration::ZERO;
        for round in 0.. {
            let visitor_of = |visitor| {
                let connection = Connection::open(server.address).unwrap();
                over(connection, round * 50 + visitor)
            };
            slow = slow.max(fifty_visitors(visitor_of));
            if began.elapsed() > Duration::from_secs(12) {
                break;
            }
        }
        drop(finished);
        slow
    });
    let swaps = server.log().matches("the new instance serves").count();
    println!("{swaps} swaps; 95 % of the answers in each round within {slow:?}");
    assert!(swaps >= 5, "{swaps}: {}", server.log());
    assert!(slow < Duration::from_millis(50), "{slow:?}");
}
