//! What memory calls to services take (specs/028-outbound-network SC-002). Unix only, for `ps`.
#![cfg(unix)]

use crate::misbehaving::{read_pages, sites};

/// The most memory in kilobytes that calls to services take (specs/028-outbound-network research R11).
const CALLS: u64 = 56 * 1024;

/// The part of SC-002 on the memory of the server.
#[test]
fn services_that_misbehave_take_little_memory() {
    let (granted, refused, _services) = sites();
    let (_, without) = read_pages(&refused);
    let (_, with) = read_pages(&granted);
    println!("at most {with} KB, and {without} KB without their calls");
    let more = with.saturating_sub(without);
    assert!(more < CALLS, "{more} KB");
}
