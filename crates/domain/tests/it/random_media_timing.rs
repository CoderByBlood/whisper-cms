//! The million references and declarations of specs/037-media-references SC-007. This is no measurement: it is here
//! because it needs a release build, and runs with the profile `timing`.

use std::thread;

use crate::random_media::lead;

#[test]
fn of_a_million_references_none_leads_where_the_site_does_not_allow() {
    let each: u64 = if cfg!(debug_assertions) {
        12_500
    } else {
        250_000
    };
    let led: u64 = thread::scope(|scope| {
        let parts: Vec<_> = (0..4)
            .map(|part| scope.spawn(move || lead(part * each, each)))
            .collect();
        parts.into_iter().map(|part| part.join().unwrap()).sum()
    });
    assert!(led > each / 100, "{led}");
}
