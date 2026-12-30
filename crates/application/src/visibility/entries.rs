//! What a feed lists (specs/031-feeds research R2): the newest items of its page. No text is read for that
//! (specs/089-page-feed-repairs research R10).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use domain::address::Target;
use domain::content::{ContentDate, ContentId, Sticky, VisibleFrom};
use domain::feed::FeedOf;
use jiff::Timestamp;

use super::Visitors;
use crate::index::{ContentIndex, IndexError, IndexedItem};

/// The dates of the items with parents, which no index lists by date. They are read when the first feed asks for
/// them, and kept: one of these belongs to one index.
///
/// ```
/// let dates = application::visibility::ItemDates::default();
/// ```
#[derive(Debug, Default)]
pub struct ItemDates(OnceLock<Dates>);

/// The items with parents that have a date, also those that nobody sees yet.
#[derive(Debug, Default)]
struct Dates {
    /// The newest first, and those of one kind with the same date as a listing has them.
    newest: Vec<(Timestamp, VisibleFrom, ContentId)>,
    dates: BTreeMap<ContentId, Timestamp>,
}

impl ItemDates {
    /// Those of `index`, which are read from it the first time. Several who ask at once may each read them, and all get
    /// the same.
    fn of<I: ContentIndex>(&self, index: &I) -> Result<&Dates, IndexError> {
        if let Some(found) = self.0.get() {
            return Ok(found);
        }
        let mut made = Dates::default();
        // Sooner or later, each item is seen that is seen at all.
        let visitors = Visitors::new(index, Timestamp::MAX);
        let types = &index.build().types;
        let with_parents = |kind: &_| types.is_hierarchical(*kind) == Some(true);
        for kind in types.kinds().filter(with_parents) {
            for id in visitors.items(kind, 0, u64::MAX)? {
                if let Some(item) = index.described(&id)?
                    && let Some(date) = dated(&item)
                {
                    made.dates.insert(id.clone(), date);
                    made.newest.push((date, item.visible_from, id));
                }
            }
        }
        made.newest.sort_by_key(|(date, _, _)| Reverse(*date));
        Ok(self.0.get_or_init(|| made))
    }
}

/// The date of `item`, if it has one.
fn dated(item: &IndexedItem) -> Option<Timestamp> {
    let date = item.item.details().dates.date();
    date.map(ContentDate::instant)
}

impl<I: ContentIndex> Visitors<'_, I> {
    /// At most `limit` items for the feed of `of`: of the items that its page shows and that have a date,
    /// the newest first, and those with the same date as the page has them. Sticky items have no
    /// advantage. Nothing tells of an item that visitors do not see, not even their number
    /// (specs/031-feeds research R2). Their bodies are empty, as [`ContentIndex::described`] gives them. `dates` are
    /// those of this index.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn entries(
        &self,
        of: &FeedOf,
        limit: u64,
        dates: &ItemDates,
    ) -> Result<Vec<IndexedItem>, IndexError> {
        let page = of.page();
        let types = &self.index.build().types;
        let most = usize::try_from(limit).unwrap_or(usize::MAX);
        let listing = matches!(page, Target::Listing(_));
        let mut found = Vec::new();
        for kind in self.kinds(&page) {
            if types.is_hierarchical(kind) == Some(true) {
                let kept = dates.of(self.index)?;
                if listing {
                    let seen = kept
                        .newest
                        .iter()
                        .filter(|(_, from, id)| id.kind() == kind && from.at(self.moment));
                    found.extend(
                        seen.take(most)
                            .map(|(date, _, id)| (*date, id.clone(), None)),
                    );
                } else {
                    let held = self.held(&page, kind, 0, u64::MAX)?;
                    let known = |id: ContentId| kept.dates.get(&id).map(|date| (*date, id, None));
                    found.extend(held.into_iter().filter_map(known));
                }
                continue;
            }
            let ids = if listing {
                self.index.visible(self.moment, kind, Sticky::Any, 0, limit)
            } else {
                self.held(&page, kind, 0, limit)
            };
            for id in ids? {
                let item = self.described(&id)?;
                let date = item.as_ref().and_then(dated);
                found.extend(date.map(|date| (date, id, item)));
            }
        }
        found.sort_by_key(|(date, _, _)| Reverse(*date));
        found.truncate(most);
        let read = |(_, id, item): (_, ContentId, Option<_>)| {
            item.map_or_else(|| self.described(&id), |item| Ok(Some(item)))
        };
        let items = found.into_iter().map(read);
        items.filter_map(Result::transpose).collect()
    }
}
