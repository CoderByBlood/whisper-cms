//! The 10,000 random sites of specs/031-feeds SC-004. This is no measurement: it is here because it needs
//! a release build, and runs with the profile `timing`.

use std::thread;

use testkit::fakes::FakeFeedMarkup;
use testkit::random_feeds::{Compared, compare};

use crate::random_feeds::themes;

#[test]
fn of_ten_thousand_random_sites_every_feed_is_as_it_must_be() {
    let each: u64 = if cfg!(debug_assertions) { 20 } else { 2_500 };
    let found = thread::scope(|scope| {
        let parts: Vec<_> = (0..4)
            .map(|part| {
                scope.spawn(move || {
                    let first = 1_000 + part * each;
                    compare(&themes(), &FakeFeedMarkup, first..first + each)
                })
            })
            .collect();
        let parts = parts.into_iter().map(|part| part.join().unwrap().unwrap());
        parts.fold(Compared::default(), Compared::and)
    });
    let sites = usize::try_from(4 * each).unwrap();
    assert!(found.feeds > sites / 2, "{found:?}");
}
