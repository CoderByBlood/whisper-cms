//! What `whisper serve` takes while it idles (specs/018-server-runtime SC-005), and to remember visitors
//! (specs/019-ingress-controller SC-004). Unix only, for `ps`.
#![cfg(unix)]

use std::thread;
use std::time::Duration;

use testkit::http::Connection;

use crate::measuring::{ONE_EACH, a_million_visitors, memory, site, site_with, usage};
use crate::serving::Serving;
use crate::site_repository::{ONE, site_toml};

#[test]
fn a_site_of_a_thousand_posts_idles_in_little_memory() {
    let site = site(1_000, 300);
    Serving::start(&site, &[]).kill();
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report.get("index").unwrap(), "reused");

    // After some visits.
    for index in 0..1_000 {
        let reply = server.get(&format!("/2026/01/01/p{index}/"));
        assert_eq!(reply.status, 200);
    }
    thread::sleep(Duration::from_secs(1));
    let (_, before) = usage(server.child.id());
    thread::sleep(Duration::from_secs(5));
    let (_, after) = usage(server.child.id());
    let memory = memory(server.child.id());
    println!("idle with {memory} KB");
    assert_eq!(before, after, "it uses processor time while idle");
    assert!(memory < 50 * 1024, "{memory} KB");
}

/// What specs/019-ingress-controller SC-004 asks for, with a limit that makes the server remember
/// each visitor for a minute.
#[test]
fn a_million_visitors_take_little_memory() {
    let site = site_with(&(site_toml(ONE) + ONE_EACH), 10, 1);
    let server = Serving::start(&site, &[]);
    let address = server.address;
    a_million_visitors(&server, || Connection::open(address).unwrap());
}
