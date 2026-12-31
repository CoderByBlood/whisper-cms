//! What is left of the instances before a hundred swaps (specs/040-blue-green-swaps SC-008). Unix only, for `ps`.
#![cfg(unix)]

use std::thread;
use std::time::Duration;

use crate::living::{QUIETLY, go_to, prepared, swapped, titled};
use crate::measuring::{memory, site_with, size};
use crate::serving::Serving;
use crate::site_repository::{ONE, assert_status, site_toml};

/// SC-008.
#[test]
fn a_hundred_swaps_leave_no_memory_and_no_space_behind() {
    let site = site_with(&site_toml(ONE), 1_000, 1);
    assert_status(&site.pull(&[]), 0);
    let commits = prepared(&site, 100, |number| {
        vec![titled(&format!("Title {number:03}"), "")]
    });
    let server = Serving::start(&site, &QUIETLY);
    let folder = site.work.join("site");
    let measured = || {
        for index in 0..100 {
            let page = server.get(&format!("/2026/01/01/p{index}/"));
            assert_eq!(page.status, 200);
        }
        thread::sleep(Duration::from_secs(1));
        let space = size(&folder.join("index")) + size(&folder.join("cache"));
        (memory(server.child.id()), space)
    };
    let mut first = (0, 0);
    for (number, commit) in commits.iter().enumerate() {
        go_to(&site, commit);
        swapped(&server, commit);
        if number == 0 {
            first = measured();
        }
    }
    let last = measured();
    println!(
        "{} swaps: from {first:?} to {last:?} (KB, bytes)",
        commits.len()
    );
    assert!(last.0 < first.0 * 11 / 10, "{first:?} {last:?}");
    assert!(last.1 < first.1 * 11 / 10, "{first:?} {last:?}");
}
