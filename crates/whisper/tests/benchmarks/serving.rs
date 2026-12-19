//! What a server does for a request, without HTTP: deciding the answer, and giving rendered content
//! that it kept (specs/018-server-runtime research R15).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use adapter_cache::MemoryItems;
use adapter_git::{CommitMedia, GixRepositories};
use adapter_index::RedbIndex;
use adapter_markup::Markdown;
use application::index::IndexStore;
use application::repository::{SiteRepositories, SiteRepository};
use application::serving::{Answer, Answers, ServedSite};
use domain::content::{ContentId, ContentKind, ContentPath};

use crate::sites::{ITEMS, MOMENT, MOVED, Site, Which};
use crate::{Benchmark, Discarded, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "serving/answer",
        rounds: 1_000,
        tolerance: None,
        site: Some(Which::Full),
        work: answer,
    },
    Benchmark {
        name: "serving/reuse",
        rounds: 60_000,
        tolerance: None,
        site: Some(Which::Plain),
        work: reuse,
    },
];

type Served = ServedSite<
    <RedbIndex as IndexStore>::Index,
    CommitMedia,
    MemoryItems,
    Markdown,
    &'static Discarded,
>;

/// The site as `whisper serve` serves it.
fn served(site: &Site, folder: &Path) -> Result<Served, String> {
    let path = site.repository();
    let repository = GixRepositories::default()
        .open(&path)
        .map_err(text)?
        .ok_or("there is no repository")?;
    let commit = repository
        .checked_out()
        .map_err(text)?
        .ok_or("nothing is checked out")?
        .commit;
    Ok(ServedSite {
        index: site.index().open().map_err(text)?,
        site: site.configuration()?,
        media: CommitMedia::open(&path, &commit, &folder.join("media")).map_err(text)?,
        rendered: MemoryItems::new(32 * 1024 * 1024),
        markup: Markdown,
        metrics: &Discarded,
    })
}

/// Answers in turn for a post, one that has moved, a file that is not there, and an address that
/// names nothing.
fn answer(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let post = |index: usize| {
        let (month, day) = (1 + index % 12, 1 + index % 28);
        format!("/2026/{month:02}/{day:02}/p{index}/")
    };
    let half = u32::try_from(MOVED / 2).map_err(text)?;
    timed(rounds, |round| {
        let place = usize::try_from(round / 4 % half).map_err(text)?;
        let (request, right): (String, fn(&Answer) -> bool) = match round % 4 {
            0 => (post((MOVED + 2 * place) % ITEMS), |answer| {
                *answer == Answer::NoTheme
            }),
            1 => (post(2 * place), |answer| {
                matches!(answer, Answer::Redirect { .. })
            }),
            2 => (format!("/media/{place}.jpg"), |answer| {
                *answer == Answer::NotFound
            }),
            _ => (format!("/nothing-{place}/"), |answer| {
                *answer == Answer::NotFound
            }),
        };
        let answer = served.answer(&request, None, moment).map_err(text)?;
        expect(right(&answer), (request, &answer))
    })
}

/// Gives an ordinary post again and again, rendered once.
fn reuse(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::plain(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let path = ContentPath::new("special/ordinary").map_err(text)?;
    let id = ContentId::new(ContentKind::Post, path);
    let first = served.rendered(&id, moment).map_err(text)?;
    let first = first.ok_or("the post is missing")?;
    timed(rounds, |_| {
        let again = served.rendered(&id, moment).map_err(text)?;
        let same = again.is_some_and(|again| Arc::ptr_eq(&first, &again));
        expect(same, same)
    })
}
