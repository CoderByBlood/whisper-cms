//! What a theme costs visitors and a start, and that a bad one costs the others nothing
//! (specs/025-theme-runtime SC-001, SC-002, SC-008, SC-010, SC-011). The bounds of time are the spec's in builds without debug assertions and ten times
//! them otherwise. Unix only, as the site is that of `serve_timing`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Connection;
use testkit::packages::Package;

use crate::extensions::{Shop, acme, publishers};
use crate::sdk_serve::signed;
use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_with, usage};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};
use crate::starter::{build, project};
use crate::themes::{THEME, handling, only, theme};

/// What the answers to visitors may take.
const BOUND: Duration = Duration::from_millis(50);

/// The text of a `site.toml` that names the theme `id`.
fn naming(id: &str) -> String {
    site_toml(ONE).replace("[site]\n", &format!("[site]\ntheme = \"{id}\"\n"))
}

/// The text of a `site.toml` that names [`THEME`].
fn named() -> String {
    naming(THEME)
}

/// Installs `package`, signed, as the theme [`THEME`] of `site`.
fn install(site: &Site, package: &Package) {
    install_as(site, THEME, package, "\"log\"");
}

/// Installs `package`, signed, as the theme `id` of `site`, which has the capabilities `granted`.
pub fn install_as(site: &Site, id: &str, package: &Package, granted: &str) {
    // The posts were imported past the working copy, whose files the next commit has.
    let origin = &site.origin;
    site.git
        .run(origin, &["reset", "--hard", "--quiet"])
        .unwrap();
    let trusted = publishers(&[(id.split_once('/').unwrap().0, &acme())]);
    let grants =
        format!("schema = 1\nkind = \"grants\"\n\n[grants.\"{id}\"]\ncapabilities = [{granted}]\n");
    let files = package.files().iter();
    let files: Vec<(String, &[u8])> = files
        .map(|(path, bytes)| (format!("extensions/{id}/{path}"), bytes.as_slice()))
        .collect();
    let mut files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), *bytes))
        .collect();
    files.push(("policy/publishers.toml", trusted.as_bytes()));
    files.push(("policy/grants.toml", grants.as_bytes()));
    site.commit("main", &files);
}

/// SC-001: with the theme of the starter.
#[test]
fn fifty_visitors_are_shown_the_pages_of_the_starters_theme_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let shop = Shop::new();
    let folder = project(&shop, "theme", "rust");
    build(&shop, &folder);
    let id = "fixtures/starter-rust";
    let site = site_with(&naming(id), 10_000, 10);
    install_as(&site, id, &signed(&folder.join("package")), "\"log\"");
    let server = Serving::start(&site, &[]);
    for address in ["/", "/2026/01/01/p1/", "/tag/t1/"] {
        let page = server.get(address).text();
        assert!(page.contains("id=\"mode\""), "{address}: {page}");
    }
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    assert!(slow < BOUND * SLACK, "{slow:?}");
}

/// A theme with 100 templates and 100 assets of `bytes` bytes each, signed.
fn large(bytes: usize) -> Package {
    let mut package = theme(&["GET fallback"], &handling("unreachable"));
    for index in 0..99 {
        let text = format!("{{% extends \"page\" %}}{{# {index} #}}");
        package = package.with(&format!("templates/t{index}.html"), text.as_bytes());
    }
    for index in 0..100 {
        let text = format!("/* {index} {} */", "a".repeat(bytes));
        package = package.with(&format!("assets/a{index}.css"), text.as_bytes());
    }
    package.signed(&acme()).unwrap()
}

/// How long a server of `site` takes to start once the site is indexed, its report's state of the
/// theme, and its memory in kilobytes.
fn started(site: &Site) -> (Duration, String, u64) {
    Serving::start(site, &[]).kill();
    let begun = Instant::now();
    let server = Serving::start(site, &[]);
    let took = begun.elapsed();
    let state = server.report.get("theme").unwrap()["state"].as_str();
    let (memory, _) = usage(server.child.id());
    (took, state.unwrap().to_owned(), memory)
}

/// SC-008.
#[test]
fn a_server_with_a_theme_of_two_hundred_files_starts_in_a_second() {
    let _measuring = MEASURING.lock();
    let site = site_with(&named(), 1_000, 300);
    install(&site, &large(10_000));
    let (took, state, memory) = started(&site);
    println!("started in {took:?} with {memory} KB");
    assert_eq!(state, "active");
    assert!(took < Duration::from_secs(1) * SLACK, "{took:?}");
}

/// SC-010: a theme that is installed and not named takes no memory once it was checked.
#[test]
fn a_site_without_an_active_theme_holds_nothing_of_the_installed_ones() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 1_000, 300);
    let (bare, none, without) = started(&site);
    install(&site, &large(200_000));
    let (took, state, with) = started(&site);
    println!("started in {bare:?} with {without} KB, and in {took:?} with {with} KB");
    assert_eq!([none, state], ["none", "none"]);
    assert!(took < Duration::from_secs(1) * SLACK, "{took:?}");
    // The assets alone are 20 MB.
    assert!(with < without + 10 * 1024, "{without} KB, {with} KB");
}

/// SC-011.
#[test]
fn fifty_visitors_of_a_theme_that_always_fails_are_shown_everything_in_fifty_milliseconds() {
    let _measuring = MEASURING.lock();
    let site = site_with(&named(), 10_000, 10);
    install(&site, &only(&handling("unreachable")));
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report.get("theme").unwrap()["state"], "active");
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    assert!(slow < BOUND * SLACK, "{slow:?}");
}

/// SC-002. Quarantine ends the harm after five failures, so each way to fail has a server of its own.
#[test]
fn a_theme_that_does_harm_does_not_slow_media_and_health() {
    let _measuring = MEASURING.lock();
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
    assert!(slow < BOUND * SLACK, "{slow:?}");
}
