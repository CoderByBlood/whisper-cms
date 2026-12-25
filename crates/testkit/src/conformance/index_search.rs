//! The part of the conformance suite of the `IndexStore` port that is about searches by words
//! (specs/030-site-search contracts/library-api.md): every answer is compared with that of
//! [`plain_search`].

use application::index::{
    Among, ContentIndex, FieldQuery, IndexBuild, IndexRebuild, IndexStore, IndexedItem, Matches,
    Search,
};
use domain::configuration::TimeZoneName;
use domain::content::{ContentKind, TermId, VisibleFrom};
use domain::policy::IdentityName;
use domain::search::{ItemWords, SearchTerms, Typed, Vocabulary};
use jiff::{SignedDuration, Timestamp};

use super::index_store::{
    FIRST, addressed, build, moments, queries_of, query_types, with_query_values,
};
use super::verdict;
use crate::plain_search::plain_search;
use crate::random_answers::below;
use crate::random_searches::{chance, choice, language, terms, words};

/// How many random searches an index is asked.
const SEARCHES: usize = 120;

/// What searches can be among.
struct Choices {
    moments: Vec<Timestamp>,
    kinds: Vec<ContentKind>,
    terms: Vec<TermId>,
    authors: Vec<IdentityName>,
    queries: Vec<(ContentKind, FieldQuery)>,
}

impl Choices {
    fn of(build: &IndexBuild, items: &[IndexedItem]) -> Self {
        let above = |id: &TermId| {
            let paths = id.path().with_ancestors();
            let paths = paths.map(domain::content::TermPath::of_ancestor);
            let ids = paths.map(|path| TermId::new(id.taxonomy().clone(), path));
            ids.collect::<Vec<_>>()
        };
        let authors = items.iter().map(|item| &item.item.details().author);
        Self {
            moments: moments(items),
            kinds: build.types.kinds().collect(),
            terms: items
                .iter()
                .flat_map(|item| &item.terms)
                .flat_map(above)
                .collect(),
            authors: authors
                .cloned()
                .chain(IdentityName::new("no-such-author").ok())
                .collect(),
            queries: build
                .types
                .iter()
                .flat_map(|declared| {
                    let queries = queries_of(declared, items).into_iter();
                    queries.map(|query| (declared.kind(), query))
                })
                .collect(),
        }
    }

    /// What `answer` gives for the next random search of `state` at its moment.
    fn ask<R>(&self, state: &mut u64, answer: impl FnOnce(&Search<'_>, Timestamp) -> R) -> R {
        let terms = terms(state, language().as_ref());
        let latest = chance(state, 2).then_some(Timestamp::MAX);
        let moment = latest.or_else(|| choice(state, &self.moments).copied());
        let some_kinds: Vec<ContentKind> = self
            .kinds
            .iter()
            .filter(|_| chance(state, 2))
            .copied()
            .collect();
        let mut kinds = self.kinds.as_slice();
        if chance(state, 3) {
            kinds = &some_kinds;
        }
        let (start, end) = (
            choice(state, &self.moments).copied(),
            choice(state, &self.moments).copied(),
        );
        let among = match below(state, 7) {
            0 => choice(state, &self.terms).map(Among::Term),
            1 => choice(state, &self.authors).map(Among::Author),
            2 => start
                .zip(end)
                .map(|(start, end)| Among::Between(start, end)),
            3 | 4 => choice(state, &self.queries).map(|(kind, query)| {
                kinds = std::slice::from_ref(kind);
                Among::Fields(&query.conditions)
            }),
            _ => None,
        };
        let search = Search {
            terms: &terms,
            kinds,
            among: among.unwrap_or_default(),
            by_date: chance(state, 3),
        };
        answer(&search, moment.unwrap_or(Timestamp::MAX))
    }
}

/// Whether `index` answers random searches from `state` on as `items` with their words say: whole, and
/// in windows of 1 and 3.
fn answers_searches(
    index: &impl ContentIndex,
    items: &[(IndexedItem, ItemWords)],
    state: &mut u64,
) -> bool {
    let build = index.build();
    let alone: Vec<IndexedItem> = items.iter().map(|(item, _)| item.clone()).collect();
    let choices = Choices::of(build, &alone);
    let length = u64::try_from(items.len()).unwrap_or(u64::MAX);
    (0..SEARCHES).all(|_| {
        choices.ask(state, |search, moment| {
            let windows = [1, 3]
                .into_iter()
                .flat_map(|size| (0..3).map(move |at| (at * size, size)));
            windows
                .chain([(0, u64::MAX), (0, 0), (length, 2), (1, u64::MAX)])
                .all(|window| {
                    let worded = items.iter().map(|(item, words)| (item, words));
                    let expected = plain_search(&build.types, worded, moment, search, window);
                    index.search(moment, search, window.0, window.1) == Ok(expected)
                })
        })
    })
}

/// A random site of some of `items`, others of which visitors do not see at a random moment, with
/// random words for all, and `searches` random searches of it at that moment: whether the store of
/// `fresh` finds what a plain comparison of the visible items says, and the same without the hidden
/// ones, to the last byte of its scores; and how many of the searches find something (SC-007).
///
/// # Errors
///
/// What the first search was among, and both answers, where they differ, or [`IndexError`] as text.
pub fn check_hidden<S: IndexStore>(
    fresh: impl Fn() -> S,
    items: &[IndexedItem],
    zone: &TimeZoneName,
    (seed, searches): (u64, usize),
) -> Result<usize, String> {
    // Neighbouring seeds are otherwise neighbouring states.
    let state = &mut seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let language = language();
    let mut vocabulary = Vocabulary::new(language.as_ref());
    let some = items.iter().filter(|_| !chance(state, 3)).cloned();
    let some: Vec<IndexedItem> = some.collect();
    let all = with_query_values(&addressed(&some), zone);
    let build = IndexBuild {
        types: query_types(),
        language,
        ..build(FIRST, zone, &all)
    };
    let choices = Choices::of(&build, &all);
    let latest = choices.moments.iter().rev().nth(1).copied();
    let moment = latest.filter(|_| chance(state, 2));
    let moment = moment.or_else(|| choice(state, &choices.moments).copied());
    let moment = moment.unwrap_or(Timestamp::MAX);
    let later = moment.checked_add(SignedDuration::from_nanos(1)).ok();
    let mut worded: Vec<(IndexedItem, ItemWords)> = Vec::new();
    for mut item in all {
        if chance(state, 3) {
            let later = later.filter(|_| chance(state, 2));
            item.visible_from = later.map_or(VisibleFrom::Never, VisibleFrom::From);
        }
        worded.push((item, words(state, &mut vocabulary)));
    }
    let visible = |(item, _): &&(IndexedItem, ItemWords)| item.visible_from.at(moment);
    let visible: Vec<_> = worded.iter().filter(visible).cloned().collect();
    let index = |items: &[(IndexedItem, ItemWords)]| {
        let store = fresh();
        let written = store.rebuild(&build.types).and_then(|mut rebuild| {
            let mut items = items.iter();
            items
                .try_for_each(|(item, words)| rebuild.put(item, Some(words)))
                .and_then(|()| rebuild.commit(&build))
        });
        written.and_then(|()| store.open())
    };
    let (without, with) = index(&visible)
        .and_then(|without| index(&worded).map(|with| (without, with)))
        .map_err(|error| error.to_string())?;
    let mut finding = 0;
    for _ in 0..searches {
        let limit = if chance(state, 2) { 1 } else { 10 };
        let answered = choices.ask(state, |search, _| {
            let plain = visible.iter().map(|(item, words)| (item, words));
            let expected = plain_search(&build.types, plain, moment, search, (0, limit));
            let total = expected.total;
            let expected = Ok(expected);
            let answers = [&without, &with].map(|index| index.search(moment, search, 0, limit));
            let right = answers.iter().all(|answer| *answer == expected);
            right.then_some(total).ok_or_else(|| {
                let among = search.among;
                format!("{among:?}: {expected:?}, but without and with hidden items {answers:?}")
            })
        });
        finding += usize::from(answered? > 0);
    }
    Ok(finding)
}

/// Checks the searches of stores from `fresh`, which each start empty, with random words for `items`
/// and random searches that `seed` decides: that each is answered as a plain comparison of all items
/// says, at every moment, among any kinds, and with any condition; that words put later replace
/// earlier ones; and that nothing is found without words, on either side.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_search<S: IndexStore>(
    fresh: impl Fn() -> S,
    items: &[IndexedItem],
    zone: &TimeZoneName,
    seed: u64,
) -> Result<(), String> {
    let mut state = seed;
    let language = language();
    let mut vocabulary = Vocabulary::new(language.as_ref());
    let items = with_query_values(&addressed(items), zone);
    let build = IndexBuild {
        types: query_types(),
        language,
        ..build(FIRST, zone, &items)
    };
    let worded: Vec<(IndexedItem, ItemWords)> = items
        .iter()
        .map(|item| (item.clone(), words(&mut state, &mut vocabulary)))
        .collect();
    // The last item has no words, and the first has others before.
    let (with, without) = worded.split_at(worded.len().saturating_sub(1));
    let earlier = words(&mut state, &mut vocabulary);
    let store = fresh();
    let written = store.rebuild(&build.types).and_then(|mut rebuild| {
        let first = with.first().map(|(item, _)| (item, Some(&earlier)));
        let others = with.iter().map(|(item, words)| (item, Some(words)));
        let last = without.iter().map(|(item, _)| (item, None));
        first
            .into_iter()
            .chain(others)
            .chain(last)
            .try_for_each(|(item, words)| rebuild.put(item, words))
            .and_then(|()| rebuild.commit(&build))
    });
    let answered = written
        .and_then(|()| store.open())
        .is_ok_and(|index| answers_searches(&index, with, &mut state));
    let nothing = [true, false]
        .iter()
        .all(|worded| finds_nothing(&fresh(), with, &build, *worded));
    verdict(
        "IndexStore",
        [
            (
                answered,
                "search must find what a plain comparison of every visible item finds, in its order and with its scores, in windows without repeats or gaps, and count nothing that is not visible at the moment",
            ),
            (
                nothing,
                "search must find nothing in an index without words, and nothing when nothing is sought",
            ),
        ],
    )
}

/// Whether searches of `store` with `items` find nothing without a word, and nothing at all if the items
/// are put without their words and not `worded`.
fn finds_nothing(
    store: &impl IndexStore,
    items: &[(IndexedItem, ItemWords)],
    build: &IndexBuild,
    worded: bool,
) -> bool {
    let kinds: Vec<ContentKind> = build.types.kinds().collect();
    let read = |typed| SearchTerms::read(&Typed::new(typed), build.language.as_ref());
    let (nothing, something) = (read("-port"), read("port"));
    let written = store.rebuild(&build.types).and_then(|mut rebuild| {
        items
            .iter()
            .try_for_each(|(item, words)| rebuild.put(item, worded.then_some(words)))
            .and_then(|()| rebuild.commit(build))
    });
    let opened = written.and_then(|()| store.open());
    opened.is_ok_and(|index| {
        let mut sought = [Some(&nothing), (!worded).then_some(&something)]
            .into_iter()
            .flatten();
        sought.all(|terms| {
            let search = Search {
                terms,
                kinds: &kinds,
                among: Among::All,
                by_date: false,
            };
            index.search(Timestamp::MAX, &search, 0, 10) == Ok(Matches::default())
        })
    })
}
