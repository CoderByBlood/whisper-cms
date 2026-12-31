//! The parts of reference tests that the reference machine does itself, beside a server or as one, while the visitors are
//! on another computer. `support/machine.rs` runs them there; nobody else does.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::io::Read as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::full_site::{EXTENSIONS, full_site};
use crate::sandbox_reference::attack;
use crate::serving::Serving;

/// Waits until the input ends, which is when the visitors are done.
fn until_the_visitors_are_done() {
    std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
}

#[test]
#[ignore = "the reference machine runs it for a test of `full_site_reference`"]
fn the_site_is_served_until_the_visitors_are_done() {
    let [visitor, listen] =
        ["FULL_SITE_FOR", "FULL_SITE_AT"].map(|name| std::env::var(name).unwrap());
    let (site, authority) = full_site(&visitor);
    let server = Serving::at(&site, &listen, &[]);
    let loaded = server.report["extensions"]["loaded"].as_array().unwrap();
    assert_eq!(loaded.len(), EXTENSIONS, "{loaded:?}");
    println!("SERVING {}", serde_json::Value::from(authority));
    until_the_visitors_are_done();
    let log = server.log();
    assert!(
        !log.contains("an invocation of an extension failed"),
        "{log}"
    );
}

#[test]
#[ignore = "the reference machine runs it for a test of `sandbox_reference`"]
fn extensions_attack_until_the_visitors_are_done() {
    let stopping = AtomicBool::new(false);
    println!("ATTACKING");
    let attacks = thread::scope(|scope| {
        let attacking = scope.spawn(|| attack(&stopping));
        until_the_visitors_are_done();
        stopping.store(true, Ordering::SeqCst);
        attacking.join().unwrap()
    });
    println!("{attacks} attacks meanwhile");
}
