//! The largest body takes no time out of proportion to its size (SC-005, research R1). It is too large for its instructions
//! to be counted, as `complexity_performance` does.

use std::time::{Duration, Instant};

use crate::patterns::{body, patterns, read};

/// The largest body that a content file can hold.
const LARGEST: usize = 16 << 20;

/// One pattern for each part that reads a body: the Markdown parser's blocks, brackets, and
/// emphasis, then the readers of tags and raw elements, the search for limits, the sanitizer, and
/// the numbering of headings. Each takes seconds at the largest size, so only these are tried there.
const AT_THE_LARGEST: [&str; 8] = [
    "quotes on lines",
    "open brackets",
    "stars and underscores",
    "open tags of a block",
    "raw elements in turn",
    "elements in each other",
    "references",
    "numbered headings",
];

#[test]
fn the_largest_body_takes_time_in_step_with_its_size() {
    let taken = |body: &str| -> Duration {
        let started = Instant::now();
        read(body);
        started.elapsed()
    };
    let slow: Vec<String> = patterns()
        .into_iter()
        .filter(|(name, _, _)| AT_THE_LARGEST.contains(name))
        .filter_map(|(name, first, repeated)| {
            // Three doublings, each of which may take three times as long.
            let eighth = taken(&body(&first, &repeated, LARGEST / 8));
            let largest = taken(&body(&first, &repeated, LARGEST));
            println!("{name}: {eighth:?}, then {largest:?}");
            (largest > eighth * 27).then(|| format!("{name}: {eighth:?}, then {largest:?}"))
        })
        .collect();
    assert_eq!(slow, Vec::<String>::new());
}
