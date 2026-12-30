//! Contract tests of `list_types` (specs/013-custom-content-types contracts/library-api.md, US5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::SiteRules;
use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexError};
use application::visibility::{ListError, ListedType, TypeListing, list_types};
use domain::configuration::TimeZoneName;
use domain::content::{ContentKind, ContentTypes, Taxonomies, TypeSlug};
use domain::repository::CommitId;
use testkit::content::{SAMPLE_ZONE, sample_field_types};
use testkit::fakes::FakeIndexStore;

const COMMIT: [u8; 20] = [6; 20];

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn recipes() -> TypeSlug {
    TypeSlug::new("recipes").unwrap()
}

fn build() -> IndexBuild {
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes(COMMIT),
        zone: zone(),
        posts: 12,
        pages: 3,
        taxonomies: Taxonomies::default(),
        types: sample_field_types(),
        custom: [(recipes(), 4)].into_iter().collect(),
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

fn list(store: &FakeIndexStore, types: &ContentTypes) -> Result<TypeListing, ListError> {
    list_types(
        store,
        &CommitId::from_bytes(COMMIT),
        SiteRules {
            zone: &zone(),
            taxonomies: &Taxonomies::default(),
            types,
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
    )
}

#[test]
fn every_kind_is_listed_in_order_with_its_fields_and_its_items() {
    let store = FakeIndexStore::default().with_index(build(), &[]);
    let listing = list(&store, &sample_field_types()).unwrap();
    assert_eq!(listing.commit, CommitId::from_bytes(COMMIT));
    let kinds: Vec<ContentKind> = listing
        .types
        .iter()
        .map(|listed| listed.content_type.kind())
        .collect();
    // Posts, pages, then the declared types by slug; `docs` has no items in the index.
    let docs = ContentKind::Custom(TypeSlug::new("docs").unwrap());
    let recipe_kind = ContentKind::Custom(recipes());
    assert_eq!(
        kinds,
        [ContentKind::Post, ContentKind::Page, docs, recipe_kind]
    );
    let items: Vec<u64> = listing.types.iter().map(|listed| listed.items).collect();
    assert_eq!(items, [12, 3, 0, 4]);
    // Each type as the site declares it, its fields in declaration order.
    let declared: Vec<ListedType> = sample_field_types()
        .iter()
        .zip(&items)
        .map(|(declared, items)| ListedType {
            content_type: declared.clone(),
            items: *items,
        })
        .collect();
    assert_eq!(listing.types, declared);
    let fields: Vec<&str> = listing.types[3]
        .content_type
        .fields()
        .iter()
        .map(|field| field.name().as_str())
        .collect();
    assert_eq!(
        fields,
        [
            "servings",
            "rating",
            "cooked_on",
            "cuisine",
            "vegan",
            "ingredients",
            "related",
            "notes",
            "source",
            "photo"
        ]
    );
}

#[test]
fn an_index_of_another_commit_time_zone_or_configuration_is_refused() {
    let store = FakeIndexStore::default().with_index(build(), &[]);
    let other_commit = list_types(
        &store,
        &CommitId::from_bytes([7; 20]),
        SiteRules {
            zone: &zone(),
            taxonomies: &Taxonomies::default(),
            types: &sample_field_types(),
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
    );
    assert!(matches!(other_commit, Err(ListError::OtherCommit { .. })));
    let utc = TimeZoneName::parse("UTC").unwrap();
    let other_zone = list_types(
        &store,
        &CommitId::from_bytes(COMMIT),
        SiteRules {
            zone: &utc,
            taxonomies: &Taxonomies::default(),
            types: &sample_field_types(),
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
    );
    assert!(matches!(other_zone, Err(ListError::OtherTimeZone { .. })));
    // Types without the fields the index was built with.
    let other = list(&store, &testkit::content::sample_types());
    assert!(matches!(other, Err(ListError::OtherConfiguration)));
    let program = IndexBuild {
        program: "0.0.1".to_owned(),
        ..build()
    };
    let program = FakeIndexStore::default().with_index(program, &[]);
    let program = list(&program, &testkit::content::sample_types());
    assert!(matches!(program, Err(ListError::OtherProgram { .. })));
    let missing = list(&FakeIndexStore::default(), &sample_field_types());
    assert!(matches!(
        missing,
        Err(ListError::Index(IndexError::Missing))
    ));
}
