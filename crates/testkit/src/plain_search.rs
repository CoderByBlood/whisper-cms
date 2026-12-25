//! What a search finds, by comparing every item with it: the definition that every index is checked
//! against (specs/030-site-search SC-007). It reads nothing but the words of the items, and is slow.

use std::collections::BTreeSet;

use application::index::{Among, FieldQuery, IndexedItem, Matches, Search};
use domain::address::Address;
use domain::content::{ContentDate, ContentItem, ContentTypes, VisibleFrom};
use domain::search::{
    Form, ItemWords, Part, Place, Scale, Score, Sought, Spot, Standing, Stem, Times,
};
use jiff::Timestamp;

/// `count` as a number of times.
fn times(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// How often `parts` follow each other in `spots`.
fn phrases(spots: &[Spot], parts: &[Part]) -> u32 {
    let is = |spot: &Spot, part: &Part| {
        let word = spot.form().word().as_str();
        match part {
            Part::Word(wanted) => word == wanted.as_str(),
            Part::Beginning(wanted) => word.starts_with(wanted.as_str()),
        }
    };
    let found = spots.windows(parts.len().max(1)).filter(|window| {
        let mut pairs = window.iter().zip(window.iter().skip(1));
        let follow = pairs.all(|(one, next)| one.position() + 1 == next.position());
        follow && window.iter().zip(parts).all(|(spot, part)| is(spot, part))
    });
    times(found.count())
}

/// How often an item with `words` has the word of `form`, and other words of `stems`.
fn forms(words: &ItemWords, form: &Form, stems: &BTreeSet<&Stem>) -> Times {
    let typed = Place::ALL.map(|place| {
        let spots = words.spots(place).iter();
        times(
            spots
                .filter(|spot| spot.form().word() == form.word())
                .count(),
        )
    });
    let most = Place::ALL.map(|place| {
        let having = |stem: &&Stem| {
            let spots = words.spots(place).iter();
            times(
                spots
                    .filter(|spot| spot.form().stems().contains(stem))
                    .count(),
            )
        };
        stems.iter().map(having).max().unwrap_or_default()
    });
    let mut forms = most;
    for (forms, typed) in forms.iter_mut().zip(typed) {
        *forms = forms.saturating_sub(typed);
    }
    Times { typed, forms }
}

/// Whether `item` is among those that `search` is about.
fn is_among(item: &IndexedItem, search: &Search<'_>, types: &ContentTypes) -> bool {
    let kind = item.item.kind();
    let dated = matches!(item.item, ContentItem::Post(_));
    let chosen = match search.among {
        Among::All => true,
        Among::Term(term) => item
            .terms
            .iter()
            .any(|held| held.taxonomy() == term.taxonomy() && held.path().is_within(term.path())),
        Among::Author(author) => dated && &item.item.details().author == author,
        Among::Between(from, until) => {
            let instant = match item.visible_from {
                VisibleFrom::From(instant) => Some(instant),
                VisibleFrom::Always | VisibleFrom::Never => None,
            };
            dated && instant.is_some_and(|instant| from <= instant && instant < until)
        }
        Among::Fields(conditions) => {
            let query = FieldQuery {
                conditions: conditions.to_vec(),
                sort: None,
            };
            types.get(kind).is_some_and(|declared| {
                query.matches(&declared.complete(&item.item.details().fields))
            })
        }
    };
    chosen && search.kinds.contains(&kind)
}

/// At most `limit` of what `search` finds at `moment` among `items` with their words, of a site with
/// `types`, from position `offset`, as `ContentIndex::search` says.
#[must_use]
pub fn plain_search<'a>(
    types: &ContentTypes,
    items: impl IntoIterator<Item = (&'a IndexedItem, &'a ItemWords)>,
    moment: Timestamp,
    search: &Search<'_>,
    (offset, limit): (u64, u64),
) -> Matches {
    let visible: Vec<_> = items
        .into_iter()
        .filter(|(item, _)| item.visible_from.at(moment))
        .collect();
    let count = |count: usize| u64::try_from(count).unwrap_or(u64::MAX);
    let scale = Scale {
        items: count(visible.len()),
        words: visible.iter().map(|(_, words)| words.length()).sum(),
    };
    let phrase = |words: &ItemWords, parts: &[Part]| {
        Place::ALL.map(|place| phrases(words.spots(place), parts))
    };
    let sought: Vec<(u64, Vec<Times>)> = search
        .terms
        .sought()
        .iter()
        .map(|sought| {
            let having: Vec<Times> = match sought {
                Sought::Phrase(parts) => {
                    let times = |(_, words): &(_, &ItemWords)| Times {
                        typed: phrase(words, parts),
                        ..Times::default()
                    };
                    visible.iter().map(times).collect()
                }
                Sought::Word(form) => {
                    let spots = visible.iter().flat_map(|(_, words)| {
                        Place::ALL.into_iter().flat_map(|place| words.spots(place))
                    });
                    let same = spots.filter(|spot| spot.form().word() == form.word());
                    let stems = same.flat_map(|spot| spot.form().stems());
                    let stems: BTreeSet<&Stem> = stems.chain(form.stems()).collect();
                    let times = |(_, words): &(_, &ItemWords)| forms(words, form, &stems);
                    visible.iter().map(times).collect()
                }
            };
            let all = having.iter().filter(|times| !times.is_none()).count();
            (scale.rarity(count(all)), having)
        })
        .collect();
    let mut found: Vec<_> = visible
        .iter()
        .enumerate()
        .filter(|(_, (item, words))| {
            let out = |parts: &Vec<Part>| phrase(words, parts) != [0; 3];
            is_among(item, search, types) && !search.terms.left_out().iter().any(out)
        })
        .filter_map(|(at, (item, words))| {
            let scores = sought.iter().map(|(rarity, having)| {
                let times = having.get(at).filter(|times| !times.is_none())?;
                Some(scale.score(*rarity, times, words.length()))
            });
            let scores: Option<Vec<Score>> = scores.collect();
            let scores = scores.filter(|scores| !scores.is_empty())?;
            let score = scores.into_iter().fold(Score::default(), Score::and);
            let date = item.item.details().dates.date().map(ContentDate::instant);
            let address = item.address.as_ref().map(Address::key);
            let id = item.item.id();
            let folder = id.kind().folder().to_owned();
            let address = (address, folder, id.path().as_str().to_owned());
            let standing = if search.by_date {
                Standing::by_date(date, address)
            } else {
                Standing::by_match(score, date, address)
            };
            Some((standing, (id, score)))
        })
        .collect();
    found.sort_by(|(one, _), (other, _)| one.cmp(other));
    let size = |number| usize::try_from(number).unwrap_or(usize::MAX);
    Matches {
        total: count(found.len()),
        items: found
            .into_iter()
            .map(|(_, found)| found)
            .skip(size(offset))
            .take(size(limit))
            .collect(),
    }
}
