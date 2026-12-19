//! An index one read of which fails.

use std::cell::Cell;

use application::index::{
    ContentIndex, FieldQuery, IndexBuild, IndexError, IndexedItem, IndexedTerm,
};
use domain::address::{AddressKey, Target};
use domain::content::{ContentId, ContentKind, ContentPath, Slug, Sticky, TaxonomySlug, TermId};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use jiff::Timestamp;

/// An index whose reads succeed `left` times, and then fail.
pub struct Nth<I> {
    pub index: I,
    pub left: Cell<usize>,
}

impl<I> Nth<I> {
    /// The error a read fails with.
    pub fn failure() -> IndexError {
        IndexError::Damaged {
            reason: "told to fail".to_owned(),
        }
    }

    fn read(&self) -> Result<&I, IndexError> {
        let left = self.left.get().checked_sub(1).ok_or_else(Self::failure)?;
        self.left.set(left);
        Ok(&self.index)
    }
}

type Ids = Result<Vec<ContentId>, IndexError>;

impl<I: ContentIndex> ContentIndex for Nth<I> {
    fn build(&self) -> &IndexBuild {
        self.index.build()
    }

    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.read()?.get(id)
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

    fn children(&self, kind: ContentKind, parent: Option<&ContentPath>) -> Ids {
        self.read()?.children(kind, parent)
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
