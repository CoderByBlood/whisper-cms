//! `Visitors::resolve` over the fake index answers every request as the reference model computed
//! from the items does, for generated sites, every WordPress structure, and every moment worth
//! asking at (specs/014-permalinks-url-resolution SC-002, specs/015-redirects SC-004).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{IndexBuild, IndexStore, IndexedItem, IndexedTerm};
use domain::address::{FrontPage, Permalinks};
use domain::configuration::BaseAddress;
use domain::content::ContentPath;
use domain::redirect::{RedirectReason, StoredRedirect};
use testkit::content::sample_permalinks;
use testkit::fakes::FakeIndexStore;
use testkit::resolution::{Site, generated_redirects, generated_site, moments, resolves_as_model};

fn base() -> BaseAddress {
    BaseAddress::parse("https://example.com/blog/").unwrap()
}

/// Redirects for the generated site of `build`, `items`, and `terms`.
fn redirects(
    build: &IndexBuild,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
) -> Vec<StoredRedirect> {
    let site = Site {
        build,
        items,
        terms,
        redirects: &[],
    };
    generated_redirects(&site.stored())
}

#[test]
fn the_sample_site_resolves_as_the_model_under_every_structure() {
    for (name, permalinks) in sample_permalinks() {
        let (build, items, terms) = generated_site(permalinks, &[]);
        let redirects = redirects(&build, &items, &terms);
        let index = FakeIndexStore::default()
            .with_terms_index(build.clone(), &items, &terms)
            .with_redirects(&redirects)
            .open()
            .unwrap();
        let site = Site {
            build: &build,
            items: &items,
            terms: &terms,
            redirects: &redirects,
        };
        assert_eq!(
            resolves_as_model(&index, &site, &base(), &moments(&items, 6)),
            Ok(()),
            "{name}"
        );
    }
}

#[test]
fn sites_with_a_front_page_resolve_as_the_model_at_every_moment() {
    let path = |text: &str| ContentPath::new(text).unwrap();
    // A page that is always there, one with a date, scheduled ones, a draft, and one below it; `news` is
    // there from 2026 on.
    for (page, posts) in [
        ("about", Some("news")),
        ("about", None),
        ("about", Some("events")),
        ("news", Some("about/team")),
        ("events", Some("news")),
        ("events/launch", Some("docs")),
        ("docs", Some("news")),
        ("docs/guide", Some("about")),
        ("missing", Some("news")),
    ] {
        for (name, permalinks) in sample_permalinks() {
            let permalinks = Permalinks {
                front: FrontPage::new(path(page), posts.map(path)),
                ..permalinks
            };
            let (build, items, terms) = generated_site(permalinks, &[]);
            let redirects = redirects(&build, &items, &terms);
            let index = FakeIndexStore::default()
                .with_terms_index(build.clone(), &items, &terms)
                .with_redirects(&redirects)
                .open()
                .unwrap();
            let site = Site {
                build: &build,
                items: &items,
                terms: &terms,
                redirects: &redirects,
            };
            let found = resolves_as_model(&index, &site, &base(), &moments(&items, 6));
            assert_eq!(found, Ok(()), "{page}, {posts:?}, {name}");
        }
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(12))]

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
        let redirects = redirects(&build, &items, &terms);
        let index = FakeIndexStore::default()
            .with_terms_index(build.clone(), &items, &terms)
            .with_redirects(&redirects)
            .open()
            .unwrap();
        let site = Site { build: &build, items: &items, terms: &terms, redirects: &redirects };
        proptest::prop_assert_eq!(
            resolves_as_model(&index, &site, &base(), &moments(&items, 6)),
            Ok(())
        );
    }
}

#[test]
fn no_two_addresses_of_a_generated_site_are_the_same() {
    let posts: Vec<_> = (0_u8..24)
        .map(|n| (1, i16::from(n) * 4 - 48, n % 3 == 0, n))
        .collect();
    for (name, permalinks) in sample_permalinks() {
        let (build, items, terms) = generated_site(permalinks, &posts);
        let site = Site {
            build: &build,
            items: &items,
            terms: &terms,
            redirects: &[],
        };
        let stored = site.stored();
        let keys: std::collections::BTreeSet<_> =
            stored.iter().map(|(address, _)| address.key()).collect();
        let mut seen = std::collections::BTreeMap::new();
        let twice: Vec<_> = stored
            .iter()
            .filter_map(|(address, target)| {
                seen.insert(address.key(), target.clone())
                    .map(|first| (address.segments().join("/"), first, target.clone()))
            })
            .collect();
        assert_eq!(keys.len(), stored.len(), "{name}: {twice:#?}");
    }
}

#[test]
fn the_model_finds_every_kind_of_target_redirects_and_finds_nothing() {
    use domain::address::{RequestPath, Resolution, Target};
    // Published posts (status 1), so posts have date and author archives.
    let (build, items, terms) = generated_site(
        domain::address::Permalinks::default(),
        &[(1, 1, false, 3), (1, 30, true, 5)],
    );
    let redirects = redirects(&build, &items, &terms);
    let site = Site {
        build: &build,
        items: &items,
        terms: &terms,
        redirects: &redirects,
    };
    let answers: Vec<Resolution> = testkit::resolution::requests(&site, &base())
        .iter()
        .filter_map(|text| RequestPath::parse(text, &base()).ok())
        .map(|request| site.resolve(&request, jiff::Timestamp::MAX))
        .collect();
    let found = |kind: fn(&Target) -> bool| {
        answers.iter().any(
            |answer| matches!(answer, Resolution::Found { target, .. } if kind(&target.target)),
        )
    };
    assert!(found(|target| matches!(target, Target::Item(_))));
    assert!(found(|target| matches!(target, Target::Term(_))));
    assert!(found(|target| matches!(target, Target::Listing(_))));
    assert!(found(|target| matches!(target, Target::Date { .. })));
    assert!(found(|target| matches!(target, Target::Author { .. })));
    for wanted in [
        RedirectReason::Canonical,
        RedirectReason::Declared,
        RedirectReason::Automatic,
    ] {
        assert!(
            answers.iter().any(
                |answer| matches!(answer, Resolution::Redirect { reason, .. } if *reason == wanted)
            ),
            "{wanted:?}"
        );
    }
    assert!(answers.contains(&Resolution::NotFound));
    // Some request is refused before it reaches any resolver.
    let refused = testkit::resolution::requests(&site, &base())
        .iter()
        .filter(|text| RequestPath::parse(text, &base()).is_err())
        .count();
    assert!(refused >= 5, "{refused}");
}
