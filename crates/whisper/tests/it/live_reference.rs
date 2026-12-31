//! How fast a server takes up commits, what visitors notice of it, and what looking for them costs
//! (specs/039-live-content-updates SC-002, SC-003, SC-008). Unix only, for `ps`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{fs, thread};

use testkit::http::Connection;

use crate::living::{go_to, living, prepared};
use crate::measuring::{fifty_visitors, over, post, site_with, usage};
use crate::serving::Serving;
use crate::site_repository::{ONE, assert_status, site_toml};

/// The processor time that the process `id` has used, as exactly as the system tells it.
fn processor_time(id: u32) -> Duration {
    // Linux: hundredths of a second in the fields 14 and 15, counted after the name, which is in parentheses.
    if let Ok(stat) = fs::read_to_string(format!("/proc/{id}/stat")) {
        let fields = stat.rsplit(')').next().unwrap().split_whitespace();
        let used: u64 = fields
            .skip(11)
            .take(2)
            .map(|part| part.parse::<u64>().unwrap())
            .sum();
        return Duration::from_millis(used * 10);
    }
    // macOS: minutes, seconds, and hundredths.
    let (_, time) = usage(id);
    let seconds = time
        .split(':')
        .fold(0.0, |all, part| all * 60.0 + part.parse::<f64>().unwrap());
    Duration::from_secs_f64(seconds)
}

/// SC-002: from the moment at which the branch is there until a visitor sees it.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn a_changed_post_or_page_of_ten_thousand_is_visible_in_five_seconds() {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    assert_status(&site.pull(&[]), 0);
    let page = |version: usize| {
        let text = format!(
            "---\ntitle: About v{version}\nauthor: ana\nstatus: published\n---\nThis is v{version}.\n"
        );
        ("content/pages/about.md".to_owned(), text)
    };
    let commits = prepared(&site, 7, |number| match number {
        // A new page, a post in the middle, the page, the last post, and a term with 200 posts.
        0 | 2 => vec![page(number)],
        1 => vec![post(5_000, number)],
        3 => vec![post(9_999, number)],
        4 => vec![(
            "content/taxonomies/tags.toml".to_owned(),
            "[[terms]]\npath = \"t1\"\nname = \"Tag v4\"\n".to_owned(),
        )],
        5 => (0..20)
            .map(|post_number| post(post_number, number))
            .collect(),
        _ => vec![("media/a.txt".to_owned(), "v6".to_owned())],
    });
    let server = living(&site);
    let at = [
        "/about/",
        "/2026/01/01/p5000/",
        "/about/",
        "/2026/01/01/p9999/",
        "/tag/t1/",
        "/2026/01/01/p19/",
        "/media/a.txt",
    ];
    let mut slowest = Duration::ZERO;
    for (number, (commit, at)) in commits.iter().zip(at).enumerate() {
        go_to(&site, commit);
        let began = Instant::now();
        let version = format!("v{number}");
        while !server.get(at).text().contains(&version) {
            assert!(
                began.elapsed() < Duration::from_secs(60),
                "{}",
                server.log()
            );
            thread::sleep(Duration::from_millis(10));
        }
        let took = began.elapsed();
        println!("commit {number} is visible after {took:?}");
        slowest = slowest.max(took);
    }
    assert!(slowest < Duration::from_secs(5), "{slowest:?}");
}

/// SC-003: 50 visitors, while there is a commit each second.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn fifty_visitors_are_answered_in_fifty_milliseconds_while_commits_are_taken_up() {
    let site = site_with(&site_toml(ONE), 10_000, 10);
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, 60, |number| {
        (0..3)
            .map(|at| post((number * 977 + at) % 10_000, number))
            .collect()
    });
    let server = living(&site);
    let visited = AtomicBool::new(false);
    let slow = thread::scope(|scope| {
        scope.spawn(|| {
            for commit in &commits {
                if visited.load(Ordering::SeqCst) {
                    break;
                }
                go_to(&site, commit);
                thread::sleep(Duration::from_secs(1));
            }
        });
        let began = Instant::now();
        let mut slow = Duration::ZERO;
        // Each checks the status of its answers. A round takes less than one commit does.
        for round in 0.. {
            let visitor_of = |visitor| {
                over(
                    Connection::open(server.address).unwrap(),
                    round * 50 + visitor,
                )
            };
            slow = slow.max(fifty_visitors(visitor_of));
            if began.elapsed() > Duration::from_secs(12) {
                break;
            }
        }
        visited.store(true, Ordering::SeqCst);
        slow
    });
    let taken = server.log().matches("a commit was taken up").count();
    println!("{taken} commits were taken up; 95 % of the answers in each round within {slow:?}");
    assert!(taken >= 5, "{taken}: {}", server.log());
    assert!(slow < Duration::from_millis(50), "{slow:?}");
}

/// SC-008. It looks sixty times as often as it does without being told, which uses sixty times as much.
#[test]
fn looking_for_nothing_new_costs_next_to_nothing() {
    let site = site_with(&site_toml(ONE), 1_000, 10);
    Serving::start(&site, &[]).kill();
    let server = Serving::start(&site, &["--minute", "1000"]);
    thread::sleep(Duration::from_secs(1));
    let before = processor_time(server.child.id());
    let idle = Duration::from_secs(10);
    thread::sleep(idle);
    let used = processor_time(server.child.id()).saturating_sub(before);
    println!("ten looks in {idle:?} used {used:?}");
    // The clocks tell hundredths of a second.
    assert!(used <= idle / 200 + Duration::from_millis(10), "{used:?}");
}
