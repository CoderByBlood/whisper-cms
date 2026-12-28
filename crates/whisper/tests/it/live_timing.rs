//! How fast a server takes up commits, and what visitors notice of it (specs/039-live-content-updates SC-002 to SC-004,
//! SC-006 to SC-008). The bounds are the spec's in builds without debug assertions, and ten times them otherwise. Unix
//! only, for `ps`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Connection;

use crate::default_theme::add_to;
use crate::live_interrupt::ended_at;
use crate::living::{go_to, living, prepared, taken_up};
use crate::menu_pages::change;
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with, usage};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

/// Fewer of what is only to be seen often enough in a build that is measured.
const SHARE: usize = if cfg!(debug_assertions) { 20 } else { 1 };

/// The file of the post `number` of [`site_with`], whose title has `version`.
fn post(number: usize, version: usize) -> (String, String) {
    let body = "A line of the body of a post, long enough to give it some weight.\n".repeat(150);
    let text = format!(
        "+++\ntitle = \"Post {number} v{version}\"\nauthor = \"ana\"\nstatus = \"published\"\n\
         date = 2026-01-01T00:00:00Z\ntags = [\"t{}\"]\n+++\nThis is v{version}.\n{body}",
        number % 50
    );
    (format!("content/posts/p{number}.md"), text)
}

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
fn a_changed_post_or_page_of_ten_thousand_is_visible_in_five_seconds() {
    let _measuring = MEASURING.lock();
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
    assert!(slowest < Duration::from_secs(5) * SLACK, "{slowest:?}");
}

/// SC-003: 50 visitors, while there is a commit each second.
#[test]
fn fifty_visitors_are_answered_in_fifty_milliseconds_while_commits_are_taken_up() {
    let _measuring = MEASURING.lock();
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
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// The versions that `text` names, as `v` and a number at a time, each once.
pub fn versions(text: &str) -> Vec<&str> {
    let mut found: Vec<&str> = text
        .split(|sign: char| !sign.is_ascii_alphanumeric())
        .filter(|word| {
            let number = word.strip_prefix("version");
            number.is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// SC-004: every commit changes all that names its version, so an answer with two of them mixes two commits.
#[test]
fn no_answer_of_a_hundred_thousand_mixes_two_commits() {
    let _measuring = MEASURING.lock();
    let requests = 100_000 / SHARE;
    let site = Site::new(ONE);
    add_to(&site);
    let regions =
        "\n[regions]\nsidebar = [{ widget = \"recent-posts\" }, { widget = \"categories\" }]\n";
    change(&site, |settings| format!("{settings}{regions}"));
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, 1_000 / SHARE, |number| {
        let post = |at: usize| {
            let text = format!(
                "---\ntitle: Post {at} version{number}\nauthor: ana\nstatus: published\ndate: 2026-01-0{}T00:00:00Z\n\
                 categories: [c]\nexcerpt: In short version{number}\n---\nIt is version{number}.\n",
                at + 1
            );
            (format!("content/posts/p{at}.md"), text)
        };
        let term = format!("[[terms]]\npath = \"c\"\nname = \"Name version{number}\"\n");
        let terms = ("content/taxonomies/categories.toml".to_owned(), term);
        let file = (
            "media/a.txt".to_owned(),
            format!("version{number} ").repeat(1_000),
        );
        (0..5).map(post).chain([terms, file]).collect()
    });
    go_to(&site, &commits[0]);
    let server = Serving::start(&site, &["--log", "info", "--minute", "20"]);
    let targets = [
        "/",
        "/2026/01/02/p1/",
        "/feed/",
        "/category/c/",
        "/media/a.txt",
        "/search/?q=version",
        "/2026/01/",
    ];
    let (done, stopped) = (AtomicUsize::new(0), AtomicBool::new(false));
    let seen = thread::scope(|scope| {
        let visitors: Vec<_> = (0..8)
            .map(|visitor| {
                let (server, done) = (&server, &done);
                scope.spawn(move || {
                    let mut seen = std::collections::BTreeSet::new();
                    let mut at = 0;
                    while done.fetch_add(100, Ordering::SeqCst) < requests {
                        // No visitor asks more than is allowed.
                        at += 1;
                        let mut ask = over(
                            Connection::open(server.address).unwrap(),
                            visitor * 100_000 + at,
                        );
                        for request in 0..100 {
                            let target = targets[(request + visitor) % targets.len()];
                            let reply = ask(target);
                            let text = reply.text();
                            let versions = versions(&text);
                            assert_eq!(reply.status, 200, "{target}: {text}");
                            assert_eq!(versions.len(), 1, "{target} has {versions:?}: {text}");
                            seen.extend(versions.into_iter().map(str::to_owned));
                        }
                    }
                    seen
                })
            })
            .collect();
        scope.spawn(|| {
            for commit in commits.iter().skip(1) {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                go_to(&site, commit);
                thread::sleep(Duration::from_millis(50));
            }
        });
        let seen = visitors
            .into_iter()
            .flat_map(|visitor| visitor.join().unwrap());
        let seen: std::collections::BTreeSet<_> = seen.collect();
        stopped.store(true, Ordering::SeqCst);
        seen
    });
    println!("{requests} answers of {} commits", seen.len());
    assert!(seen.len() >= 20, "{seen:?}");
}

/// All bytes of the files in `folder`.
pub fn size(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let sizes = entries.map(|entry| {
        let path = entry.path();
        if path.is_dir() {
            size(&path)
        } else {
            // It may be tidied away meanwhile.
            entry.metadata().map_or(0, |metadata| metadata.len())
        }
    });
    sizes.sum()
}

/// The kilobytes that the process `id` keeps from others. On macOS `ps` also counts what the process has given back and
/// the system has not taken yet, which only says how much it once had, so the system is asked for the rest.
pub fn memory(id: u32) -> u64 {
    if !cfg!(target_os = "macos") {
        return usage(id).0;
    }
    let shown = Command::new("vmmap")
        .args(["--summary", &id.to_string()])
        .output();
    let text = crate::process::text(&shown.unwrap().stdout);
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("Physical footprint:"));
    let megabytes = line.unwrap().trim().strip_suffix('M').unwrap();
    // It has one digit after the point.
    let tenths: u64 = megabytes.replace('.', "").parse().unwrap();
    tenths * 1024 / 10
}

/// SC-007, and FR-023 for the disk.
#[test]
fn a_thousand_commits_take_no_memory_and_no_space() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 100, 1);
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, 1_000 / SHARE.min(5), |number| {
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

/// SC-008. It looks sixty times as often as it does without being told, which uses sixty times as much.
#[test]
fn looking_for_nothing_new_costs_next_to_nothing() {
    let _measuring = MEASURING.lock();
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

/// SC-006.
#[test]
fn a_server_ended_at_a_hundred_points_serves_a_whole_commit_afterwards() {
    let _measuring = MEASURING.lock();
    ended_at(100 / SHARE.min(10));
}
