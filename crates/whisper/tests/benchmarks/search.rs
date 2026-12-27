//! Searching an open index as the search page does, and building an index that has the words of the items
//! (specs/030-site-search).

use std::path::Path;
use std::time::Duration;

use adapter_sandbox::FairPlaces;
use application::index::{Among, ContentIndex as _, IndexStore};
use application::places::{CostlyPlaces, Places as _};
use application::search::{SearchQuestion, search};
use application::visibility::Visitors;
use domain::address::PageNumber;
use domain::content::ContentKind;
use domain::search::{SearchTerms, Typed};

use crate::ingestion::rebuild;
use crate::sites::{ITEMS, MOMENT, SPECIAL, Site, Which};
use crate::{Benchmark, Discarded, expect, text, timed};

/// A place that nobody waits for.
const ONE: CostlyPlaces = CostlyPlaces {
    running: 1,
    waiting: 0,
    patience: Duration::ZERO,
};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "search/words",
        rounds: 50,
        tolerance: None,
        at_most: None,
        site: Some(Which::Searched),
        work: words,
    },
    Benchmark {
        name: "search/rebuild-index",
        rounds: 1,
        tolerance: None,
        at_most: None,
        site: Some(Which::Searched),
        work: |folder, rounds| {
            let posts = ITEMS + SPECIAL.len();
            rebuild(&Site::searched(folder), rounds, [posts, 0, 0, 0])
        },
    },
];

/// Searches for words that few and many posts have, for another form of one, and for a phrase, and what
/// must not be there.
fn words(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let posts = u64::try_from(ITEMS).map_err(text)?;
    let searches = [
        ("item 77", 1),
        ("paragraphs", posts + 2),
        ("\"this part\" codes", posts + 2),
        ("things -kbd -mark", posts + 2),
    ];
    let index = Site::searched(folder).index().open().map_err(text)?;
    let visitors = Visitors::new(&index, MOMENT.parse().map_err(text)?);
    let language = index.build().language.clone();
    let places = FairPlaces::new(ONE);
    timed(rounds, |round| {
        let at = usize::try_from(round).map_err(text)?;
        let (typed, total) = *searches
            .get(at % searches.len())
            .ok_or("there are no searches")?;
        let question = SearchQuestion {
            terms: &SearchTerms::read(&Typed::new(typed), language.as_ref()),
            kinds: &[ContentKind::Post, ContentKind::Page],
            among: Among::All,
            by_date: false,
            page: PageNumber::FIRST,
            size: 10,
            hurried: false,
        };
        let found = search(&visitors, &question, places.turn(), &Discarded).map_err(text)?;
        expect(found.total == total, (typed, found.total))
    })
}
