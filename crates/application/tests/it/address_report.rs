//! Contract tests of `resolve_address` (specs/014-permalinks-url-resolution
//! contracts/library-api.md, US5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::SiteRules;
use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexedItem};
use application::visibility::{AddressReport, ListError, resolve_address};
use domain::address::{Address, PageNumber, Paged, Permalinks, Resolution, Target};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentKind, ContentPath, ContentTypes, Taxonomies, WrittenDate,
};
use domain::repository::CommitId;
use jiff::Timestamp;
use testkit::content::{
    SAMPLE_ZONE, sample_indexed_items, sample_indexed_terms, sample_taxonomies,
};
use testkit::fakes::FakeIndexStore;
use testkit::resolution::addressed_items;

const COMMIT: [u8; 20] = [5; 20];

static TAXONOMIES: std::sync::LazyLock<Taxonomies> = std::sync::LazyLock::new(sample_taxonomies);
static TYPES: std::sync::LazyLock<ContentTypes> = std::sync::LazyLock::new(ContentTypes::default);
static PERMALINKS: std::sync::LazyLock<Permalinks> = std::sync::LazyLock::new(Permalinks::default);

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn build(schema_version: u32) -> IndexBuild {
    IndexBuild {
        schema_version,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes(COMMIT),
        zone: zone(),
        posts: 0,
        pages: 0,
        taxonomies: sample_taxonomies(),
        types: ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: Permalinks::default(),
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

fn items() -> Vec<IndexedItem> {
    addressed_items(&build(INDEX_SCHEMA_VERSION), &sample_indexed_items())
}

fn store() -> FakeIndexStore {
    FakeIndexStore::default().with_terms_index(
        build(INDEX_SCHEMA_VERSION),
        &items(),
        &sample_indexed_terms(),
    )
}

/// The rules of the site of `zone`, with `permalinks`.
fn rules<'a>(zone: &'a TimeZoneName, permalinks: &'a Permalinks) -> SiteRules<'a> {
    SiteRules {
        zone,
        taxonomies: &TAXONOMIES,
        types: &TYPES,
        permalinks,
        redirects: testkit::content::default_redirects(),
        base: testkit::content::sample_base(),
        html: testkit::content::default_html(),
        language: None,
        components: domain::component::Components::NONE,
        library: domain::media::Library::NONE,
        files: domain::discovery::DiscoveryFiles::default(),
        icon: None,
    }
}

fn today() -> Timestamp {
    let written = WrittenDate::parse("2026-12-20").unwrap();
    ContentDate::new(written, &zone()).unwrap().instant()
}

fn resolve(store: &FakeIndexStore, request: &str) -> Result<AddressReport, ListError> {
    resolve_address(
        store,
        &CommitId::from_bytes(COMMIT),
        rules(&zone(), &PERMALINKS),
        request,
        today(),
    )
}

fn hello() -> Address {
    items()
        .into_iter()
        .find(|item| {
            item.item.id()
                == ContentId::new(ContentKind::Post, ContentPath::new("2026/hello").unwrap())
        })
        .and_then(|item| item.address)
        .unwrap()
}

#[test]
fn each_outcome_is_reported_with_the_commit_the_moment_and_the_request() {
    let store = store();
    let address = hello();
    let written = address.to_string();
    let target = Paged {
        target: Target::Item(ContentId::new(
            ContentKind::Post,
            ContentPath::new("2026/hello").unwrap(),
        )),
        page: PageNumber::FIRST,
    };
    assert_eq!(
        resolve(&store, &written).unwrap(),
        AddressReport {
            commit: CommitId::from_bytes(COMMIT),
            moment: today(),
            request: written.clone(),
            resolution: Resolution::Found {
                target: target.clone(),
                address: address.clone(),
            },
        }
    );
    // A full address under the base, written otherwise.
    let full = format!("https://example.com{}", written.to_uppercase());
    assert_eq!(
        resolve(&store, &full).unwrap().resolution,
        Resolution::canonical(target, address)
    );
    assert_eq!(
        resolve(&store, "/no/such/thing/").unwrap().resolution,
        Resolution::NotFound
    );
}

#[test]
fn a_malformed_request_is_not_found_without_reading_the_index() {
    // No index at all: a malformed request is answered before it is opened.
    for request in ["/a//b/", "/%2F/", "/../", "https://other.example/"] {
        let report = resolve(&FakeIndexStore::default(), request).unwrap();
        assert_eq!(report.resolution, Resolution::NotFound, "{request}");
        assert_eq!(report.commit, CommitId::from_bytes(COMMIT));
        assert_eq!(report.request, request);
    }
}

#[test]
fn an_index_of_another_commit_time_zone_or_configuration_is_refused() {
    let store = store();
    let refused = resolve_address(
        &store,
        &CommitId::from_bytes([6; 20]),
        rules(&zone(), &PERMALINKS),
        "/",
        today(),
    )
    .unwrap_err();
    assert_eq!(refused.kind(), "other_commit");
    let refused = resolve_address(
        &store,
        &CommitId::from_bytes(COMMIT),
        rules(&TimeZoneName::utc(), &PERMALINKS),
        "/",
        today(),
    )
    .unwrap_err();
    assert_eq!(refused.kind(), "other_time_zone");
    let other = Permalinks {
        per_page: domain::address::PerPage::new(3).unwrap(),
        ..Permalinks::default()
    };
    let refused = resolve_address(
        &store,
        &CommitId::from_bytes(COMMIT),
        rules(&zone(), &other),
        "/",
        today(),
    )
    .unwrap_err();
    assert_eq!(refused, ListError::OtherConfiguration);
    // The segment of feeds is part of what the index was built with (specs/031-feeds).
    let other = Permalinks {
        feeds: None,
        ..Permalinks::default()
    };
    let refused = resolve_address(
        &store,
        &CommitId::from_bytes(COMMIT),
        rules(&zone(), &other),
        "/",
        today(),
    )
    .unwrap_err();
    assert_eq!(refused, ListError::OtherConfiguration);
    let redirects = domain::redirect::Redirects::new(false, Vec::new()).unwrap();
    let zone = zone();
    let refused = resolve_address(
        &store,
        &CommitId::from_bytes(COMMIT),
        SiteRules {
            redirects: &redirects,
            ..rules(&zone, &PERMALINKS)
        },
        "/",
        today(),
    )
    .unwrap_err();
    assert_eq!(refused, ListError::OtherConfiguration);
}

#[test]
fn a_missing_stale_or_damaged_index_is_refused() {
    let stale = FakeIndexStore::default().with_index(build(1), &items());
    for (store, kind) in [
        (FakeIndexStore::default(), "no_index"),
        (stale, "stale_index"),
        (store().damaged(), "damaged_index"),
    ] {
        let refused = resolve(&store, "/").unwrap_err();
        assert_eq!(refused.kind(), kind);
    }
}
