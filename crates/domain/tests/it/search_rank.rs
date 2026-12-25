//! The order of results (specs/030-site-search FR-012, FR-013; research R8).

use domain::search::{Scale, Score, Standing, Times};
use jiff::Timestamp;
use proptest::prelude::*;

const SCALE: Scale = Scale {
    items: 100,
    words: 20_000,
};

fn times(typed: [u32; 3], forms: [u32; 3]) -> Times {
    Times { typed, forms }
}

/// The score of an item of 200 words, the average, for something that 5 items have.
fn score(times: &Times) -> Score {
    SCALE.score(SCALE.rarity(5), times, 200)
}

#[test]
fn a_title_counts_more_than_a_summary_and_that_more_than_a_text() {
    let ordered = [
        times([1, 0, 0], [0; 3]),
        times([0; 3], [1, 0, 0]),
        times([0, 0, 1], [0; 3]),
        times([0; 3], [0, 0, 1]),
        Times::default(),
    ];
    let scores = ordered.map(|times| score(&times));
    assert!(scores.is_sorted_by(|a, b| a > b), "{scores:?}");
    assert!(score(&times([0, 1, 0], [0; 3])) > score(&times([0, 0, 3], [0; 3])));
    assert!(score(&times([1, 0, 0], [0; 3])) > score(&times([0, 1, 0], [0; 3])));
    assert_eq!(scores.last().map(|score| score.get()), Some(0));
    assert!(Times::default().is_none() && !times([0; 3], [0, 0, 1]).is_none());
}

#[test]
fn another_form_counts_half() {
    assert_eq!(
        score(&times([0, 0, 1], [0; 3])),
        score(&times([0; 3], [0, 0, 2]))
    );
}

#[test]
fn each_further_time_adds_less() {
    let of = |count| score(&times([0, 0, count], [0; 3])).get();
    let steps: Vec<u64> = (0..20).map(|count| of(count + 1) - of(count)).collect();
    assert!(steps.is_sorted_by(|a, b| a > b), "{steps:?}");
    // A single title is worth more than any number of times in a text of ordinary length.
    assert!(of(8) <= score(&times([1, 0, 0], [0; 3])).get());
}

#[test]
fn a_long_item_has_no_advantage() {
    let once = times([0, 0, 1], [0; 3]);
    let of = |length| SCALE.score(SCALE.rarity(5), &once, length);
    assert!(of(100) > of(200) && of(200) > of(2_000));
}

#[test]
fn what_few_items_have_counts_more() {
    let rarities: Vec<u64> = (0..=100).map(|having| SCALE.rarity(having)).collect();
    assert!(rarities.is_sorted_by(|a, b| a > b), "{rarities:?}");
    assert!(rarities.last() > Some(&0));
}

/// The published formula, to compare with.
#[expect(
    clippy::cast_precision_loss,
    reason = "the numbers of the test are small"
)]
fn published(items: u64, having: u64, words: u64, weighed: f64, length: u64) -> f64 {
    let (n, df) = (items as f64, having as f64);
    let average = words as f64 / n;
    let rarity = ((n - df + 0.5) / (df + 0.5) + 1.0).log2();
    rarity * weighed / (weighed + 1.2 * (0.25 + 0.75 * length as f64 / average))
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "a score has fewer bits than a number of this kind"
)]
fn it_is_the_published_formula() {
    for (items, words) in [(1, 50), (7, 900), (100, 20_000), (100_000, 150_000_000)] {
        let scale = Scale { items, words };
        for having in [1, items / 3 + 1, items] {
            for (count, length) in [(1, 10), (3, 200), (40, 3_000)] {
                let one = times([0, 0, count], [0; 3]);
                let ours = scale.score(scale.rarity(having), &one, length).get() as f64;
                let ours = ours / f64::from(1_u32 << 16) / f64::from(1_u32 << 20);
                let theirs = published(items, having, words, f64::from(count), length);
                // Straight lines between the powers of two are up to 0.09 away, twice.
                assert!((ours - theirs).abs() < 0.18, "{ours} {theirs}");
            }
        }
    }
}

#[test]
fn the_largest_numbers_are_no_failure() {
    let most = Scale {
        items: u64::MAX,
        words: u64::MAX,
    };
    let many = times([u32::MAX; 3], [u32::MAX; 3]);
    let best = most.score(most.rarity(0), &many, 1);
    assert!(best > most.score(most.rarity(0), &many, u64::MAX));
    let twice = best.and(best);
    assert_eq!(twice.get(), 2 * best.get());
    let ten = (0..10).fold(Score::default(), |sum, _| sum.and(best));
    assert!(ten.get() < u64::MAX);
    let nothing = Scale { items: 0, words: 0 };
    assert!(nothing.score(nothing.rarity(0), &many, 0).get() > 0);
    assert_eq!(nothing.score(1, &Times::default(), 0).get(), 0);
}

#[test]
fn equal_matches_are_in_the_order_of_date_and_address() {
    let at = |second| Timestamp::from_second(second).ok();
    let (low, high) = (
        score(&times([0, 0, 1], [0; 3])),
        score(&times([1, 0, 0], [0; 3])),
    );
    let ordered = [
        Standing::by_match(high, None, "/z/"),
        Standing::by_match(low, at(9), "/b/"),
        Standing::by_match(low, at(5), "/a/"),
        Standing::by_match(low, at(5), "/c/"),
        Standing::by_match(low, None, "/a/"),
    ];
    assert!(ordered.is_sorted_by(|a, b| a < b), "{ordered:?}");
    let dated = [
        Standing::by_date(at(9), "/b/"),
        Standing::by_date(at(5), "/a/"),
        Standing::by_date(None, "/a/"),
    ];
    assert!(dated.is_sorted_by(|a, b| a < b), "{dated:?}");
}

proptest! {
    /// More of a thing is never worse, and more words around it never better.
    #[test]
    fn scores_are_in_order(
        (items, words) in (1_u64..1_000_000, 1_u64..1_000_000_000),
        typed in any::<[u16; 3]>(),
        forms in any::<[u16; 3]>(),
        length in 1_u64..1_000_000,
        place in 0_usize..3,
    ) {
        let scale = Scale { items, words };
        let rarity = scale.rarity(items / 2);
        let these = times(typed.map(u32::from), forms.map(u32::from));
        let mut more = these;
        for (at, typed) in more.typed.iter_mut().enumerate() {
            *typed += u32::from(at == place);
        }
        let score = scale.score(rarity, &these, length);
        prop_assert!(scale.score(rarity, &more, length) >= score);
        prop_assert!(scale.score(rarity, &these, length + 1) <= score);
    }
}
