//! What an excerpt costs: a list makes one for each of its items (specs/030-site-search SC-005).

use std::hint::black_box;
use std::time::{Duration, Instant};

use domain::html::RenderedContent;

/// The least time of several in which the first words of `words` words in one paragraph are read.
fn excerpt(words: usize) -> Duration {
    let html = format!("<p>{}</p>", "word ".repeat(words));
    let content = RenderedContent {
        html,
        outline: Vec::new(),
        uses: Vec::new(),
    };
    let times = (0..200).map(|_| {
        let began = Instant::now();
        black_box(black_box(&content).first_words(55));
        began.elapsed()
    });
    times.min().unwrap_or_default()
}

#[test]
fn an_excerpt_of_a_long_text_costs_what_one_of_a_short_text_does() {
    let (short, long) = (excerpt(100), excerpt(100_000));
    println!("an excerpt of 100 words: {short:?}; of 100,000: {long:?}");
    // Reading all would take hundreds of times as long.
    assert!(long < short * 10, "{short:?}, {long:?}");
}
