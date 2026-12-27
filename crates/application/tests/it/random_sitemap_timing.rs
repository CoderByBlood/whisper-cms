//! The 10,000 sites of specs/038-sitemaps-discovery SC-001, and the 1,000 of SC-013. These are no measurements: they are
//! here because they need a release build, and run with the profile `timing`.

use std::thread;

use crate::random_sitemap::{compare, compare_filters, compare_lookups};

/// Gives `sites` seeds each to four threads, and asserts that `compare` found something in each.
fn in_four_parts(sites: u64, compare: impl Fn(u64) -> usize + Sync) {
    let compare = &compare;
    let addresses: Vec<usize> = thread::scope(|scope| {
        let parts: Vec<_> = (1..=4)
            .map(|part| {
                let seeds = (0..sites).map(move |at| part * 100_000 + at);
                scope.spawn(move || seeds.map(compare).sum())
            })
            .collect();
        let parts = parts.into_iter();
        parts.map(|part| part.join().unwrap_or_default()).collect()
    });
    // A failure in a thread gives none.
    assert!(
        addresses.iter().all(|addresses| *addresses > 0),
        "{addresses:?}"
    );
}

#[test]
fn ten_thousand_random_sitemaps_are_what_the_rules_say() {
    let sites = if cfg!(debug_assertions) { 25 } else { 2_500 };
    in_four_parts(sites, |seed| compare(seed).0);
}

#[test]
fn a_plugin_finds_nothing_hidden_in_a_thousand_random_sites() {
    let sites = if cfg!(debug_assertions) { 25 } else { 250 };
    in_four_parts(sites, |seed| compare_lookups(seed).0);
}

#[test]
fn a_filter_finds_nothing_hidden_in_a_thousand_random_sites() {
    let sites = if cfg!(debug_assertions) { 25 } else { 250 };
    in_four_parts(sites, |seed| compare_filters(seed).0);
}
