//! Reading the items of a site for its sitemap keeps none of them (specs/038-sitemaps-discovery research R4).

use std::collections::BTreeSet;
use std::convert::Infallible;
use std::sync::Arc;

use application::serving::{InPassing, Kept, KeptPrepared, Prepared, RenderedItems as _, Validity};
use domain::address::Target;
use domain::content::ContentKind;
use domain::html::RenderedContent;
use testkit::fakes::FakeRenderedItems;

use crate::served::id;
use crate::themed::now;

#[test]
fn what_is_read_in_passing_is_made_each_time_and_never_kept() {
    let kept = FakeRenderedItems::new(1 << 20);
    let passing = InPassing(&kept);
    let content = Arc::new(RenderedContent::default());
    let item = id(ContentKind::Post, "a");
    let make = || {
        Ok::<_, Infallible>(Kept {
            content: Arc::clone(&content),
            validity: Validity::default(),
        })
    };
    for _ in 0..2 {
        let found = passing.get_or_make(&item, now(), make);
        assert_eq!(found, Ok((Arc::clone(&content), true)));
    }
    // Nor by whoever reads after a change.
    let found = passing.without(&BTreeSet::new());
    let found = found.get_or_make(&item, now(), make);
    assert_eq!(found, Ok((Arc::clone(&content), true)));
    // Visitors find none of it.
    let first = kept.get_or_make(&item, now(), make);
    assert!(first.is_ok_and(|(_, made)| made));
}

/// These are small, and the same for all.
#[test]
fn numbers_and_menus_are_those_that_are_kept() {
    let kept = FakeRenderedItems::new(1 << 20);
    let passing = InPassing(&kept);
    let count = |number: u64| {
        let counted = || Ok::<_, Infallible>((number, Validity::default()));
        passing.get_or_count(&Target::Search, ContentKind::Post, now(), counted)
    };
    assert_eq!((count(3), count(4)), (Ok(3), Ok(3)));
    let prepared = Arc::new(Prepared::default());
    let prepare = |prepared: &Arc<Prepared>| {
        let prepared = Arc::clone(prepared);
        let validity = Validity::default();
        let made = || Ok::<_, Infallible>(KeptPrepared { prepared, validity });
        passing.get_or_prepare(now(), made)
    };
    let first = prepare(&prepared);
    let second = prepare(&Arc::new(Prepared::default()));
    for given in [first, second] {
        assert!(given.is_ok_and(|given| Arc::ptr_eq(&given, &prepared)));
    }
}
