//! Random sites and searches: each is answered as a plain comparison of the visible items says, and hidden
//! items change nothing (specs/030-site-search SC-007).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::Cell;
use std::fs;
use std::ops::Range;

use adapter_index::SiteIndex;
use domain::configuration::TimeZoneName;
use testkit::conformance::index_search::check_hidden;
use testkit::content::{SAMPLE_ZONE, sample_custom_items, sample_indexed_items};

/// How many searches a site is asked: to make its index takes longer than all of them.
pub const EACH: usize = 50;

/// Checks the sites of `seeds`, and gives how many searches of them find something.
pub fn compare(seeds: Range<u64>) -> usize {
    let scratch = tempfile::tempdir().unwrap();
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let items = [sample_indexed_items(), sample_custom_items()].concat();
    let finding = seeds.map(|seed| {
        let folder = scratch.path().join(seed.to_string());
        let made = Cell::new(0_u32);
        let fresh = || {
            made.set(made.get() + 1);
            SiteIndex::new(folder.join(made.get().to_string()))
        };
        let found = check_hidden(fresh, &items, &zone, (seed, EACH));
        assert_eq!(found.as_ref().err(), None, "{seed}");
        fs::remove_dir_all(&folder).unwrap();
        found.unwrap()
    });
    finding.sum()
}

#[test]
fn hidden_items_change_nothing_about_a_search() {
    let finding = compare(0..8);
    assert!(finding > 60, "{finding}");
}
