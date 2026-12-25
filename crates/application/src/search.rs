//! The search of a site: what visitors find at a moment, for the search page, themes, and the command
//! (specs/030-site-search contracts/library-api.md).
//!
//! People search for names and illnesses: nothing here records what is searched for.

use std::collections::VecDeque;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use domain::address::{Address, PageNumber};
use domain::configuration::SiteConfiguration;
use domain::content::{ContentId, ContentItem, ContentKind};
use domain::repository::CommitId;
use domain::search::{Language, Score, SearchTerms, Typed};
use jiff::Timestamp;
use tracing::Span;
use tracing::field::Empty;

use crate::content::SiteRules;
use crate::extensions::{Notice, NoticeCode};
use crate::index::{Among, ContentIndex, IndexBuild, IndexError, IndexStore, IndexedItem, Search};
use crate::telemetry::catalogue::{SEARCH_DURATION, SEARCHES};
use crate::telemetry::{Label, Metrics};
use crate::visibility::{ListError, Visitors, same_site};

/// How many searches run at the same time, and how many wait for a place, so that costly ones leave
/// processors for everything else (research R10).
#[derive(Debug)]
pub struct SearchPlaces {
    /// How many may run.
    running: usize,
    /// How many may wait.
    waiting: usize,
    /// How long one waits.
    patience: Duration,
    now: Mutex<Queue>,
}

/// Who has a place now, and who waits for one.
#[derive(Debug, Default)]
struct Queue {
    /// How many places are taken.
    running: usize,
    /// Those who wait, the first to come first. A freed place is theirs in this order, and stays taken
    /// in between: if whoever comes at that moment got it, some would be overtaken again and again.
    waiting: VecDeque<Arc<Condvar>>,
}

/// A place for one search, free again when this is dropped.
#[derive(Debug)]
struct Taken<'a>(&'a SearchPlaces);

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        let mut now = self.0.lock();
        match now.waiting.pop_front() {
            Some(first) => first.notify_one(),
            None => now.running -= 1,
        }
    }
}

impl SearchPlaces {
    /// How many searches run at most, on whatever machine.
    pub const RUNNING: usize = 8;
    /// How many searches wait at most: fifty visitors may search at once, and with those that run they
    /// leave an eighth of the 64 threads that answer requests for everything else.
    pub const WAITING: usize = 48;
    /// How long a search waits at most.
    pub const PATIENCE: Duration = Duration::from_secs(1);
    /// How long the search of a theme's handler waits at most, which has a tenth of a second for
    /// everything, and holds a place that readers need.
    pub const HURRY: Duration = Duration::from_millis(20);

    /// Places for half of `processors`, at least one and at most [`Self::RUNNING`].
    #[must_use]
    pub fn new(processors: NonZeroUsize) -> Self {
        let running = (processors.get() / 2).min(Self::RUNNING);
        Self::with(running, Self::WAITING, Self::PATIENCE)
    }

    /// Places for `running` searches, at least one, while `waiting` others wait as long as `patience`.
    #[must_use]
    pub fn with(running: usize, waiting: usize, patience: Duration) -> Self {
        Self {
            running: running.max(1),
            waiting,
            patience,
            now: Mutex::default(),
        }
    }

    /// How many searches run, and how many wait.
    #[must_use]
    pub fn busy(&self) -> (usize, usize) {
        let now = self.lock();
        (now.running, now.waiting.len())
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A place, once there is one; `None` when too many wait, or it takes longer than `patience`. Blocks.
    fn take(&self, patience: Duration) -> Option<Taken<'_>> {
        let mut now = self.lock();
        if now.running < self.running {
            now.running += 1;
            return Some(Taken(self));
        }
        if now.waiting.len() >= self.waiting {
            return None;
        }
        let turn = Arc::new(Condvar::new());
        now.waiting.push_back(Arc::clone(&turn));
        let waits = |now: &mut Queue| now.waiting.iter().any(|one| Arc::ptr_eq(one, &turn));
        let waited = turn.wait_timeout_while(now, patience, waits);
        now = waited.unwrap_or_else(PoisonError::into_inner).0;
        let before = now.waiting.len();
        now.waiting.retain(|one| !Arc::ptr_eq(one, &turn));
        // Who is no longer among those who wait was given a place.
        (now.waiting.len() == before).then(|| Taken(self))
    }
}

/// What the owner of `site`, whose settings are in `file`, may want to know of its search: that it finds
/// words only as they are, as the site names no language, or one without rules here (FR-009).
#[must_use]
pub fn review_language(file: &Path, site: &SiteConfiguration) -> Option<Notice> {
    let searched = site.permalinks().search.is_some();
    let language = site.language();
    let known = language.is_some_and(Language::has_rules);
    (searched && !known).then(|| Notice {
        code: NoticeCode::SearchWithoutRules,
        file: file.to_owned(),
        message: language.map_or_else(
            || {
                "the site names no language, so a search finds words only as they are written"
                    .to_owned()
            },
            |language| {
                format!(
                    "there are no rules for the language `{language}`, so a search finds words only \
                     as they are written"
                )
            },
        ),
        help: match language {
            None => "write its code as `language` under `[site]`, such as `language = \"en\"`",
            Some(_) => "nothing needs to be done; docs/guide/configuration.md names the languages \
                        with rules",
        }
        .to_owned(),
    })
}

/// A question for one page of what a search finds.
#[derive(Clone, Copy, Debug)]
pub struct SearchQuestion<'a> {
    /// The words, read in the language of the index ([`SearchTerms::read`]).
    pub terms: &'a SearchTerms,
    /// The kinds of the results, each once.
    pub kinds: &'a [ContentKind],
    /// Which items of these kinds.
    pub among: Among<'a>,
    /// Whether the newest come first, and not the best matches.
    pub by_date: bool,
    /// Which page.
    pub page: PageNumber,
    /// How many items a page has.
    pub size: u8,
    /// Whether it waits at most [`SearchPlaces::HURRY`] for a place.
    pub hurried: bool,
}

/// One page of what a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchPage {
    /// Its items in order, each with how well it matches.
    pub items: Vec<(ContentId, Score)>,
    /// How many items there are on all pages.
    pub total: u64,
    /// How many pages there are: none when nothing was found.
    pub pages: u64,
}

/// Why a search has no answer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SearchError {
    /// The site turned searching off.
    #[error("the site has no search: `search.enabled` is `false` in its configuration")]
    Off,
    /// Too many others are searching.
    #[error("too many searches run at the same time")]
    Busy,
    /// The index cannot be read.
    #[error(transparent)]
    Index(#[from] IndexError),
}

/// What `visitors` find for `question`: one page, the best matches first unless it asks for the newest,
/// and the number of all. Only what they see counts, also for how well something matches. Waits for one
/// of `places`. Without a word to look for, there is nothing, at no cost.
///
/// Runs in the span `whisper.search` with the number of `words` and of `results`, and the `outcome`,
/// and counts and times the search. The words themselves are never recorded.
///
/// # Errors
///
/// [`SearchError`].
pub fn search<I: ContentIndex>(
    visitors: &Visitors<'_, I>,
    question: &SearchQuestion<'_>,
    places: &SearchPlaces,
    metrics: &impl Metrics,
) -> Result<SearchPage, SearchError> {
    if visitors.index().build().permalinks.search.is_none() {
        return Err(SearchError::Off);
    }
    if question.terms.sought().is_empty() {
        return Ok(SearchPage::default());
    }
    let words = question.terms.words();
    let span = tracing::info_span!("whisper.search", words, results = Empty, outcome = Empty);
    span.in_scope(|| {
        let started = Instant::now();
        let most = if question.hurried {
            SearchPlaces::HURRY
        } else {
            SearchPlaces::PATIENCE
        };
        let patience = places.patience.min(most);
        let found = places
            .take(patience)
            .ok_or(SearchError::Busy)
            .and_then(|_place| {
                let asked = Search {
                    terms: question.terms,
                    kinds: question.kinds,
                    among: question.among,
                    by_date: question.by_date,
                };
                let (offset, size) = (question.page.offset(question.size), question.size.into());
                let found = visitors.search(&asked, offset, size);
                found.map_err(SearchError::Index)
            });
        let outcome = match &found {
            Ok(found) if found.total == 0 => "nothing",
            Ok(_) => "found",
            Err(SearchError::Busy) => "busy",
            Err(_) => "failed",
        };
        told(&span, metrics, outcome, started);
        found.map(|found| {
            span.record("results", found.total);
            SearchPage {
                items: found.items,
                total: found.total,
                pages: found.total.div_ceil(u64::from(question.size.max(1))),
            }
        })
    })
}

/// Records how a search ended that began at `started`.
fn told(span: &Span, metrics: &impl Metrics, outcome: &'static str, started: Instant) {
    span.record("outcome", outcome);
    let labels = [Label::new("outcome", outcome)];
    metrics.add(&SEARCHES, 1, &labels);
    metrics.record(&SEARCH_DURATION, started.elapsed().as_secs_f64(), &labels);
}

/// The kinds that a search of the whole site finds in an index with `build`: all but those that `site`
/// leaves out.
#[must_use]
pub fn searched_kinds(build: &IndexBuild, site: &SiteConfiguration) -> Vec<ContentKind> {
    let left_out = site.search_leaves_out();
    let kinds = build.types.kinds();
    kinds.filter(|kind| !left_out.contains(kind)).collect()
}

/// What an owner asks of the search of a site.
#[derive(Clone, Copy, Debug)]
pub struct SiteQuestion<'a> {
    /// What a visitor would type.
    pub typed: &'a Typed,
    /// The kinds of the results, each once; without one, those of the search page.
    pub kinds: &'a [ContentKind],
    /// How many results there are at most.
    pub limit: u8,
}

/// What a search finds for the owner of a site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchReport {
    /// The commit of the index.
    pub commit: CommitId,
    /// The moment that it is for.
    pub moment: Timestamp,
    /// How many items there are.
    pub total: u64,
    /// The first of them, as the search page shows them.
    pub items: Vec<FoundItem>,
    /// The words that did not count, because they are very common or too many.
    pub ignored: Vec<String>,
}

/// An item that was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundItem {
    /// The item.
    pub item: ContentItem,
    /// Its address, if it has one.
    pub address: Option<Address>,
    /// How well it matches: more is better, and only the order means something.
    pub score: Score,
}

/// Why a site could not be searched.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SiteSearchError {
    /// The index cannot be read, or is not that of the site.
    #[error(transparent)]
    List(#[from] ListError),
    /// The site turned searching off, or its only search is running.
    #[error(transparent)]
    Search(#[from] SearchError),
}

impl From<IndexError> for SiteSearchError {
    fn from(error: IndexError) -> Self {
        Self::List(error.into())
    }
}

impl SiteSearchError {
    /// A short, stable name for the error: the JSON `reason` of `whisper search`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::List(error) => error.kind(),
            Self::Search(_) => "search_off",
        }
    }
}

/// What visitors find at `moment` for `question` in the index of `store`, after checking that it was
/// built from `checked_out` with the configuration `site`.
///
/// # Errors
///
/// [`SiteSearchError`].
pub fn search_site<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    site: &SiteConfiguration,
    moment: Timestamp,
    question: &SiteQuestion<'_>,
    metrics: &impl Metrics,
) -> Result<SearchReport, SiteSearchError> {
    let index = store.open()?;
    let build = index.build();
    same_site(build, checked_out, SiteRules::of(site))?;
    let terms = SearchTerms::read(question.typed, build.language.as_ref());
    let all = searched_kinds(build, site);
    let visitors = Visitors::new(&index, moment);
    let asked = SearchQuestion {
        terms: &terms,
        kinds: if question.kinds.is_empty() {
            &all
        } else {
            question.kinds
        },
        among: Among::All,
        by_date: false,
        page: PageNumber::FIRST,
        size: question.limit,
        hurried: false,
    };
    // Nobody else searches here.
    let places = SearchPlaces::with(1, 0, Duration::ZERO);
    let found = search(&visitors, &asked, &places, metrics).map_err(|error| match error {
        SearchError::Index(error) => error.into(),
        other => SiteSearchError::Search(other),
    })?;
    let items: Result<Vec<_>, IndexError> = found
        .items
        .into_iter()
        .filter_map(|(id, score)| {
            let shown = |item: IndexedItem| FoundItem {
                item: item.item,
                address: item.address,
                score,
            };
            visitors.item(&id).map(|item| item.map(shown)).transpose()
        })
        .collect();
    let ignored = terms.ignored().iter();
    Ok(SearchReport {
        commit: checked_out.clone(),
        moment,
        total: found.total,
        items: items?,
        ignored: ignored.map(|word| word.as_str().to_owned()).collect(),
    })
}
