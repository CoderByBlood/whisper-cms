//! Reading rendered content without keeping it (specs/038-sitemaps-discovery research R4).

use std::collections::BTreeSet;
use std::sync::Arc;

use domain::address::Target;
use domain::content::{ContentId, ContentKind};
use domain::html::RenderedContent;
use jiff::Timestamp;

use super::ports::{Kept, KeptPrepared, Prepared, RenderedItems, Validity};

/// What `kept` has, for one who reads every item of a site once: the content of none is kept, as it would push
/// out what visitors ask for.
#[derive(Clone, Copy, Debug)]
pub struct InPassing<'a, K>(pub &'a K);

impl<K: RenderedItems> RenderedItems for InPassing<'_, K> {
    fn get_or_make<E>(
        &self,
        _: &ContentId,
        _: Timestamp,
        make: impl FnOnce() -> Result<Kept, E>,
    ) -> Result<(Arc<RenderedContent>, bool), E> {
        make().map(|made| (made.content, true))
    }

    fn get_or_count<E>(
        &self,
        target: &Target,
        kind: ContentKind,
        moment: Timestamp,
        count: impl FnOnce() -> Result<(u64, Validity), E>,
    ) -> Result<u64, E> {
        self.0.get_or_count(target, kind, moment, count)
    }

    fn get_or_prepare<E>(
        &self,
        moment: Timestamp,
        make: impl FnOnce() -> Result<KeptPrepared, E>,
    ) -> Result<Arc<Prepared>, E> {
        self.0.get_or_prepare(moment, make)
    }

    /// Whoever reads in passing keeps nothing to begin with.
    fn without(&self, _: &BTreeSet<ContentId>) -> Self {
        Self(self.0)
    }
}
