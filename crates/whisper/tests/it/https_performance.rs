//! What `whisper serve` takes over HTTPS while it idles, for each visitor, and under attack
//! (specs/019-ingress-controller SC-004, SC-010, SC-013). Unix only, for `ps`.
#![cfg(unix)]

use std::thread;
use std::time::Duration;

use testkit::http::Connection;

use crate::encrypted::{Encrypted, HOST, attacks, during};
use crate::measuring::{ONE_EACH, a_million_visitors, fifty_visitors};

/// The most memory that an attack or a million visitors may add, in kilobytes.
const MORE: u64 = 16 * 1024;

#[test]
fn an_idle_server_takes_little_memory() {
    let site = Encrypted::new("", 1_000, 300);
    for round in 0..10 {
        let (mut first, mut second) = (site.http1(round), site.http2(round));
        for index in 0..50 {
            let target = format!("/2026/01/01/p{}/", round * 50 + index);
            assert_eq!(first.ask(&target).status, 200);
            assert_eq!(second.ask(&target).status, 200);
        }
    }
    thread::sleep(Duration::from_secs(1));
    let memory = site.memory();
    println!("idle with {memory} KB");
    assert!(memory < 50 * 1024, "{memory} KB");
}

#[test]
fn a_million_visitors_take_little_memory_over_https() {
    let site = Encrypted::new(ONE_EACH, 10, 1);
    let client = site.client("http/1.1");
    let address = site.server.address;
    a_million_visitors(&site.server, || {
        Connection::encrypted(address, HOST, &client).unwrap()
    });
}

/// SC-013.
#[test]
fn no_attack_takes_much_memory() {
    let site = Encrypted::new("", 10_000, 10);
    // What fifty visitors take by themselves.
    let _ = fifty_visitors(|visitor| site.http2(visitor));
    for (round, attack) in attacks().into_iter().enumerate() {
        let before = site.memory();
        // Others each time, as each has an allowance.
        let (memory, connections) = during(&site, &attack, || {
            let _ = fifty_visitors(|visitor| site.http2((round + 1) * 50 + visitor));
            site.memory()
        });
        println!(
            "{}: from {before} KB to {memory} KB; {connections} connections",
            attack.name
        );
        assert!(
            memory < before + MORE,
            "{}: {before} KB, {memory} KB",
            attack.name
        );
    }
}
