//! Ten thousand notices that nobody proves, or that are too large, take no memory (specs/039-live-content-updates
//! SC-011, FR-006). Unix only, for `ps`.
#![cfg(unix)]

use std::thread;

use domain::notice::NoticeSender;

use crate::live_notice::{SECRET, notify};
use crate::measuring::memory;
use crate::notices::{noticed, ten_thousand};

#[test]
fn ten_thousand_notices_without_a_proof_take_no_memory() {
    let (_site, _remote, server) = noticed();
    let first = memory(server.child.id());
    ten_thousand(&server);

    // Four of the largest at once, which are right, take none either.
    let large = vec![b' '; 25 * 1024 * 1024];
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let status = notify(&server, NoticeSender::Github, SECRET, &large).status;
                assert_eq!(status, 202);
            });
        }
    });
    let last = memory(server.child.id());
    println!("memory: {first} KB, and {last} KB afterwards");
    assert!(last < first + 10 * 1024, "{first} KB, {last} KB");
}
