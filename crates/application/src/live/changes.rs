//! What visitors find different between two states of the published content
//! (specs/039-live-content-updates research R13).

use std::collections::{BTreeMap, BTreeSet};

use domain::address::{Address, MAX_REQUEST};
use domain::content::{
    Assignments, ContentChange, ContentId, ContentItem, ContentKind, ContentStatus, Details, TermId,
};
use domain::html::RenderedContent;
use domain::media::LocalFacts;
use jiff::{SignedDuration, Timestamp};

use crate::content::SiteRules;
use crate::index::{Asked, ContentIndex, IndexError, IndexedItem, RecordName, RecordState};
use crate::markup::ContentMarkup;
use crate::visibility::Visitors;

/// The published content of one commit at one moment.
#[derive(Debug)]
pub struct Published<'a, I, K> {
    /// What visitors see.
    pub visitors: Visitors<'a, I>,
    /// The rules of the site at the commit.
    pub rules: SiteRules<'a>,
    /// Renders bodies whose stored HTML is not right at the moment.
    pub markup: &'a K,
}

/// What visitors see at an item, apart from its address.
#[derive(Debug, PartialEq)]
struct Shown {
    /// With each field, and without what is only written or decides who sees it.
    details: Details,
    sticky: bool,
    /// The names of its terms.
    terms: BTreeMap<TermId, Option<String>>,
    media: Vec<LocalFacts>,
    content: Option<RenderedContent>,
}

/// An item of a kind at an address.
type Place = (ContentKind, Address);

impl<I: ContentIndex, K: ContentMarkup> Published<'_, I, K> {
    /// What visitors see of the item `id`, and where; `None` if they cannot find it: it is hidden, is not there, or
    /// has no address that a request can have.
    fn seen(&self, id: &ContentId) -> Result<Option<(Place, Shown)>, IndexError> {
        let Some(item) = self.visitors.item(id)? else {
            return Ok(None);
        };
        let address = item.address.clone();
        let address = address.filter(|address| address.to_string().len() <= MAX_REQUEST);
        let place = address.map(|address| (id.kind(), address));
        place
            .map(|place| self.shown(item).map(|shown| (place, shown)))
            .transpose()
    }

    /// What visitors see at the visible `item`.
    fn shown(&self, item: IndexedItem) -> Result<Shown, IndexError> {
        let index = self.visitors.index();
        let name = |id: &TermId| {
            let term = index.term(id);
            term.map(|term| {
                let name = term.map(|term| term.term.name().as_str().to_owned());
                (id.clone(), name)
            })
        };
        let terms: Result<_, _> = item.terms.iter().map(name).collect();
        let content = self.content(&item);
        terms.and_then(|terms| {
            content.map(|content| Shown {
                details: Details {
                    status: ContentStatus::Published,
                    terms: Assignments::default(),
                    fields: self.visitors.completed(&item),
                    ..item.item.details().clone()
                },
                sticky: matches!(&item.item, ContentItem::Post(post) if post.sticky()),
                terms,
                media: item.media,
                content,
            })
        })
    }

    /// The HTML of `item` as visitors are answered; `None` for a body that is over a limit.
    fn content(&self, item: &IndexedItem) -> Result<Option<RenderedContent>, IndexError> {
        let moment = self.visitors.moment();
        let stored = self.visitors.index().content(&item.item.id())?;
        let stored = stored.filter(|stored| stored.from.is_none_or(|from| from <= moment));
        match stored {
            Some(stored) => Ok(Some(stored.content)),
            None => { self.visitors.render(self.markup, self.rules, item) }.map(Result::ok),
        }
    }

    /// The items that visitors see now and did not see at the `earlier` moment, or the other way around, as time goes
    /// by: it need not go forward.
    fn came_since(&self, earlier: Timestamp) -> Result<Vec<ContentId>, IndexError> {
        let index = self.visitors.index();
        let now = self.visitors.moment();
        let (first, last) = (earlier.min(now), earlier.max(now));
        if index.next_change(first)?.is_none_or(|next| next > last) {
            return Ok(Vec::new());
        }
        let after = last.checked_add(SignedDuration::from_secs(1));
        let after = after.unwrap_or(Timestamp::MAX);
        let mut came = Vec::new();
        for of in index.build().types.iter() {
            let kind = of.kind();
            if of.hierarchical() {
                let at = |moment| Visitors::new(index, moment).items(kind, 0, u64::MAX);
                let there: BTreeSet<ContentId> = at(first)?.into_iter().collect();
                came.extend(at(last)?.into_iter().filter(|id| !there.contains(id)));
            } else {
                came.extend(index.between(last, kind, first, after, 0, u64::MAX)?);
            }
        }
        Ok(came)
    }
}

/// The items of `one` that are not the same in `other`, with whether a link to them can lead somewhere else.
fn different(
    one: &BTreeMap<RecordName, RecordState>,
    other: &BTreeMap<RecordName, RecordState>,
) -> BTreeMap<ContentId, bool> {
    let shown = |state: &RecordState| state.item.as_ref().map(|item| item.shown);
    let items = one.iter().filter_map(|(name, state)| match name {
        RecordName::Item(id) => Some((id, state, other.get(name))),
        _ => None,
    });
    items
        .filter(|(_, state, other)| Some(*state) != *other)
        .map(|(id, state, other)| (id.clone(), other.and_then(shown) != shown(state)))
        .collect()
}

/// The items that visitors may find different `after` from `before`, of states with the same configuration: all that
/// they do find different are among them.
fn candidates<K: ContentMarkup>(
    before: &Published<'_, impl ContentIndex, K>,
    after: &Published<'_, impl ContentIndex, K>,
) -> Result<BTreeSet<ContentId>, IndexError> {
    let (was, is) = (before.visitors.index(), after.visitors.index());
    let mut items = BTreeMap::new();
    if was.build().digest != is.build().digest {
        let (was, is) = (was.states()?, is.states()?);
        items = different(&was, &is);
        items.extend(different(&is, &was));
    }
    let came = after.came_since(before.visitors.moment())?;
    items.extend(came.into_iter().map(|id| (id, true)));
    // A text that asks for something else than before is itself among them.
    let mut asking = BTreeSet::new();
    let linked = { items.iter() }.filter(|(_, linked)| **linked);
    for (id, _) in linked {
        asking.extend(is.asked_for(&Asked::Item(id.clone()))?);
    }
    Ok(items.into_keys().chain(asking).collect())
}

/// What visitors find different `after` from `before`, by kind and address. It says nothing of what they can find in
/// neither. If both have the same configuration, as `alike` says, only items that may be different are looked at. An
/// item whose file has another name, and which is where it was, is the same one.
///
/// # Errors
///
/// [`IndexError::Damaged`], of either.
pub fn changes<K: ContentMarkup>(
    before: &Published<'_, impl ContentIndex, K>,
    after: &Published<'_, impl ContentIndex, K>,
    alike: bool,
) -> Result<Vec<ContentChange>, IndexError> {
    let items = if alike {
        candidates(before, after)?
    } else {
        let names = [
            before.visitors.index().states()?,
            after.visitors.index().states()?,
        ];
        let items = names.into_iter().flat_map(BTreeMap::into_keys);
        items
            .filter_map(|name| match name {
                RecordName::Item(id) => Some(id),
                _ => None,
            })
            .collect()
    };
    let mut changes = Vec::new();
    let mut gone = BTreeMap::new();
    let mut new = BTreeMap::new();
    for id in items {
        match (before.seen(&id)?, after.seen(&id)?) {
            (Some(was), Some(is)) if was != is => {
                let ((_, former), ((kind, address), _)) = (was.0, is);
                changes.push(ContentChange::changed(kind, address, former));
            }
            (Some((place, shown)), None) => {
                gone.insert(place, shown);
            }
            (None, Some((place, shown))) => {
                new.insert(place, shown);
            }
            _ => {}
        }
    }
    for ((kind, address), shown) in new {
        let place = (kind, address.clone());
        match gone.remove(&place) {
            None => changes.push(ContentChange::published(kind, address)),
            Some(was) if was != shown => {
                changes.push(ContentChange::changed(kind, address.clone(), address));
            }
            Some(_) => {}
        }
    }
    let gone = { gone.into_keys() }.map(|(kind, address)| ContentChange::removed(kind, address));
    changes.extend(gone);
    changes.sort();
    Ok(changes)
}
