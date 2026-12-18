//! The reference model of resolution catches an index that answers otherwise, and a site is
//! written into a store through its rebuild port, or the store's failure is returned.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{IndexError, IndexStore};
use domain::address::Permalinks;
use domain::configuration::BaseAddress;
use domain::content::VisibleFrom;
use testkit::fakes::FakeIndexStore;
use testkit::resolution::{Site, generated_site, moments, resolves_as_model, store_site};

fn base() -> BaseAddress {
    BaseAddress::parse("https://example.com/").unwrap()
}

#[test]
fn a_site_written_through_the_rebuild_port_resolves_as_the_model() {
    let (build, items, terms) = generated_site(Permalinks::default(), &[(1, 2, true, 7)]);
    let site = Site {
        build: &build,
        items: &items,
        terms: &terms,
    };
    let store = FakeIndexStore::default();
    assert_eq!(store_site(&store, &site), Ok(()));
    let index = store.open().unwrap();
    assert_eq!(
        resolves_as_model(&index, &site, &base(), &moments(&items, 3)),
        Ok(())
    );
}

#[test]
fn an_index_that_answers_otherwise_than_the_model_is_caught() {
    let (build, items, terms) = generated_site(Permalinks::default(), &[(1, 2, true, 7)]);
    // The index holds every item hidden, while the model sees them.
    let hidden: Vec<_> = items
        .iter()
        .cloned()
        .map(|item| application::index::IndexedItem {
            visible_from: VisibleFrom::Never,
            ..item
        })
        .collect();
    let index = FakeIndexStore::default()
        .with_terms_index(build.clone(), &hidden, &terms)
        .open()
        .unwrap();
    let site = Site {
        build: &build,
        items: &items,
        terms: &terms,
    };
    let found = resolves_as_model(&index, &site, &base(), &moments(&items, 3)).unwrap_err();
    assert!(found.contains("the model says Ok(Found"), "{found}");
}

#[test]
fn a_failing_store_fails_the_write() {
    let (build, items, terms) = generated_site(Permalinks::default(), &[]);
    let site = Site {
        build: &build,
        items: &items,
        terms: &terms,
    };
    for store in [
        FakeIndexStore::default().failing_put_after(0),
        FakeIndexStore::default().failing_put_term(),
        FakeIndexStore::default().failing_commit(),
    ] {
        assert!(matches!(
            store_site(&store, &site),
            Err(IndexError::Damaged { .. } | IndexError::Unwritable { .. })
        ));
    }
    assert!(matches!(
        store_site(&FakeIndexStore::default().failing_put_address(), &site),
        Err(IndexError::Unwritable { .. })
    ));
}
