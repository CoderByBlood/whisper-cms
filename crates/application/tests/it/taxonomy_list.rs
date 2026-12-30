//! Contract tests of `list_terms` (specs/012-taxonomies contracts/library-api.md, US5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::SiteRules;
use application::index::IndexStore;
use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexError};
use application::visibility::{ListError, TermListing, Visitors, list_terms};
use domain::configuration::TimeZoneName;
use domain::content::{ContentKind, ContentTypes, Taxonomies, TaxonomySlug, TermPath};
use domain::repository::CommitId;
use jiff::Timestamp;
use testkit::content::{
    SAMPLE_ZONE, sample_indexed_items, sample_indexed_terms, sample_taxonomies,
};
use testkit::fakes::{FakeIndex, FakeIndexStore};

const COMMIT: [u8; 20] = [5; 20];

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn build() -> IndexBuild {
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes(COMMIT),
        zone: zone(),
        posts: 0,
        pages: 0,
        taxonomies: sample_taxonomies(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    }
}

fn store() -> FakeIndexStore {
    FakeIndexStore::default().with_terms_index(
        build(),
        &sample_indexed_items(),
        &sample_indexed_terms(),
    )
}

fn list(store: &FakeIndexStore, moment: Timestamp) -> Result<TermListing, ListError> {
    list_terms(
        store,
        &CommitId::from_bytes(COMMIT),
        SiteRules {
            zone: &zone(),
            taxonomies: &sample_taxonomies(),
            types: &ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        moment,
    )
}

fn today() -> Timestamp {
    Timestamp::from_second(1_797_000_000).unwrap()
}

#[test]
fn every_taxonomy_is_listed_with_its_terms_in_path_order() {
    let listing = list(&store(), today()).unwrap();
    assert_eq!(listing.commit, CommitId::from_bytes(COMMIT));
    assert_eq!(listing.moment, today());
    let taxonomies: Vec<&str> = listing
        .taxonomies
        .iter()
        .map(|listed| listed.taxonomy.slug().as_str())
        .collect();
    assert_eq!(taxonomies, ["categories", "tags", "audience", "series"]);
    assert_eq!(
        listing
            .taxonomies
            .iter()
            .map(|t| t.taxonomy.clone())
            .collect::<Vec<_>>(),
        sample_taxonomies().iter().cloned().collect::<Vec<_>>()
    );
    let terms = sample_indexed_terms();
    for listed in &listing.taxonomies {
        let paths: Vec<&TermPath> = listed.terms.iter().map(|t| t.term.id().path()).collect();
        let mut sorted = paths.clone();
        sorted.sort();
        assert_eq!(paths, sorted, "{}", listed.taxonomy.slug());
        let expected = terms
            .iter()
            .filter(|t| t.term.id().taxonomy() == listed.taxonomy.slug())
            .count();
        assert_eq!(listed.terms.len(), expected, "{}", listed.taxonomy.slug());
    }
}

#[test]
fn each_term_counts_its_items_and_those_visitors_see() {
    let store = store();
    let index: FakeIndex = store.open().unwrap();
    let terms = sample_indexed_terms();
    for moment in [Timestamp::MIN, today(), Timestamp::MAX] {
        let listing = list(&store, moment).unwrap();
        let visitors = Visitors::new(&index, moment);
        for listed in listing.taxonomies.iter().flat_map(|t| &t.terms) {
            let id = listed.term.id();
            let indexed = terms.iter().find(|t| t.term.id() == id).unwrap();
            assert_eq!(listed.term, indexed.term);
            assert_eq!((listed.posts, listed.pages), (indexed.posts, indexed.pages));
            let visible = visitors
                .term(id.taxonomy(), id.path().as_str())
                .unwrap()
                .unwrap();
            assert_eq!(
                (listed.visible_posts, listed.visible_pages),
                (visible.posts, visible.pages),
                "{id} at {moment}"
            );
            assert!(listed.visible_posts <= listed.posts && listed.visible_pages <= listed.pages);
        }
    }
    // `hidden` holds only a draft and a private post: counted, never visible.
    let listing = list(&store, Timestamp::MAX).unwrap();
    let hidden = listing.taxonomies[0]
        .terms
        .iter()
        .find(|t| t.term.id().path().as_str() == "hidden")
        .unwrap();
    assert_eq!((hidden.posts, hidden.visible_posts), (2, 0));
    // A page of `audience` is counted.
    let beginners = &listing.taxonomies[2].terms[0];
    assert!(
        beginners.pages > 0 && beginners.visible_pages > 0,
        "{beginners:?}"
    );
    assert_eq!(
        Visitors::new(&index, Timestamp::MAX)
            .archive(beginners.term.id(), ContentKind::Page, 0, u64::MAX)
            .unwrap()
            .len(),
        usize::try_from(beginners.visible_pages).unwrap()
    );
}

#[test]
fn an_index_of_other_taxonomies_is_refused() {
    let other = |taxonomies: Taxonomies| {
        list_terms(
            &store(),
            &CommitId::from_bytes(COMMIT),
            SiteRules {
                zone: &zone(),
                taxonomies: &taxonomies,
                types: &ContentTypes::default(),
                permalinks: &domain::address::Permalinks::default(),
                redirects: testkit::content::default_redirects(),
                base: testkit::content::sample_base(),
                html: testkit::content::default_html(),
                language: None,
                components: domain::component::Components::NONE,
                library: domain::media::Library::NONE,
                files: domain::discovery::DiscoveryFiles::default(),
                icon: None,
            },
            today(),
        )
    };
    let refused = other(Taxonomies::default()).unwrap_err();
    assert_eq!(refused, ListError::OtherConfiguration);
    assert_eq!(refused.kind(), "other_configuration");
    assert!(
        refused.to_string().contains("whisper rebuild-index"),
        "{refused}"
    );
    let with_default = Taxonomies::new(
        sample_taxonomies().declared().cloned().collect(),
        Some(TermPath::new("news").unwrap()),
    )
    .unwrap();
    assert_eq!(other(with_default), Err(ListError::OtherConfiguration));
    let other_types = list_terms(
        &store(),
        &CommitId::from_bytes(COMMIT),
        SiteRules {
            zone: &zone(),
            taxonomies: &sample_taxonomies(),
            types: &testkit::content::sample_types(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        today(),
    );
    assert_eq!(other_types, Err(ListError::OtherConfiguration));
}

#[test]
fn an_index_of_another_commit_or_time_zone_or_none_is_refused() {
    let other_commit = list_terms(
        &store(),
        &CommitId::from_bytes([6; 20]),
        SiteRules {
            zone: &zone(),
            taxonomies: &sample_taxonomies(),
            types: &ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        today(),
    );
    assert!(matches!(other_commit, Err(ListError::OtherCommit { .. })));
    let other_zone = list_terms(
        &store(),
        &CommitId::from_bytes(COMMIT),
        SiteRules {
            zone: &TimeZoneName::utc(),
            taxonomies: &sample_taxonomies(),
            types: &ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        today(),
    );
    assert!(matches!(other_zone, Err(ListError::OtherTimeZone { .. })));
    let program = IndexBuild {
        program: "0.0.1".to_owned(),
        ..build()
    };
    let program = FakeIndexStore::default().with_index(program, &[]);
    let program = list(&program, today());
    assert!(matches!(program, Err(ListError::OtherProgram { .. })));
    let none = list(&FakeIndexStore::default(), today());
    assert_eq!(none, Err(ListError::Index(IndexError::Missing)));
    assert_eq!(TaxonomySlug::categories().as_str(), "categories");
}

#[test]
fn each_term_counts_the_items_of_each_custom_kind_holding_it() {
    let items: Vec<application::index::IndexedItem> = sample_indexed_items()
        .into_iter()
        .chain(testkit::content::sample_custom_items())
        .collect();
    let types = testkit::content::sample_types();
    let build = IndexBuild {
        types: types.clone(),
        ..build()
    };
    let store = FakeIndexStore::default().with_terms_index(
        build,
        &items,
        &testkit::content::indexed_terms(&items),
    );
    let listing = list_terms(
        &store,
        &CommitId::from_bytes(COMMIT),
        SiteRules {
            zone: &zone(),
            taxonomies: &sample_taxonomies(),
            types: &types,
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        today(),
    )
    .unwrap();
    let recipes = domain::content::TypeSlug::new("recipes").unwrap();
    let docs = domain::content::TypeSlug::new("docs").unwrap();
    let terms: Vec<_> = listing.taxonomies.iter().flat_map(|t| &t.terms).collect();
    // The recipes copy the posts, and the docs the pages, with their terms.
    for term in &terms {
        let counted = |slug| term.custom.get(slug).copied().unwrap_or_default();
        assert_eq!(
            (counted(&recipes).total, counted(&recipes).visible),
            (term.posts, term.visible_posts),
            "{:?}",
            term.term.id()
        );
        assert_eq!(
            (counted(&docs).total, counted(&docs).visible),
            (term.pages, term.visible_pages),
            "{:?}",
            term.term.id()
        );
        assert!(term.custom.values().all(|counted| counted.total > 0));
    }
    assert!(terms.iter().any(|term| term.custom.contains_key(&recipes)));
}
