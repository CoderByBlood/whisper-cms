//! The `IndexStore` conformance suite against `SiteIndex` (contracts/library-api.md).

use std::cell::Cell;
use std::num::NonZeroUsize;

use adapter_index::SiteIndex;
use domain::configuration::TimeZoneName;
use proptest::prelude::{ProptestConfig, Strategy};
use proptest::test_runner::TestCaseError;
use testkit::conformance::{index_search, index_store, index_update};
use testkit::content::{
    SAMPLE_ZONE, generated_indexed_items, indexed_terms, sample_custom_items, sample_indexed_items,
};

#[test]
fn the_index_conforms() {
    let scratch = tempfile::tempdir().unwrap();
    let made = Cell::new(0_u32);
    let fresh = || {
        made.set(made.get() + 1);
        SiteIndex::new(scratch.path().join(format!("index-{}", made.get())))
    };
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let items = [sample_indexed_items(), sample_custom_items()].concat();
    let terms = indexed_terms(&items);
    assert_eq!(index_store::check(fresh, &items, &terms, &zone), Ok(()));
    assert_eq!(
        index_store::check_longest(fresh, &items, &terms, &zone),
        Ok(())
    );
}

#[test]
fn updates_conform() {
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let items = [sample_indexed_items(), sample_custom_items()].concat();
    let scratch = tempfile::tempdir().unwrap();
    let whole = SiteIndex::new(scratch.path().join("whole"));
    let pieces = NonZeroUsize::new(40).unwrap();
    let pieces = SiteIndex::in_segments(scratch.path().join("pieces"), pieces);
    for store in [whole, pieces] {
        let said = format!("{store:?}");
        let checked = index_update::check(|| store, &items, &zone);
        assert_eq!(checked, Ok(()), "{said}");
    }
}

/// What a rebuild leaves that is stopped between its commit and its merge.
#[test]
fn an_index_of_several_segments_conforms() {
    let scratch = tempfile::tempdir().unwrap();
    let made = Cell::new(0_u32);
    let fresh = || {
        made.set(made.get() + 1);
        let folder = scratch.path().join(format!("index-{}", made.get()));
        SiteIndex::in_segments(folder, NonZeroUsize::new(40).unwrap())
    };
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let items = [sample_indexed_items(), sample_custom_items()].concat();
    let terms = indexed_terms(&items);
    assert_eq!(index_store::check(fresh, &items, &terms, &zone), Ok(()));
}

/// Checks the searches of indexes with the samples and random words, whose rebuilds leave a segment for
/// every `each` records.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn searches_conform(each: Option<usize>, seeds: std::ops::Range<u64>) {
    let scratch = tempfile::tempdir().unwrap();
    let made = Cell::new(0_u32);
    let fresh = || {
        made.set(made.get() + 1);
        let folder = scratch.path().join(format!("index-{}", made.get()));
        let each = each.and_then(NonZeroUsize::new);
        match each {
            Some(each) => SiteIndex::in_segments(folder, each),
            None => SiteIndex::new(folder),
        }
    };
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let items = [sample_indexed_items(), sample_custom_items()].concat();
    for seed in seeds {
        assert_eq!(
            index_search::check_search(fresh, &items, &zone, seed),
            Ok(()),
            "{seed}"
        );
    }
}

#[test]
fn searches_conform_1() {
    searches_conform(None, 1..5);
}

#[test]
fn searches_conform_2() {
    searches_conform(None, 5..9);
}

#[test]
fn searches_in_several_segments_conform_1() {
    searches_conform(Some(7), 9..10);
}

#[test]
fn searches_in_several_segments_conform_2() {
    searches_conform(Some(20), 10..12);
}

#[test]
fn searches_in_a_segment_for_each_item_conform() {
    searches_conform(Some(1), 12..13);
}

/// Up to 23 generated posts, as `generated_indexed_items` reads them.
fn posts() -> impl Strategy<Value = Vec<(u8, i16, bool, u8)>> {
    proptest::collection::vec(
        (
            0_u8..4,
            -48_i16..48,
            proptest::bool::ANY,
            proptest::num::u8::ANY,
        ),
        0..24,
    )
}

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn conforms(posts: &[(u8, i16, bool, u8)]) -> Result<(), TestCaseError> {
    let scratch = tempfile::tempdir().unwrap();
    let made = Cell::new(0_u32);
    let fresh = || {
        made.set(made.get() + 1);
        SiteIndex::new(scratch.path().join(format!("index-{}", made.get())))
    };
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let items = [generated_indexed_items(posts), sample_custom_items()].concat();
    let terms = indexed_terms(&items);
    let checked = index_store::check(fresh, &items, &terms, &zone);
    proptest::prop_assert_eq!(checked, Ok(()));
    Ok(())
}

// The 24 cases are in 4 parts, which run at the same time, to keep each test quick.
proptest::proptest! {
    #![proptest_config(ProptestConfig::with_cases(6))]

    #[test]
    fn the_index_conforms_for_generated_posts_1(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn the_index_conforms_for_generated_posts_2(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn the_index_conforms_for_generated_posts_3(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn the_index_conforms_for_generated_posts_4(posts in posts()) {
        conforms(&posts)?;
    }
}
