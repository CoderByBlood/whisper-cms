//! The queries of an index and `ancestors`, with `FakeIndexStore` and the sample items (FR-007;
//! acceptance scenarios of US2).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexStore, IndexedItem, ancestors,
};
use domain::configuration::TimeZoneName;
use domain::content::{ContentId, ContentKind, ContentPath, Slug};
use domain::repository::CommitId;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};
use testkit::fakes::{FakeIndex, FakeIndexStore};

fn index() -> FakeIndex {
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([5; 20]),
        zone: TimeZoneName::parse(SAMPLE_ZONE).unwrap(),
        posts: 6,
        pages: 5,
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
    };
    FakeIndexStore::default()
        .with_index(build, &sample_indexed_items())
        .open()
        .unwrap()
}

fn path(text: &str) -> ContentPath {
    ContentPath::new(text).unwrap()
}

fn post(text: &str) -> ContentId {
    ContentId::new(ContentKind::Post, path(text))
}

fn page(text: &str) -> ContentId {
    ContentId::new(ContentKind::Page, path(text))
}

fn slug(text: &str) -> Slug {
    Slug::new(text).unwrap()
}

fn sample(id: &ContentId) -> IndexedItem {
    sample_indexed_items()
        .into_iter()
        .find(|item| &item.item.id() == id)
        .unwrap()
}

#[test]
fn every_item_is_found_by_identity_with_its_body() {
    let index = index();
    for item in sample_indexed_items() {
        assert_eq!(index.get(&item.item.id()), Ok(Some(item)));
    }
    assert_eq!(index.get(&post("nowhere")), Ok(None));
    assert_eq!(index.get(&page("2026/hello")), Ok(None));
}

#[test]
fn posts_are_found_by_slug_and_pages_by_slug_under_their_parent() {
    let index = index();
    assert_eq!(
        index.by_slug(ContentKind::Post, None, &slug("same-day-a")),
        Ok(Some(sample(&post("2026/same-day-a"))))
    );
    assert_eq!(
        index.by_slug(ContentKind::Post, None, &slug("about")),
        Ok(None)
    );
    assert_eq!(
        index.by_slug(ContentKind::Page, None, &slug("docs")),
        Ok(Some(sample(&page("docs"))))
    );
    assert_eq!(
        index.by_slug(ContentKind::Page, Some(&path("about")), &slug("équipe")),
        Ok(Some(sample(&page("about/team"))))
    );
    assert_eq!(
        index.by_slug(ContentKind::Page, Some(&path("docs/guide")), &slug("start")),
        Ok(Some(sample(&page("docs/guide/start"))))
    );
    assert_eq!(
        index.by_slug(ContentKind::Page, None, &slug("guide")),
        Ok(None)
    );
    assert_eq!(
        index.by_slug(ContentKind::Page, Some(&path("docs")), &slug("start")),
        Ok(None)
    );
}

#[test]
fn posts_come_newest_first_with_ties_by_path_and_undated_last() {
    let index = index();
    // Every post whatever its status: administration lists drafts, scheduled, and private ones.
    let all = [
        post("2027/coming"),
        post("2027/soon"),
        post("2026/hello"),
        post("2026/same-day-a"),
        post("2026/same-day-b"),
        post("2026/notes"),
        post("draft"),
        post("undated-a"),
        post("undated-z"),
    ];
    assert_eq!(
        index.newest_first(ContentKind::Post, 0, u64::MAX),
        Ok(all.to_vec())
    );
    assert_eq!(
        index.newest_first(ContentKind::Post, 1, 2),
        Ok(all.get(1..3).unwrap().to_vec())
    );
    assert_eq!(
        index.newest_first(ContentKind::Post, 5, 10),
        Ok(all.get(5..).unwrap().to_vec())
    );
    assert_eq!(index.newest_first(ContentKind::Post, 9, 10), Ok(Vec::new()));
    assert_eq!(
        index.newest_first(ContentKind::Post, u64::MAX, 1),
        Ok(Vec::new())
    );
    assert_eq!(index.newest_first(ContentKind::Post, 0, 0), Ok(Vec::new()));
}

#[test]
fn children_come_in_slug_order() {
    let index = index();
    assert_eq!(
        index.children(ContentKind::Page, None, None),
        Ok(vec![
            page("about"),
            page("docs"),
            page("events"),
            page("news")
        ])
    );
    assert_eq!(
        index.children(ContentKind::Page, Some(&path("about")), None),
        Ok(vec![page("about/team")])
    );
    assert_eq!(
        index.children(ContentKind::Page, Some(&path("docs")), None),
        Ok(vec![page("docs/guide")])
    );
    assert_eq!(
        index.children(ContentKind::Page, Some(&path("docs/guide")), None),
        Ok(vec![page("docs/guide/start")])
    );
    assert_eq!(
        index.children(ContentKind::Page, Some(&path("docs/guide/start")), None),
        Ok(Vec::new())
    );
    assert_eq!(
        index.children(ContentKind::Page, Some(&path("nowhere")), None),
        Ok(Vec::new())
    );
}

#[test]
fn ancestors_come_nearest_first() {
    let index = index();
    assert_eq!(
        ancestors(&index, &path("docs/guide/start")),
        Ok(vec![page("docs/guide"), page("docs")])
    );
    assert_eq!(
        ancestors(&index, &path("about/team")),
        Ok(vec![page("about")])
    );
    assert_eq!(ancestors(&index, &path("about")), Ok(Vec::new()));
    assert_eq!(ancestors(&index, &path("nowhere")), Ok(Vec::new()));
    // A post's path names no page.
    assert_eq!(ancestors(&index, &path("2026/hello")), Ok(Vec::new()));
}

/// A page with `parent`, from the sample page `about`.
fn page_item(at: &str, parent: Option<&str>) -> IndexedItem {
    let about = sample(&page("about"));
    let details = about.item.details().clone();
    IndexedItem::new(
        domain::content::ContentItem::Page(
            domain::content::Page::new(ContentKind::Page, path(at), details, parent.map(path))
                .unwrap(),
        ),
        String::new(),
    )
}

fn damaged_index(items: &[IndexedItem]) -> FakeIndex {
    let build = index().build().clone();
    FakeIndexStore::default()
        .with_index(build, items)
        .open()
        .unwrap()
}

#[test]
fn ancestors_stop_at_a_loop_or_a_parent_the_index_lacks() {
    let looped = damaged_index(&[page_item("a", Some("b")), page_item("b", Some("a"))]);
    assert_eq!(ancestors(&looped, &path("a")), Ok(vec![page("b")]));
    let orphan = damaged_index(&[page_item("x", Some("gone"))]);
    assert_eq!(ancestors(&orphan, &path("x")), Ok(Vec::new()));
}

/// An index that answers a page's identity with the post at the same path.
struct PostsForPages(FakeIndex);

impl ContentIndex for PostsForPages {
    fn states(
        &self,
    ) -> Result<
        std::collections::BTreeMap<application::index::RecordName, application::index::RecordState>,
        application::index::IndexError,
    > {
        self.0.states()
    }

    fn asked_for(
        &self,
        asked: &application::index::Asked,
    ) -> Result<
        std::collections::BTreeSet<domain::content::ContentId>,
        application::index::IndexError,
    > {
        self.0.asked_for(asked)
    }

    fn former(
        &self,
    ) -> Result<
        std::collections::BTreeMap<domain::address::Target, Vec<application::index::FormerAddress>>,
        application::index::IndexError,
    > {
        self.0.former()
    }

    fn search(
        &self,
        moment: jiff::Timestamp,
        search: &application::index::Search<'_>,
        offset: u64,
        limit: u64,
    ) -> Result<application::index::Matches, application::index::IndexError> {
        self.0.search(moment, search, offset, limit)
    }

    fn build(&self) -> &IndexBuild {
        self.0.build()
    }

    fn pattern(
        &self,
        name: &domain::content::PatternName,
    ) -> Result<Option<String>, application::index::IndexError> {
        self.0.pattern(name)
    }

    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, application::index::IndexError> {
        self.0.get(&post(id.path().as_str()))
    }

    fn described(
        &self,
        id: &ContentId,
    ) -> Result<Option<IndexedItem>, application::index::IndexError> {
        self.0.described(&post(id.path().as_str()))
    }

    fn content(
        &self,
        id: &domain::content::ContentId,
    ) -> Result<Option<application::index::StoredContent>, application::index::IndexError> {
        self.0.content(id)
    }

    fn by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, application::index::IndexError> {
        self.0.by_slug(kind, parent, slug)
    }

    fn newest_first(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, application::index::IndexError> {
        self.0.newest_first(kind, offset, limit)
    }

    fn children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        at: Option<jiff::Timestamp>,
    ) -> Result<Vec<ContentId>, application::index::IndexError> {
        self.0.children(kind, parent, at)
    }

    fn visible(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        which: domain::content::Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, application::index::IndexError> {
        self.0.visible(moment, kind, which, offset, limit)
    }

    fn visible_count(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
    ) -> Result<u64, application::index::IndexError> {
        self.0.visible_count(moment, kind)
    }

    fn next_change(
        &self,
        after: jiff::Timestamp,
    ) -> Result<Option<jiff::Timestamp>, application::index::IndexError> {
        self.0.next_change(after)
    }

    fn terms(
        &self,
        taxonomy: &domain::content::TaxonomySlug,
    ) -> Result<Vec<application::index::IndexedTerm>, application::index::IndexError> {
        self.0.terms(taxonomy)
    }

    fn term(
        &self,
        id: &domain::content::TermId,
    ) -> Result<Option<application::index::IndexedTerm>, application::index::IndexError> {
        self.0.term(id)
    }

    fn term_items(
        &self,
        moment: jiff::Timestamp,
        term: &domain::content::TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        self.0.term_items(moment, term, kind, offset, limit)
    }

    fn filtered(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        terms: &[domain::content::TermId],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        self.0.filtered(moment, kind, terms, offset, limit)
    }

    fn query(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        query: &application::index::FieldQuery,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        self.0.query(moment, kind, query, offset, limit)
    }

    fn redirect(
        &self,
        key: &domain::address::AddressKey,
    ) -> Result<Option<domain::redirect::StoredRedirect>, application::index::IndexError> {
        self.0.redirect(key)
    }

    fn redirects(
        &self,
        after: Option<&domain::address::AddressKey>,
        limit: u64,
    ) -> Result<Vec<domain::redirect::StoredRedirect>, application::index::IndexError> {
        self.0.redirects(after, limit)
    }

    fn by_address(
        &self,
        key: &domain::address::AddressKey,
    ) -> Result<Option<domain::address::Target>, application::index::IndexError> {
        self.0.by_address(key)
    }

    fn around(
        &self,
        moment: jiff::Timestamp,
        id: &domain::content::ContentId,
    ) -> Result<application::index::Around, application::index::IndexError> {
        self.0.around(moment, id)
    }

    fn between(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        from: jiff::Timestamp,
        until: jiff::Timestamp,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        self.0.between(moment, kind, from, until, offset, limit)
    }

    fn by_author(
        &self,
        moment: jiff::Timestamp,
        kind: ContentKind,
        author: &domain::policy::IdentityName,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<domain::content::ContentId>, application::index::IndexError> {
        self.0.by_author(moment, kind, author, offset, limit)
    }
}

#[test]
fn a_page_answered_with_a_post_has_no_ancestors() {
    let index = PostsForPages(index());
    assert_eq!(ancestors(&index, &path("2026/hello")), Ok(Vec::new()));
    // Every other question is answered as the index answers it.
    let query = application::index::FieldQuery::default();
    let moment = jiff::Timestamp::MAX;
    assert_eq!(
        index.query(moment, ContentKind::Post, &query, 0, u64::MAX),
        index
            .0
            .query(moment, ContentKind::Post, &query, 0, u64::MAX)
    );
}
