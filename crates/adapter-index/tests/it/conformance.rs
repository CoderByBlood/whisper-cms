//! The `IndexStore` conformance suite against `RedbIndex` (contracts/library-api.md).

use std::cell::Cell;

use adapter_index::RedbIndex;
use domain::configuration::TimeZoneName;
use proptest::prelude::{ProptestConfig, Strategy};
use proptest::test_runner::TestCaseError;
use testkit::conformance::index_store;
use testkit::content::{
    SAMPLE_ZONE, generated_indexed_items, indexed_terms, sample_custom_items, sample_indexed_items,
};

#[test]
fn redb_index_conforms() {
    let scratch = tempfile::tempdir().unwrap();
    let made = Cell::new(0_u32);
    let fresh = || {
        made.set(made.get() + 1);
        RedbIndex::new(scratch.path().join(format!("index-{}", made.get())))
    };
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let items = [sample_indexed_items(), sample_custom_items()].concat();
    let terms = indexed_terms(&items);
    assert_eq!(index_store::check(fresh, &items, &terms, &zone), Ok(()));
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
        RedbIndex::new(scratch.path().join(format!("index-{}", made.get())))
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
    fn redb_index_conforms_for_generated_posts_1(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn redb_index_conforms_for_generated_posts_2(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn redb_index_conforms_for_generated_posts_3(posts in posts()) {
        conforms(&posts)?;
    }

    #[test]
    fn redb_index_conforms_for_generated_posts_4(posts in posts()) {
        conforms(&posts)?;
    }
}
