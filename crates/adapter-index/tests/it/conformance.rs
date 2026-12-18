//! The `IndexStore` conformance suite against `RedbIndex` (contracts/library-api.md).

use std::cell::Cell;

use adapter_index::RedbIndex;
use domain::configuration::TimeZoneName;
use testkit::conformance::index_store;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};

#[test]
fn redb_index_conforms() {
    let scratch = tempfile::tempdir().unwrap();
    let made = Cell::new(0_u32);
    let fresh = || {
        made.set(made.get() + 1);
        RedbIndex::new(scratch.path().join(format!("index-{}", made.get())))
    };
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    assert_eq!(
        index_store::check(fresh, &sample_indexed_items(), &zone),
        Ok(())
    );
}
