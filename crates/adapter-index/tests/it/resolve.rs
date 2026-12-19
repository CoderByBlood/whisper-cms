//! `Visitors::resolve` over the redb index answers every request as the reference model computed
//! from the items does, for generated sites and every WordPress structure
//! (specs/014-permalinks-url-resolution SC-002, specs/015-redirects SC-004).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_index::RedbIndex;
use application::index::IndexStore;
use domain::configuration::BaseAddress;
use testkit::content::sample_permalinks;
use testkit::resolution::{
    Site, generated_redirects, generated_site, moments, resolves_as_model, store_site,
};

fn base() -> BaseAddress {
    BaseAddress::parse("https://example.com/").unwrap()
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(8))]

    #[test]
    fn generated_sites_resolve_as_the_model(
        structure in 0_usize..5,
        posts in proptest::collection::vec(
            (0_u8..4, -48_i16..48, proptest::bool::ANY, proptest::num::u8::ANY),
            0..12,
        ),
    ) {
        let all = sample_permalinks();
        let (_, permalinks) = all.get(structure % all.len()).unwrap().clone();
        let (build, items, terms) = generated_site(permalinks, &posts);
        let site = Site { build: &build, items: &items, terms: &terms, redirects: &[] };
        let redirects = generated_redirects(&site.stored());
        let site = Site { redirects: &redirects, ..site };
        let scratch = tempfile::tempdir().unwrap();
        let store = RedbIndex::new(scratch.path().join("index"));
        store_site(&store, &site).unwrap();
        let index = store.open().unwrap();
        proptest::prop_assert_eq!(
            resolves_as_model(&index, &site, &base(), &moments(&items, 6)),
            Ok(())
        );
    }
}
