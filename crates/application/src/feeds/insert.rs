//! Putting what plugins add into a feed (specs/031-feeds research R12).

use std::collections::BTreeMap;
use std::ops::Range;

use domain::feed::{Element, FeedFormat, FeedLimits, FeedPlace, Writing, escape_xml};
use domain::html::whole;
use domain::proposal::{Decision, Inserted as What, Insertion, Place, ProposalLimits};

use super::ItsPage;

/// Where the elements of a feed, or of an entry of it, go, as [`FeedMarkup::feed_places`](super::FeedMarkup::feed_places)
/// finds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ElementPlace {
    /// The place, in bytes.
    pub at: usize,
    /// The namespace of each prefix that is declared there; that without a prefix is under nothing.
    pub namespaces: BTreeMap<String, String>,
    /// The elements that are there: the namespace, or nothing, the name, and the attribute `rel`.
    pub there: Vec<(String, String, Option<String>)>,
}

/// Where the text of an entry is that holds HTML.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextPlace {
    /// Where it starts, in bytes, after the tag.
    pub start: usize,
    /// Where it ends, in bytes, before the tag.
    pub end: usize,
}

/// The places of an entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryPlaces {
    /// Its identity.
    pub identity: String,
    /// Where elements go.
    pub elements: ElementPlace,
    /// Its whole text, or its summary when there is none; `None` when it has neither as HTML.
    pub text: Option<TextPlace>,
}

/// The places of a feed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedPlaces {
    /// Where the elements go that say something about the feed.
    pub feed: ElementPlace,
    /// Its title.
    pub title: String,
    /// The entries, in their order.
    pub entries: Vec<EntryPlaces>,
}

/// The feed that something is added to.
#[derive(Clone, Copy, Debug)]
pub struct Adding<'a> {
    /// Its format.
    pub format: FeedFormat,
    /// What comes before the path in an address on the site, such as `https://example.com`.
    pub origin: &'a str,
    /// The page that it belongs to.
    pub page: &'a ItsPage,
    /// The pages of its entries, by their identities.
    pub entries: &'a BTreeMap<String, ItsPage>,
    /// Its places, if they are known already.
    pub places: Option<&'a FeedPlaces>,
}

impl Adding<'_> {
    /// Whether `insertion` is for the feed or the entry that belongs to `page`.
    fn is_for(&self, insertion: &Insertion, page: &ItsPage) -> bool {
        let path = page.address.strip_prefix(self.origin).unwrap_or_default();
        insertion.applies_in_feed(self.format, page.kind.as_ref(), path)
    }
}

/// A feed with what was added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inserted {
    /// The feed.
    pub text: String,
    /// What became of each insertion, in their order.
    pub decisions: Vec<Decision>,
    /// The feed as it is to be checked again: with all that was added, but without the texts of entries that
    /// were there, which were checked before. Each is whole between its tags, so what is left is well-formed
    /// exactly if the feed is.
    pub rest: String,
    /// The texts of entries in `rest` that something was added to, as a reader finds them.
    pub texts: Vec<String>,
}

/// What was added to the text of an entry.
#[derive(Clone, Debug, Default)]
struct Around {
    before: String,
    after: String,
}

/// Something at a place.
type Piece = (usize, String);

/// An element as [`Element::is`] names it.
type Named<'a> = (&'static str, &'static str, Option<&'a str>);

/// What is being put into a feed.
struct Work<'a> {
    adding: &'a Adding<'a>,
    places: &'a FeedPlaces,
    /// The elements that were added to the feed, and to each entry.
    to_feed: Vec<Named<'a>>,
    to_entries: Vec<Vec<Named<'a>>>,
    pieces: Vec<Piece>,
    around: Vec<Around>,
    /// The bytes that can still be added.
    room: usize,
}

/// `feed`, which has `places`, with what `wanted` adds to it, in that order. An element that can be there once
/// and is there already stays as it is; that of the feed goes before all, and then the first. What does not fit
/// into all of its places is in none.
pub(super) fn insert<'a>(
    feed: &str,
    places: &'a FeedPlaces,
    adding: &'a Adding<'a>,
    wanted: &[&'a Insertion],
) -> Inserted {
    let larger = FeedLimits::FEED.saturating_sub(feed.len());
    let mut work = Work {
        around: vec![Around::default(); places.entries.len()],
        adding,
        places,
        to_feed: Vec::new(),
        to_entries: vec![Vec::new(); places.entries.len()],
        pieces: Vec::new(),
        room: ProposalLimits::INSERTIONS.min(larger),
    };
    let decisions = wanted.iter().map(|one| work.add(one)).collect();
    let Work {
        mut pieces, around, ..
    } = work;
    let texts = around.into_iter().map(|one| one.before + &one.after);
    let checked = places
        .entries
        .iter()
        .filter_map(|entry| entry.text.as_ref());
    // Stable: those at one place stay in their order.
    pieces.sort_by_key(|(at, _)| *at);
    Inserted {
        text: spliced(feed, &pieces),
        decisions,
        rest: rest(feed, &pieces, checked.map(|text| text.start..text.end)),
        texts: texts.filter(|text| !text.is_empty()).collect(),
    }
}

/// `feed` with `pieces`, which are in the order of their places, and without what is `checked`.
fn rest(feed: &str, pieces: &[Piece], checked: impl Iterator<Item = Range<usize>>) -> String {
    let pieces = pieces.iter().map(|(at, piece)| (*at..*at, piece.as_str()));
    let mut changes: Vec<_> = pieces.chain(checked.map(|text| (text, ""))).collect();
    // Stable: a piece stays before the text that begins at its place.
    changes.sort_by_key(|(place, _)| place.start);
    let more: usize = { changes.iter() }.map(|(_, piece)| piece.len()).sum();
    let less: usize = changes.iter().map(|(place, _)| place.len()).sum();
    let mut rest = String::with_capacity((feed.len() + more).saturating_sub(less));
    let mut done = 0;
    for (place, piece) in changes {
        rest.push_str(feed.get(done..place.start).unwrap_or_default());
        rest.push_str(piece);
        done = place.end;
    }
    rest + feed.get(done..).unwrap_or_default()
}

/// `text` with `pieces`, which are in the order of their places.
pub(crate) fn spliced(text: &str, pieces: &[Piece]) -> String {
    let more: usize = pieces.iter().map(|(_, piece)| piece.len()).sum();
    let mut all = String::with_capacity(text.len() + more);
    let mut done = 0;
    for (at, piece) in pieces {
        all.push_str(text.get(done..*at).unwrap_or_default());
        all.push_str(piece);
        done = *at;
    }
    all.push_str(text.get(done..).unwrap_or_default());
    all
}

impl<'a> Work<'a> {
    /// Adds what `insertion` is, if it can.
    fn add(&mut self, insertion: &'a Insertion) -> Decision {
        match (insertion.place(), insertion.inserted()) {
            (Place::Feed(FeedPlace::Feed), What::Element(element)) => {
                self.add_to_feed(insertion, element)
            }
            (Place::Feed(FeedPlace::Entry), What::Element(element)) => {
                self.add_to_entries(insertion, element)
            }
            (Place::Feed(place), What::Html(html)) => {
                self.add_to_texts(insertion, place == FeedPlace::EntryTextStart, html)
            }
            _ => Decision::NotHere,
        }
    }

    fn writing(&self) -> Writing<'a> {
        Writing {
            format: self.adding.format,
            origin: self.adding.origin,
            about: (&self.places.title, &self.adding.page.address),
        }
    }

    /// Whether `size` more bytes fit, which are then taken.
    fn takes(&mut self, size: usize) -> bool {
        let left = self.room.checked_sub(size);
        self.room = left.unwrap_or(self.room);
        left.is_some()
    }

    fn add_to_feed(&mut self, insertion: &Insertion, element: &'a Element) -> Decision {
        if !self.adding.is_for(insertion, self.adding.page) {
            return Decision::NotHere;
        }
        let Some(piece) = self
            .places
            .feed
            .piece(element, &self.to_feed, &self.writing())
        else {
            return Decision::Conflict;
        };
        if !self.takes(piece.1.len()) {
            return Decision::TooLarge;
        }
        self.pieces.push(piece);
        self.to_feed.push(element.is(self.adding.format));
        Decision::Applied
    }

    /// The entries that `insertion` is for, with their positions and their pages.
    fn meant(&self, insertion: &Insertion) -> Vec<(usize, &'a EntryPlaces, &'a ItsPage)> {
        let entries = self.places.entries.iter().enumerate();
        entries
            .filter_map(|(number, entry)| {
                let page = self.adding.entries.get(&entry.identity);
                page.filter(|page| self.adding.is_for(insertion, page))
                    .map(|page| (number, entry, page))
            })
            .collect()
    }

    fn add_to_entries(&mut self, insertion: &Insertion, element: &'a Element) -> Decision {
        let meant = self.meant(insertion);
        if meant.is_empty() {
            return Decision::NotHere;
        }
        let writing = self.writing();
        let pieces: Vec<(usize, Piece)> = meant
            .into_iter()
            .filter_map(|(number, entry, _)| {
                let added = self.to_entries.get(number).map_or_default(Vec::as_slice);
                let piece = entry.elements.piece(element, added, &writing);
                piece.map(|piece| (number, piece))
            })
            .collect();
        if pieces.is_empty() {
            return Decision::Conflict;
        }
        if !self.takes(pieces.iter().map(|(_, (_, piece))| piece.len()).sum()) {
            return Decision::TooLarge;
        }
        for (number, piece) in pieces {
            self.pieces.push(piece);
            let added = self.to_entries.get_mut(number).into_iter();
            added.for_each(|added| added.push(element.is(self.adding.format)));
        }
        Decision::Applied
    }

    /// Adds `html` before or after the texts.
    fn add_to_texts(&mut self, insertion: &Insertion, before: bool, html: &str) -> Decision {
        let meant = self.meant(insertion);
        if meant.is_empty() {
            return Decision::NotHere;
        }
        let pieces: Vec<(usize, usize, String)> = meant
            .into_iter()
            .filter_map(|(number, entry, page)| {
                let at = { entry.text.as_ref() }
                    .map(|place| if before { place.start } else { place.end });
                at.map(|at| (number, at, whole(html, self.adding.origin, &page.address)))
            })
            .collect();
        if pieces.is_empty() {
            return Decision::NoPlace;
        }
        let written: Vec<_> = { pieces.iter() }
            .map(|(_, at, html)| (*at, escape_xml(html)))
            .collect();
        if !self.takes(written.iter().map(|(_, piece)| piece.len()).sum()) {
            return Decision::TooLarge;
        }
        self.pieces.extend(written);
        for (number, _, html) in pieces {
            let around = self.around.get_mut(number).into_iter();
            around.for_each(|around| {
                let side = if before {
                    &mut around.before
                } else {
                    &mut around.after
                };
                side.push_str(&html);
            });
        }
        Decision::Applied
    }
}

impl ElementPlace {
    /// `element` as it is written here, where others were `added`, unless it can be here once and is.
    fn piece(
        &self,
        element: &Element,
        added: &[Named<'_>],
        writing: &Writing<'_>,
    ) -> Option<Piece> {
        let own = element.is(writing.format);
        let there = { self.there.iter() }
            .map(|(space, name, rel)| (space.as_str(), name.as_str(), rel.as_deref()));
        let is_there =
            element.rule().once && there.chain(added.iter().copied()).any(|one| one == own);
        let declared = |prefix: &str, space: &str| {
            let declared = self.namespaces.get(prefix).map(String::as_str);
            declared.unwrap_or_default() == space
        };
        (!is_there).then(|| (self.at, element.xml(writing, declared)))
    }
}
