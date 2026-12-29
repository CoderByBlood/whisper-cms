//! An index one read of which fails.

use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};

use application::index::{
    ContentIndex, FieldQuery, IndexBuild, IndexError, IndexedItem, IndexedTerm, Matches, Search,
};
use domain::address::{AddressKey, Target};
use domain::content::{ContentId, ContentKind, ContentPath, Slug, Sticky, TaxonomySlug, TermId};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use jiff::Timestamp;

/// An index whose reads succeed `left` times, and then fail.
pub struct Nth<I> {
    pub index: I,
    pub left: AtomicUsize,
    /// What a search waits for, if anything: once when it begins, and once before it ends.
    pub gates: Option<[Barrier; 2]>,
}

impl<I> Nth<I> {
    /// The error a read fails with.
    pub fn failure() -> IndexError {
        IndexError::Damaged {
            reason: "told to fail".to_owned(),
        }
    }

    fn read(&self) -> Result<&I, IndexError> {
        self.left
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            })
            .map(|_| &self.index)
            .map_err(|_| Self::failure())
    }

    /// `index`, whose reads succeed `left` times.
    pub const fn failing(index: I, left: usize) -> Self {
        Self {
            index,
            left: AtomicUsize::new(left),
            gates: None,
        }
    }

    /// `index`, whose reads all succeed.
    pub const fn never(index: I) -> Self {
        Self {
            index,
            left: AtomicUsize::new(usize::MAX),
            gates: None,
        }
    }
}

type Ids = Result<Vec<ContentId>, IndexError>;

impl<I: ContentIndex> ContentIndex for Nth<I> {
    fn states(
        &self,
    ) -> Result<
        std::collections::BTreeMap<application::index::RecordName, application::index::RecordState>,
        application::index::IndexError,
    > {
        self.read()?.states()
    }

    fn asked_for(
        &self,
        asked: &application::index::Asked,
    ) -> Result<
        std::collections::BTreeSet<domain::content::ContentId>,
        application::index::IndexError,
    > {
        self.read()?.asked_for(asked)
    }

    fn former(
        &self,
    ) -> Result<
        std::collections::BTreeMap<domain::address::Target, Vec<application::index::FormerAddress>>,
        application::index::IndexError,
    > {
        self.read()?.former()
    }

    fn build(&self) -> &IndexBuild {
        self.index.build()
    }

    fn pattern(
        &self,
        name: &domain::content::PatternName,
    ) -> Result<Option<String>, application::index::IndexError> {
        self.read()?.pattern(name)
    }

    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.read()?.get(id)
    }

    fn described(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.read()?.described(id)
    }

    fn content(
        &self,
        id: &domain::content::ContentId,
    ) -> Result<Option<application::index::StoredContent>, application::index::IndexError> {
        self.read()?.content(id)
    }

    fn by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        self.read()?.by_slug(kind, parent, slug)
    }

    fn newest_first(&self, kind: ContentKind, offset: u64, limit: u64) -> Ids {
        self.read()?.newest_first(kind, offset, limit)
    }

    fn children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        at: Option<Timestamp>,
    ) -> Ids {
        self.read()?.children(kind, parent, at)
    }

    fn visible(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        which: Sticky,
        offset: u64,
        limit: u64,
    ) -> Ids {
        self.read()?.visible(moment, kind, which, offset, limit)
    }

    fn search(
        &self,
        moment: Timestamp,
        search: &Search<'_>,
        offset: u64,
        limit: u64,
    ) -> Result<Matches, IndexError> {
        for gate in self.gates.iter().flatten() {
            gate.wait();
        }
        self.read()?.search(moment, search, offset, limit)
    }

    fn visible_count(&self, moment: Timestamp, kind: ContentKind) -> Result<u64, IndexError> {
        self.read()?.visible_count(moment, kind)
    }

    fn next_change(&self, after: Timestamp) -> Result<Option<Timestamp>, IndexError> {
        self.read()?.next_change(after)
    }

    fn terms(&self, taxonomy: &TaxonomySlug) -> Result<Vec<IndexedTerm>, IndexError> {
        self.read()?.terms(taxonomy)
    }

    fn term(&self, id: &TermId) -> Result<Option<IndexedTerm>, IndexError> {
        self.read()?.term(id)
    }

    fn term_items(
        &self,
        moment: Timestamp,
        term: &TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Ids {
        self.read()?.term_items(moment, term, kind, offset, limit)
    }

    fn filtered(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        terms: &[TermId],
        offset: u64,
        limit: u64,
    ) -> Ids {
        self.read()?.filtered(moment, kind, terms, offset, limit)
    }

    fn query(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        query: &FieldQuery,
        offset: u64,
        limit: u64,
    ) -> Ids {
        self.read()?.query(moment, kind, query, offset, limit)
    }

    fn by_address(&self, key: &AddressKey) -> Result<Option<Target>, IndexError> {
        self.read()?.by_address(key)
    }

    fn around(
        &self,
        moment: Timestamp,
        id: &domain::content::ContentId,
    ) -> Result<application::index::Around, application::index::IndexError> {
        self.read()?.around(moment, id)
    }

    fn between(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        from: Timestamp,
        until: Timestamp,
        offset: u64,
        limit: u64,
    ) -> Ids {
        self.read()?
            .between(moment, kind, from, until, offset, limit)
    }

    fn by_author(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        author: &IdentityName,
        offset: u64,
        limit: u64,
    ) -> Ids {
        self.read()?.by_author(moment, kind, author, offset, limit)
    }

    fn redirect(&self, key: &AddressKey) -> Result<Option<StoredRedirect>, IndexError> {
        self.read()?.redirect(key)
    }

    fn redirects(
        &self,
        after: Option<&AddressKey>,
        limit: u64,
    ) -> Result<Vec<StoredRedirect>, IndexError> {
        self.read()?.redirects(after, limit)
    }
}
