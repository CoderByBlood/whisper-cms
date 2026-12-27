//! What threads share: values that change, and places.

use adapter_sandbox::{FairPlaces, Locked};
use testkit::conformance::{places, shared};

#[test]
fn a_locked_value_conforms() {
    assert_eq!(shared::check::<Locked<u64>>(), Ok(()));
}

#[test]
fn fair_places_conform() {
    assert_eq!(places::check(FairPlaces::new, FairPlaces::busy), Ok(()));
}
