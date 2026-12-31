//! What memory running extensions takes (specs/021-extension-sandbox-host SC-002, SC-005). Unix only, for `ps`.
#![cfg(unix)]

use std::thread;
use std::time::Duration;

use crate::many_extensions::{MANY, install, kept_by, loaded, ordinary, random, start};
use crate::measuring::{site_with, usage};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

/// SC-002.
#[test]
fn a_million_random_modules_take_little_memory() {
    let _ = random();
    let (memory, _) = usage(std::process::id());
    println!("{memory} KB after a million random modules");
    assert!(memory < 512 * 1024, "{memory} KB");
}

/// The memory in kilobytes of an idle server of a site of 1,000 posts with `modules`.
fn idle(modules: &[Vec<u8>]) -> u64 {
    let site = site_with(&site_toml(ONE), 1_000, 10);
    install(&site, modules);
    let _ = start(&site);
    let server = Serving::start(&site, &[]);
    assert_eq!(loaded(&server), modules.len(), "{}", server.report);
    thread::sleep(Duration::from_secs(2));
    usage(server.child.id()).0
}

/// SC-005: what each extension adds, measured with 20 more of them. What the checks at a start worked
/// with comes once, however many there are: the system's allocator may keep it for the process.
#[test]
fn loaded_extensions_take_little_memory() {
    const ONCE: u64 = 16 * 1024;
    let (some, twice) = (ordinary(MANY), ordinary(2 * MANY));
    let bytes = |modules: &[Vec<u8>]| modules.iter().map(Vec::len).sum::<usize>();
    let (plain, extended, more) = (idle(&[]), idle(&some), idle(&twice));
    println!(
        "idle: {plain} KB, with {MANY} extensions {extended} KB, with twice as many {more} KB"
    );
    assert!(plain < 50 * 1024, "{plain} KB");
    let allowed = kept_by(MANY, bytes(&twice) - bytes(&some));
    assert!(more < extended + allowed, "more than {allowed} KB");
    let allowed = kept_by(MANY, bytes(&some)) + ONCE;
    assert!(extended < plain + allowed, "more than {allowed} KB");
}
