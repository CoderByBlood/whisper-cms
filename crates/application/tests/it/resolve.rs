//! Contract tests of `Visitors::resolve` for items (specs/014-permalinks-url-resolution
//! contracts/library-api.md, research R5 steps 3 and 6; FR-006 – FR-008, US2).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexStore, IndexedItem};
use application::visibility::Visitors;
use domain::address::{Address, PageNumber, Paged, RequestPath, Resolution, Target};
use domain::configuration::{BaseAddress, TimeZoneName};
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, Details, Page, Slug, WrittenDate,
};
use domain::repository::CommitId;
use jiff::Timestamp;
use testkit::content::{
    SAMPLE_ZONE, sample_indexed_items, sample_indexed_terms, sample_taxonomies,
};
use testkit::fakes::{FakeIndex, FakeIndexStore};
use testkit::resolution::addressed_items;

fn base() -> BaseAddress {
    BaseAddress::parse("https://example.com/blog/").unwrap()
}

fn build() -> IndexBuild {
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([5; 20]),
        zone: TimeZoneName::parse(SAMPLE_ZONE).unwrap(),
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

/// The sample items, and a published page `café`, each with its address.
fn items() -> Vec<IndexedItem> {
    let mut items = sample_indexed_items();
    let about = items
        .iter()
        .find(|item| item.item.id() == page_id("about"))
        .unwrap()
        .clone();
    let cafe = Page::new(
        ContentKind::Page,
        ContentPath::new("cafe").unwrap(),
        Details {
            slug: Slug::new("café").unwrap(),
            ..about.item.details().clone()
        },
        None,
    )
    .unwrap();
    items.push(IndexedItem {
        item: ContentItem::Page(cafe),
        ..about
    });
    addressed_items(&build(), &items)
}

fn index() -> FakeIndex {
    FakeIndexStore::default()
        .with_terms_index(build(), &items(), &sample_indexed_terms())
        .open()
        .unwrap()
}

fn post_id(path: &str) -> ContentId {
    ContentId::new(ContentKind::Post, ContentPath::new(path).unwrap())
}

fn page_id(path: &str) -> ContentId {
    ContentId::new(ContentKind::Page, ContentPath::new(path).unwrap())
}

/// The instant `text` means in the sample zone.
fn at(text: &str) -> Timestamp {
    let written = WrittenDate::parse(text).unwrap();
    ContentDate::new(written, &TimeZoneName::parse(SAMPLE_ZONE).unwrap())
        .unwrap()
        .instant()
}

fn today() -> Timestamp {
    at("2026-12-20")
}

fn resolve(index: &FakeIndex, moment: Timestamp, request: &str) -> Resolution {
    Visitors::new(index, moment)
        .resolve(&RequestPath::parse(request, &base()).unwrap())
        .unwrap()
}

fn address(segments: &[&str]) -> Address {
    Address::new(segments).unwrap()
}

fn item(id: ContentId) -> Paged {
    Paged {
        target: Target::Item(id),
        page: PageNumber::FIRST,
    }
}

/// The address of the item `id` in `items`.
fn address_of(items: &[IndexedItem], id: &ContentId) -> Option<Address> {
    items
        .iter()
        .find(|item| item.item.id() == *id)
        .and_then(|item| item.address.clone())
}

#[test]
fn a_visible_item_is_found_at_its_canonical_address() {
    let index = index();
    assert_eq!(
        resolve(&index, today(), "/blog/2026/12/17/hello-world/"),
        Resolution::Found {
            target: item(post_id("2026/hello")),
            address: address(&["2026", "12", "17", "hello-world"]),
        }
    );
    // A full address under the base address, and a page by its own slug.
    assert_eq!(
        resolve(&index, today(), "https://EXAMPLE.com/blog/about/"),
        Resolution::Found {
            target: item(page_id("about")),
            address: address(&["about"]),
        }
    );
    assert_eq!(
        resolve(&index, today(), "/blog/caf%C3%A9/"),
        Resolution::Found {
            target: item(page_id("cafe")),
            address: address(&["café"]),
        }
    );
}

#[test]
fn a_hidden_item_resolves_exactly_as_an_address_that_names_nothing() {
    let items = items();
    let index = index();
    let unknown = resolve(&index, today(), "/blog/no/such/address/");
    assert_eq!(unknown, Resolution::NotFound);
    // A draft, a private post, posts scheduled for later, and published pages under a draft page.
    let hidden = [
        post_id("draft"),
        post_id("2026/notes"),
        post_id("2027/coming"),
        post_id("2027/soon"),
        page_id("docs"),
        page_id("docs/guide"),
        page_id("docs/guide/start"),
        page_id("about/team"),
    ];
    let mut checked = 0;
    for id in &hidden {
        if let Some(address) = address_of(&items, id) {
            let written = address.written(&base());
            assert_eq!(resolve(&index, today(), &written), unknown, "{written}");
            checked += 1;
        }
    }
    assert!(checked >= 6, "{checked}");
    // A scheduled post is found from its instant, and not a nanosecond before.
    let coming = address_of(&items, &post_id("2027/coming"))
        .unwrap()
        .written(&base());
    let instant: Timestamp = "2027-02-01T08:00:00Z".parse().unwrap();
    let before = instant - jiff::SignedDuration::from_nanos(1);
    assert_eq!(resolve(&index, before, &coming), unknown);
    assert!(matches!(
        resolve(&index, instant, &coming),
        Resolution::Found { .. }
    ));
}

#[test]
fn an_address_written_otherwise_redirects_to_the_canonical_one() {
    let index = index();
    let hello = Resolution::canonical(
        item(post_id("2026/hello")),
        address(&["2026", "12", "17", "hello-world"]),
    );
    // Letter case, a missing trailing `/`, and an encoding of a plain character.
    for request in [
        "/blog/2026/12/17/Hello-World/",
        "/blog/2026/12/17/hello-world",
        "/blog/2026/12/17/hello%2Dworld/",
    ] {
        assert_eq!(resolve(&index, today(), request), hello, "{request}");
    }
    // A character written unencoded, and in decomposed form.
    let cafe = Resolution::canonical(item(page_id("cafe")), address(&["café"]));
    for request in ["/blog/café/", "/blog/cafe%CC%81/", "/blog/CAF%C3%89"] {
        assert_eq!(resolve(&index, today(), request), cafe, "{request}");
    }
    // An item has only its first page: `page/1/` redirects to it, and other pages name nothing.
    assert_eq!(
        resolve(&index, today(), "/blog/about/page/1/"),
        Resolution::canonical(item(page_id("about")), address(&["about"]))
    );
    assert_eq!(
        resolve(&index, today(), "/blog/about/page/2/"),
        Resolution::NotFound
    );
}

#[test]
fn equal_index_moment_and_request_give_equal_answers() {
    let first = index();
    let second = index();
    for request in [
        "/blog/2026/12/17/hello-world/",
        "/blog/2026/12/17/HELLO-WORLD",
        "/blog/about/",
        "/blog/no-such/",
    ] {
        let answer = resolve(&first, today(), request);
        assert_eq!(resolve(&first, today(), request), answer, "{request}");
        assert_eq!(resolve(&second, today(), request), answer, "{request}");
    }
}

// US4: archives, listings, and numbered pages (research R5 steps 2–5, FR-009 – FR-009d).

/// The sample index with each page of an archive or listing holding two items.
fn paged_index() -> FakeIndex {
    let build = IndexBuild {
        permalinks: domain::address::Permalinks {
            per_page: domain::address::PerPage::new(2).unwrap(),
            ..domain::address::Permalinks::default()
        },
        ..build()
    };
    FakeIndexStore::default()
        .with_terms_index(build, &items(), &sample_indexed_terms())
        .open()
        .unwrap()
}

/// What `request` names at `moment`, if it is found as written.
fn found(index: &FakeIndex, moment: Timestamp, request: &str) -> Option<(Target, u32)> {
    match resolve(index, moment, request) {
        Resolution::Found { target, .. } => Some((target.target, target.page.get())),
        _ => None,
    }
}

fn term(taxonomy: &str, path: &str) -> Target {
    Target::Term(domain::content::TermId::new(
        domain::content::TaxonomySlug::new(taxonomy).unwrap(),
        domain::content::TermPath::new(path).unwrap(),
    ))
}

#[test]
fn a_term_archive_is_found_while_its_term_exists() {
    let index = index();
    assert_eq!(
        found(&index, today(), "/blog/category/guides/rust/"),
        Some((term("categories", "guides/rust"), 1))
    );
    // A defined category whose items are all hidden still has its archive.
    assert_eq!(
        found(&index, today(), "/blog/category/hidden/"),
        Some((term("categories", "hidden"), 1))
    );
    // An unknown term, and a tag no file defines whose one post is scheduled for later.
    assert_eq!(
        resolve(&index, today(), "/blog/category/no-such/"),
        Resolution::NotFound
    );
    let launch = "/blog/tag/launch/";
    assert_eq!(resolve(&index, today(), launch), Resolution::NotFound);
    let out: Timestamp = "2027-02-01T08:00:00Z".parse().unwrap();
    assert_eq!(
        found(&index, out, launch),
        Some((term("tags", "launch"), 1))
    );
}

#[test]
fn date_and_author_archives_are_found_only_with_a_visible_item_and_the_posts_always() {
    let index = index();
    let date = |year, month: Option<i8>| Target::Date {
        kind: ContentKind::Post,
        date: domain::address::ArchiveDate::new(year, month, None).unwrap(),
    };
    assert_eq!(
        found(&index, today(), "/blog/2026/12/"),
        Some((date(2026, Some(12)), 1))
    );
    assert_eq!(
        found(&index, today(), "/blog/2026/"),
        Some((date(2026, None), 1))
    );
    // The only post of January 2027 is scheduled for its 15th.
    assert_eq!(
        resolve(&index, today(), "/blog/2027/01/"),
        Resolution::NotFound
    );
    assert_eq!(
        found(&index, at("2027-01-15"), "/blog/2027/01/"),
        Some((date(2027, Some(1)), 1))
    );
    // Not dates at all.
    for request in ["/blog/2026/13/", "/blog/2026/02/30/"] {
        assert_eq!(
            resolve(&index, today(), request),
            Resolution::NotFound,
            "{request}"
        );
    }
    let ana = Target::Author {
        kind: ContentKind::Post,
        name: domain::policy::IdentityName::new("ana").unwrap(),
    };
    assert_eq!(found(&index, today(), "/blog/author/ana/"), Some((ana, 1)));
    assert_eq!(
        resolve(&index, today(), "/blog/author/zoe/"),
        Resolution::NotFound
    );
    // The posts' listing is the home address, also without a visible post.
    let home = Target::Listing(ContentKind::Post);
    assert_eq!(found(&index, today(), "/blog/"), Some((home.clone(), 1)));
    let early = at("2025-01-01");
    assert_eq!(found(&index, early, "/blog/"), Some((home, 1)));
    assert_eq!(
        resolve(&index, early, "/blog/page/2/"),
        Resolution::NotFound
    );
}

#[test]
fn numbered_pages_are_found_up_to_the_last_page_of_visible_items() {
    let index = paged_index();
    // Three posts are visible today: two pages of two.
    let home = Target::Listing(ContentKind::Post);
    assert_eq!(
        found(&index, today(), "/blog/page/2/"),
        Some((home.clone(), 2))
    );
    assert_eq!(
        resolve(&index, today(), "/blog/page/3/"),
        Resolution::NotFound
    );
    assert_eq!(
        resolve(&index, today(), "/blog/page/1/"),
        Resolution::canonical(
            Paged {
                target: home,
                page: PageNumber::FIRST,
            },
            Address::home()
        )
    );
    // A term archive, a date archive, and an author archive, each with three visible posts.
    for archive in ["/blog/category/guides/", "/blog/2026/", "/blog/author/ana/"] {
        let second = format!("{archive}page/2/");
        let third = format!("{archive}page/3/");
        assert!(found(&index, today(), &second).is_some(), "{second}");
        assert_eq!(
            resolve(&index, today(), &third),
            Resolution::NotFound,
            "{third}"
        );
    }
    // A page base in capitals, and a page number with a leading zero.
    assert!(matches!(
        resolve(&index, today(), "/blog/PAGE/2/"),
        Resolution::Redirect { .. }
    ));
    assert_eq!(
        resolve(&index, today(), "/blog/page/02/"),
        Resolution::NotFound
    );
}

/// Whether a page of a search has results is known only once it was searched for, so each is found.
#[test]
fn the_search_page_is_found_with_every_number() {
    let index = paged_index();
    for (request, page) in [
        ("/blog/search/", 1),
        ("/blog/search/page/2/", 2),
        ("/blog/search/page/900/", 900),
    ] {
        assert_eq!(
            found(&index, today(), request),
            Some((Target::Search, page)),
            "{request}"
        );
    }
    let search = Paged {
        target: Target::Search,
        page: PageNumber::FIRST,
    };
    for otherwise in ["/blog/Search/", "/blog/search", "/blog/search/page/1/"] {
        assert_eq!(
            resolve(&index, today(), otherwise),
            Resolution::canonical(search.clone(), address(&["search"])),
            "{otherwise}"
        );
    }
    assert_eq!(
        resolve(&index, today(), "/blog/search/tips/"),
        Resolution::NotFound
    );
}
