//! The conformance suite of the `RenderedItems` port.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::time::Duration;

use application::serving::{Kept, RenderedItems, Validity};
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::html::RenderedContent;
use jiff::Timestamp;

use super::verdict;

/// The limit of memory the implementation under test must be made with.
pub const LIMIT: usize = 1 << 20;

/// How many callers ask at the same time.
const CALLERS: usize = 8;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap_or_default()
}

/// Content of `html`, valid from second 10 until second 20.
fn kept(html: &str) -> Kept {
    Kept {
        content: Arc::new(RenderedContent {
            html: html.to_owned(),
            outline: Vec::new(),
        }),
        validity: Validity {
            from: Some(at(10)),
            until: Some(at(20)),
        },
    }
}

/// What `items` gives for `id` at `second`, which is made from `html` if it must be, and whether it
/// was.
fn ask(items: &impl RenderedItems, id: &ContentId, second: i64, html: &str) -> (String, bool) {
    let given = items.get_or_make(id, at(second), || Ok::<_, ()>(kept(html)));
    given.map_or_default(|(content, made)| (content.html.clone(), made))
}

/// Whether `items` keeps `id`: asked without being able to make it.
fn keeps(items: &impl RenderedItems, id: &ContentId) -> bool {
    items.get_or_make(id, at(15), || Err(())).is_ok()
}

/// How often content is made when [`CALLERS`] ask for `id` at once, and whether all got the same.
fn at_once(items: &impl RenderedItems, id: &ContentId) -> (usize, bool) {
    let made = AtomicUsize::new(0);
    let together = Barrier::new(CALLERS);
    let call = || {
        together.wait();
        let given = items.get_or_make(id, at(15), || {
            made.fetch_add(1, Ordering::SeqCst);
            // Long enough for the others to ask too.
            std::thread::sleep(Duration::from_millis(50));
            Ok::<_, ()>(kept("together"))
        });
        given.is_ok_and(|(content, _)| content.html == "together")
    };
    let alike = std::thread::scope(|scope| {
        let callers: Vec<_> = (0..CALLERS).map(|_| scope.spawn(call)).collect();
        callers
            .into_iter()
            .all(|caller| caller.join().unwrap_or(false))
    });
    (made.load(Ordering::SeqCst), alike)
}

/// Checks through the port only that `items`, which keeps nothing yet and at most [`LIMIT`] bytes,
/// follows the rules of specs/018-server-runtime contracts/library-api.md.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(items: &impl RenderedItems) -> Result<(), String> {
    <[ContentId; 6]>::try_from(ids("one", 6))
        .ok()
        .ok_or("the suite has no items".to_owned())
        .and_then(|few| check_items(items, &few, &ids("many", 34)))
}

/// The identities of `count` items.
fn ids(name: &str, count: usize) -> Vec<ContentId> {
    (0..count)
        .filter_map(|number| ContentPath::new(&format!("{name}-{number}")).ok())
        .map(|path| ContentId::new(ContentKind::Post, path))
        .collect()
}

/// Checks `items` with items of different uses, and `many` that do not all fit.
fn check_items(
    items: &impl RenderedItems,
    [one, other, failing, panicking, shared, huge]: &[ContentId; 6],
    many: &[ContentId],
) -> Result<(), String> {
    let given = |html: &str, made| (html.to_owned(), made);
    let first = ask(items, one, 15, "first") == given("first", true);
    let reused = [10, 15, 19, 12]
        .into_iter()
        .all(|second| ask(items, one, second, "again") == given("first", false));
    let apart = ask(items, other, 15, "other") == given("other", true)
        && ask(items, one, 15, "again") == given("first", false);
    let after = ask(items, one, 20, "after") == given("after", true);
    ask(items, one, 15, "later");
    let before = ask(items, one, 9, "before") == given("before", true);
    let failed = items.get_or_make(failing, at(15), || Err("no"));
    let error =
        failed.err() == Some("no") && ask(items, failing, 15, "made") == given("made", true);
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        items.get_or_make(panicking, at(15), || -> Result<Kept, ()> {
            resume_unwind(Box::new("a failure in `make`"))
        })
    }));
    let recovered = catch_unwind(AssertUnwindSafe(|| ask(items, panicking, 15, "made")));
    let survives = panicked.is_err() && recovered.ok() == Some(given("made", true));
    let (made, alike) = at_once(items, shared);
    let too_large = "x".repeat(LIMIT + 1);
    let large = ask(items, huge, 15, &too_large) == (too_large, true) && !keeps(items, huge);
    let size = LIMIT / 16;
    let part = "x".repeat(size);
    for id in many {
        ask(items, id, 15, &part);
    }
    let held = many.iter().filter(|id| keeps(items, id)).count();
    verdict(
        "RenderedItems",
        [
            (first, "content that is not kept must be made"),
            (reused, "content must be reused while it is valid"),
            (apart, "each item must have content of its own"),
            (
                after,
                "content must be made again once it is no longer valid",
            ),
            (
                before,
                "content must be made again for a moment before it was valid",
            ),
            (error, "an error must be given and not kept"),
            (
                survives,
                "after a panic, the content must be made by the next call",
            ),
            (
                made == 1,
                "calls at the same time must make the content once",
            ),
            (alike, "calls at the same time must all get the content"),
            (large, "content over the limit must be given and not kept"),
            (held * size <= LIMIT, "no more than the limit may be kept"),
            (held > 0, "content within the limit must be kept"),
        ],
    )
}
