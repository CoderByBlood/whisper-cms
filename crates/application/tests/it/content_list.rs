//! Contract tests of `list_content` (specs/011-publishing-states contracts/library-api.md, US5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::SiteRules;
use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexedItem, PROGRAM};
use application::visibility::{ContentListing, ListError, ListedItem, list_content};
use domain::address::Address;
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus, ContentTypes,
    Page, Taxonomies, WrittenDate,
};
use domain::repository::CommitId;
use jiff::Timestamp;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};
use testkit::fakes::FakeIndexStore;

const COMMIT: [u8; 20] = [5; 20];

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
        taxonomies: domain::content::Taxonomies::default(),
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

fn store_of(items: &[IndexedItem]) -> FakeIndexStore {
    FakeIndexStore::default().with_index(build(INDEX_SCHEMA_VERSION), items)
}

fn at(text: &str) -> Timestamp {
    let written = WrittenDate::parse(text).unwrap();
    ContentDate::new(written, &zone()).unwrap().instant()
}

/// The rules of a site of `zone` and the default types.
fn rules(zone: &TimeZoneName) -> SiteRules<'_> {
    SiteRules {
        zone,
        taxonomies: &TAXONOMIES,
        types: &TYPES,
        permalinks: testkit::content::default_permalinks(),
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

static TAXONOMIES: std::sync::LazyLock<Taxonomies> = std::sync::LazyLock::new(Taxonomies::default);
static TYPES: std::sync::LazyLock<ContentTypes> = std::sync::LazyLock::new(ContentTypes::default);

fn list(store: &FakeIndexStore, moment: Timestamp) -> Result<ContentListing, ListError> {
    list_content(
        store,
        &CommitId::from_bytes(COMMIT),
        rules(&zone()),
        moment,
        None,
    )
}

fn id(kind: ContentKind, path: &str) -> ContentId {
    ContentId::new(kind, ContentPath::new(path).unwrap())
}

/// The path and visibility of each listed item, in order.
fn shown(items: &[ListedItem]) -> Vec<(&str, bool)> {
    items
        .iter()
        .map(|item| (item.id.path().as_str(), item.visible))
        .collect()
}

#[test]
fn every_item_is_listed_with_its_status_and_visibility_at_the_moment() {
    let moment = at("2026-12-17T12:00:00Z");
    let hello_address = Address::new(["2026", "hello"]).unwrap();
    let items: Vec<IndexedItem> = sample_indexed_items()
        .into_iter()
        .map(|item| {
            if item.item.id() == id(ContentKind::Post, "2026/hello") {
                item.with_address(Some(hello_address.clone()))
            } else {
                item
            }
        })
        .collect();
    let listing = list(&store_of(&items), moment).unwrap();
    assert_eq!(listing.commit, CommitId::from_bytes(COMMIT));
    assert_eq!(listing.moment, moment);
    // Every post, newest first as administration lists them.
    assert_eq!(
        shown(&listing.posts),
        [
            ("2027/coming", false),
            ("2027/soon", false),
            ("2026/hello", true),
            ("2026/same-day-a", true),
            ("2026/same-day-b", true),
            ("2026/notes", false),
            ("draft", false),
            ("undated-a", false),
            ("undated-z", false),
        ]
    );
    // Every page, depth first, each page's children by slug.
    assert_eq!(
        shown(&listing.pages),
        [
            ("about", true),
            ("about/team", false),
            ("docs", false),
            ("docs/guide", false),
            ("docs/guide/start", false),
            ("events", false),
            ("events/launch", false),
            ("news", true),
            ("news/archive", true),
        ]
    );
    assert_eq!(listing.next_change, Some(at("2027-01-15")));
    let hello = listing.posts.get(2).unwrap();
    assert_eq!(
        hello,
        &ListedItem {
            id: id(ContentKind::Post, "2026/hello"),
            status: ContentStatus::Published,
            date: Some(
                ContentDate::new(
                    WrittenDate::parse("2026-12-17T03:45:00.5Z").unwrap(),
                    &zone()
                )
                .unwrap()
            ),
            sticky: true,
            visible: true,
            address: Some(hello_address),
        }
    );
    let notes = listing.posts.get(5).unwrap();
    assert_eq!(
        (notes.status, notes.sticky),
        (ContentStatus::Private, false)
    );
    let about = listing.pages.first().unwrap();
    assert_eq!(
        (about.status, about.date, about.sticky, &about.address),
        (ContentStatus::Published, None, false, &None)
    );
}

#[test]
fn a_listing_changes_only_at_the_next_change() {
    let store = store_of(&sample_indexed_items());
    let soon = at("2027-01-15");
    let before = list(&store, soon - jiff::SignedDuration::from_nanos(1)).unwrap();
    let after = list(&store, soon).unwrap();
    let visible = |listing: &ContentListing, path: &str| {
        listing
            .posts
            .iter()
            .find(|item| item.id.path().as_str() == path)
            .unwrap()
            .visible
    };
    assert!(!visible(&before, "2027/soon"));
    assert!(visible(&after, "2027/soon"));
    assert_eq!(before.next_change, Some(soon));
    assert_eq!(list(&store, at("2027-03-01")).unwrap().next_change, None);
}

/// Said before everything else that differs too.
#[test]
fn an_index_of_another_program_is_refused() {
    let build = IndexBuild {
        program: "0.0.1".to_owned(),
        ..build(INDEX_SCHEMA_VERSION)
    };
    let store = FakeIndexStore::default().with_index(build, &[]);
    let utc = TimeZoneName::utc();
    for commit in [COMMIT, [6; 20]] {
        let refused = list_content(
            &store,
            &CommitId::from_bytes(commit),
            rules(&utc),
            Timestamp::UNIX_EPOCH,
            None,
        )
        .unwrap_err();
        assert_eq!(
            refused,
            ListError::OtherProgram {
                index: "0.0.1".to_owned(),
                program: PROGRAM,
            }
        );
        assert_eq!(refused.kind(), "other_program");
        assert_eq!(
            refused.to_string(),
            format!(
                "the content index was built by WhisperCMS 0.0.1, and this is {PROGRAM}; \
                 run `whisper rebuild-index`, then try again"
            )
        );
    }
}

#[test]
fn an_index_of_another_commit_or_time_zone_is_refused() {
    let store = store_of(&sample_indexed_items());
    let other = CommitId::from_bytes([6; 20]);
    let refused =
        list_content(&store, &other, rules(&zone()), Timestamp::UNIX_EPOCH, None).unwrap_err();
    assert_eq!(
        refused,
        ListError::OtherCommit {
            index: CommitId::from_bytes(COMMIT),
            checked_out: other,
        }
    );
    assert_eq!(refused.kind(), "other_commit");
    assert_eq!(
        refused.to_string(),
        "the content index was built from commit 050505050505, but 060606060606 is checked out; \
         run `whisper rebuild-index`, then try again"
    );
    let utc = TimeZoneName::utc();
    let refused = list_content(
        &store,
        &CommitId::from_bytes(COMMIT),
        rules(&utc),
        Timestamp::UNIX_EPOCH,
        None,
    )
    .unwrap_err();
    assert_eq!(
        refused,
        ListError::OtherTimeZone {
            index: zone(),
            site: utc,
        }
    );
    assert_eq!(refused.kind(), "other_time_zone");
    assert_eq!(
        refused.to_string(),
        "the content index was built with the time zone Europe/London, but the site's is UTC; \
         run `whisper rebuild-index`, then try again"
    );
}

/// specs/036-content-components research R9: its content shows other components than the site has.
#[test]
fn an_index_with_other_components_is_refused() {
    let components = testkit::components::of_plugins(&["acme/shop"]);
    let (store, zone) = (store_of(&sample_indexed_items()), zone());
    let commit = CommitId::from_bytes(COMMIT);
    let list = |components| {
        let rules = rules(&zone).with_components(components);
        list_content(&store, &commit, rules, Timestamp::UNIX_EPOCH, None)
    };
    assert!(list(domain::component::Components::NONE).is_ok());
    let refused = list(&components).unwrap_err();
    assert_eq!(refused, ListError::OtherConfiguration);
    assert!(
        refused.to_string().contains("with other components"),
        "{refused}"
    );
}

#[test]
fn a_missing_stale_or_damaged_index_is_refused() {
    let items = sample_indexed_items();
    let stale = FakeIndexStore::default().with_index(build(1), &items);
    for (store, kind) in [
        (FakeIndexStore::default(), "no_index"),
        (stale, "stale_index"),
        (store_of(&items).damaged(), "damaged_index"),
    ] {
        let refused = list(&store, Timestamp::UNIX_EPOCH).unwrap_err();
        assert!(matches!(refused, ListError::Index(_)), "{refused:?}");
        assert_eq!(refused.kind(), kind);
        assert!(refused.to_string().contains("content index"), "{refused}");
    }
    // A rebuild that runs refuses no reader.
    let store = store_of(&items).being_rebuilt();
    assert!(list(&store, Timestamp::UNIX_EPOCH).is_ok());
    let unwritable = ListError::from(IndexError::Unwritable {
        path: "index".into(),
        reason: "denied".to_owned(),
    });
    assert_eq!(unwritable.kind(), "io");
}

#[test]
fn pages_that_no_top_page_leads_to_are_not_listed() {
    let about = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.id() == id(ContentKind::Page, "about"))
        .unwrap();
    let page = |at: &str, parent: &str| {
        IndexedItem::new(
            ContentItem::Page(
                Page::new(
                    ContentKind::Page,
                    ContentPath::new(at).unwrap(),
                    about.item.details().clone(),
                    Some(ContentPath::new(parent).unwrap()),
                )
                .unwrap(),
            ),
            String::new(),
        )
    };
    // A damaged index: `a` and `b` are each other's parent.
    let looped = [page("a", "b"), page("b", "a"), about.clone()];
    let listing = list(&store_of(&looped), Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!(shown(&listing.pages), [("about", true)]);
}

/// A store whose index declares the sample types and holds the sample items and their custom
/// copies.
fn typed_store() -> FakeIndexStore {
    let items: Vec<IndexedItem> = sample_indexed_items()
        .into_iter()
        .chain(testkit::content::sample_custom_items())
        .collect();
    let build = IndexBuild {
        types: testkit::content::sample_types(),
        ..build(INDEX_SCHEMA_VERSION)
    };
    FakeIndexStore::default().with_index(build, &items)
}

fn custom(slug: &str) -> ContentKind {
    ContentKind::Custom(domain::content::TypeSlug::new(slug).unwrap())
}

#[test]
fn custom_kinds_follow_pages_by_slug_each_in_its_shape_s_order() {
    let types = testkit::content::sample_types();
    let rules = SiteRules {
        zone: &zone(),
        taxonomies: &TAXONOMIES,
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
    };
    let moment = at("2026-12-17T12:00:00Z");
    let commit = CommitId::from_bytes(COMMIT);
    let all = list_content(&typed_store(), &commit, rules, moment, None).unwrap();
    let kinds: Vec<(ContentKind, bool)> = all
        .custom
        .iter()
        .map(|listed| (listed.kind, listed.hierarchical))
        .collect();
    assert_eq!(kinds, [(custom("docs"), true), (custom("recipes"), false)]);
    let paths = |items: &[ListedItem]| -> Vec<String> {
        items
            .iter()
            .map(|item| item.id.path().as_str().to_owned())
            .collect()
    };
    // A copy of the posts and pages in each shape lists as they do, in the same order.
    assert_eq!(paths(&all.custom[1].items), paths(&all.posts));
    assert_eq!(paths(&all.custom[0].items), paths(&all.pages));
    assert!(all.custom[1].items.iter().any(|item| item.sticky));
    assert!(all.custom[0].items.iter().all(|item| !item.sticky));
    assert!(all.custom.iter().all(|listed| {
        listed
            .items
            .iter()
            .all(|item| item.id.kind() == listed.kind)
    }));

    let only = list_content(
        &typed_store(),
        &commit,
        rules,
        moment,
        Some(custom("recipes")),
    )
    .unwrap();
    assert_eq!((only.posts.len(), only.pages.len()), (0, 0));
    assert_eq!(only.custom.len(), 1);
    assert_eq!(only.custom[0].items, all.custom[1].items);
    assert_eq!(only.next_change, all.next_change);
    let posts = list_content(
        &typed_store(),
        &commit,
        rules,
        moment,
        Some(ContentKind::Post),
    )
    .unwrap();
    assert_eq!(posts.posts, all.posts);
    assert_eq!((posts.pages.len(), posts.custom.len()), (0, 0));
    let pages = list_content(
        &typed_store(),
        &commit,
        rules,
        moment,
        Some(ContentKind::Page),
    )
    .unwrap();
    assert_eq!(pages.pages, all.pages);
    let undeclared = list_content(
        &typed_store(),
        &commit,
        rules,
        moment,
        Some(custom("events")),
    )
    .unwrap();
    assert_eq!(
        (
            undeclared.posts.len(),
            undeclared.pages.len(),
            undeclared.custom.len()
        ),
        (0, 0, 0)
    );
}

#[test]
fn an_index_of_other_types_is_refused() {
    let refused = list(&typed_store(), Timestamp::UNIX_EPOCH).unwrap_err();
    assert_eq!(refused, ListError::OtherConfiguration);
    // Addresses depend on the permalinks and taxonomies' bases too (FR-011).
    for (name, permalinks) in testkit::content::sample_permalinks() {
        let differs = &permalinks != testkit::content::default_permalinks();
        let build = IndexBuild {
            permalinks,
            ..build(INDEX_SCHEMA_VERSION)
        };
        let store = FakeIndexStore::default().with_index(build, &sample_indexed_items());
        let refused = list(&store, Timestamp::UNIX_EPOCH).err();
        assert_eq!(
            refused,
            differs.then_some(ListError::OtherConfiguration),
            "{name}"
        );
    }
    let build = IndexBuild {
        taxonomies: testkit::content::sample_taxonomies(),
        ..build(INDEX_SCHEMA_VERSION)
    };
    let store = FakeIndexStore::default().with_index(build, &sample_indexed_items());
    assert_eq!(
        list(&store, Timestamp::UNIX_EPOCH).unwrap_err(),
        ListError::OtherConfiguration
    );
    assert_eq!(refused.kind(), "other_configuration");
    assert!(
        refused.to_string().contains("whisper rebuild-index"),
        "{refused}"
    );
}
