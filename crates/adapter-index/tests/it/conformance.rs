//! The `IndexStore` conformance suite against `RedbIndex` (contracts/library-api.md).

use std::cell::Cell;

use adapter_index::RedbIndex;
use domain::configuration::TimeZoneName;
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

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(24))]

    #[test]
    fn redb_index_conforms_for_generated_posts(
        posts in proptest::collection::vec((0_u8..4, -48_i16..48, proptest::bool::ANY, proptest::num::u8::ANY), 0..24),
    ) {
        let scratch = tempfile::tempdir().unwrap();
        let made = Cell::new(0_u32);
        let fresh = || {
            made.set(made.get() + 1);
            RedbIndex::new(scratch.path().join(format!("index-{}", made.get())))
        };
        let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
        let items = [generated_indexed_items(&posts), sample_custom_items()].concat();
        let terms = indexed_terms(&items);
        proptest::prop_assert_eq!(index_store::check(fresh, &items, &terms, &zone), Ok(()));
    }
}
