//! What a theme costs visitors and a start, and that a bad one costs the others nothing (specs/025-theme-runtime
//! SC-001, SC-002, SC-008, SC-010, SC-011). Unix only, as `measuring` is.
#![cfg(unix)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Connection;

use crate::extensions::acme;
use crate::large_theme::{install, large, named, started};
use crate::measuring::{fifty_visitors, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};
use crate::themes::{handling, only, theme};

/// What the answers to visitors may take.
const BOUND: Duration = Duration::from_millis(50);

/// SC-008.
#[test]
fn a_server_with_a_theme_of_two_hundred_files_starts_in_a_second() {
    let site = site_with(&named(), 1_000, 300);
    install(&site, &large(10_000));
    let (took, state, memory) = started(&site);
    println!("started in {took:?} with {memory} KB");
    assert_eq!(state, "active");
    assert!(took < Duration::from_secs(1), "{took:?}");
}

/// SC-010: a theme that is installed and not named.
#[test]
fn a_site_without_an_active_theme_starts_in_a_second() {
    let site = site_with(&site_toml(ONE), 1_000, 300);
    install(&site, &large(200_000));
    let (took, state, _) = started(&site);
    println!("started in {took:?}");
    assert_eq!(state, "none");
    assert!(took < Duration::from_secs(1), "{took:?}");
}

/// SC-011.
#[test]
fn fifty_visitors_of_a_theme_that_always_fails_are_shown_everything_in_fifty_milliseconds() {
    let site = site_with(&named(), 10_000, 10);
    install(&site, &only(&handling("unreachable")));
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report.get("theme").unwrap()["state"], "active");
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    assert!(slow < BOUND, "{slow:?}");
}

/// SC-002. Quarantine ends the harm after five failures, so each way to fail has a server of its own.
#[test]
fn a_theme_that_does_harm_does_not_slow_media_and_health() {
    let mut times = Vec::new();
    for body in ["(loop br 0)", "unreachable"] {
        let site = site_with(&named(), 1_000, 10);
        let package = theme(&["GET fallback"], &handling(body));
        install(&site, &package.signed(&acme()).unwrap());
        let server = Serving::start(&site, &[]);
        let address = server.address;
        let harmed = AtomicBool::new(false);
        thread::scope(|scope| {
            for visitor in 0..16 {
                let harmed = &harmed;
                scope.spawn(move || {
                    let mut ask = over(Connection::open(address).unwrap(), 1_000 + visitor);
                    for index in 0..200 {
                        let target = format!("/2026/01/01/p{index}/");
                        assert_eq!(ask(&target).status, 200);
                    }
                    harmed.store(true, Ordering::SeqCst);
                });
            }
            let mut ask = over(Connection::open(address).unwrap(), 0);
            let mut count = 0;
            while !harmed.load(Ordering::SeqCst) || count < 200 {
                let target = ["/media/picture.jpg", "/_whisper/health"][count % 2];
                let started = Instant::now();
                assert_eq!(ask(target).status, 200, "{target}");
                times.push(started.elapsed());
                count += 1;
                thread::sleep(Duration::from_millis(5));
            }
        });
    }
    times.sort();
    let slow = times.get(times.len() * 95 / 100).copied().unwrap();
    println!("95 % of {} answers within {slow:?}", times.len());
    assert!(slow < BOUND, "{slow:?}");
}
