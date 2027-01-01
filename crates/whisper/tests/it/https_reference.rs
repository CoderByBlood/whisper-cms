//! How soon `whisper serve` answers over HTTPS, also under attack (specs/019-ingress-controller SC-010, SC-013).
#![cfg(unix)]

use std::time::Duration;

use crate::encrypted::{Encrypted, attacks, during};
use crate::measuring::fifty_visitors;

#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn fifty_visitors_are_answered_in_fifty_milliseconds_with_both_protocols() {
    let site = Encrypted::new("", 10_000, 10);
    let first = fifty_visitors(|visitor| site.http1(visitor));
    assert!(first < Duration::from_millis(50), "{first:?}");
    let second = fifty_visitors(|visitor| site.http2(visitor));
    assert!(second < Duration::from_millis(50), "{second:?}");
    println!("HTTP/1.1 {first:?}, HTTP/2 {second:?}");
}

/// SC-013.
#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn no_attack_slows_the_others() {
    let site = Encrypted::new("", 10_000, 10);
    for (round, attack) in attacks().into_iter().enumerate() {
        // Others each time, as each has an allowance.
        let (slow, connections) = during(&site, &attack, || {
            fifty_visitors(|visitor| site.http2(round * 50 + visitor))
        });
        println!("{}: {slow:?}; {connections} connections", attack.name);
        assert!(
            slow < Duration::from_millis(50),
            "{}: {slow:?}",
            attack.name
        );
    }
}
