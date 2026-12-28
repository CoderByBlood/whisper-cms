//! The conformance suite of the `RenderedItems` port.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::time::Duration;

use application::menus::{PreparedMenu, PreparedMenus};
use application::serving::{Kept, KeptPrepared, Prepared, RenderedItems, Validity};
use domain::address::Target;
use domain::configuration::BaseAddress;
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::html::RenderedContent;
use domain::menu::{LocationName, ShownEntry};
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
            uses: Vec::new(),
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

/// What `items` says that the listing of posts holds of `kind` at `second`, which is counted as
/// `number` if it must be.
fn counts(items: &impl RenderedItems, kind: ContentKind, second: i64, number: u64) -> Option<u64> {
    let target = Target::Listing(ContentKind::Post);
    let validity = kept("").validity;
    items
        .get_or_count(&target, kind, at(second), || {
            Ok::<_, ()>((number, validity))
        })
        .ok()
}

/// Whether the sizes of listings are kept for as long as they are valid, and no others are given.
fn keeps_counts(items: &impl RenderedItems) -> bool {
    let (post, page) = (ContentKind::Post, ContentKind::Page);
    let target = Target::Listing(post);
    let failed = items.get_or_count(&target, post, at(15), || Err("no"));
    let other = Target::Listing(page);
    let others = (0..5_000).all(|day| {
        let date = domain::address::ArchiveDate::new(day, None, None);
        date.is_ok_and(|date| {
            let target = Target::Date { kind: post, date };
            let count = || Ok::<_, ()>((7, kept("").validity));
            items.get_or_count(&target, post, at(15), count) == Ok(7)
        })
    });
    failed == Err("no")
        && counts(items, post, 15, 1) == Some(1)
        && counts(items, post, 10, 2) == Some(1)
        && counts(items, page, 15, 3) == Some(3)
        && items.get_or_count(&other, post, at(15), || Ok::<_, ()>((4, kept("").validity))) == Ok(4)
        && counts(items, post, 20, 5) == Some(5)
        && counts(items, post, 9, 6) == Some(6)
        && others
}

/// Menus with one entry called `label`, valid from second 10 until second 20. What is kept with them is the same
/// value, so they stand for all of it.
fn menus(label: &str) -> KeptPrepared {
    let entry = ShownEntry {
        label: label.to_owned(),
        address: None,
        below: Vec::new(),
    };
    let base = BaseAddress::parse("https://example.com/");
    let menu = base.map(|base| Arc::new(PreparedMenu::new(&[entry], &base)));
    let menus = menu.map(|menu| (LocationName::primary(), menu));
    let prepared = Prepared {
        menus: PreparedMenus::new(menus.into_iter().collect()),
        ..Prepared::default()
    };
    KeptPrepared {
        prepared: Arc::new(prepared),
        validity: kept("").validity,
    }
}

/// Whether `items`, which has no menus yet, gives those called `label` at `second` when it could make
/// those called `fresh`.
fn has_menus(items: &impl RenderedItems, second: i64, fresh: &str, label: &str) -> bool {
    let given = items.get_or_prepare(at(second), || Ok::<_, ()>(menus(fresh)));
    given == Ok(menus(label).prepared)
}

/// Whether menus are kept for as long as they are valid, whether errors and panics leave nothing behind,
/// and how often they are made when [`CALLERS`] ask at once.
fn keeps_menus(items: &impl RenderedItems) -> (bool, bool, usize) {
    let failed = items.get_or_prepare(at(15), || Err("no")) == Err("no");
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        items.get_or_prepare(at(15), || -> Result<KeptPrepared, ()> {
            resume_unwind(Box::new("a failure in `make`"))
        })
    }));
    let first = catch_unwind(AssertUnwindSafe(|| has_menus(items, 15, "first", "first")));
    let clean = failed && panicked.is_err() && first.is_ok_and(|first| first);
    let reused = has_menus(items, 10, "again", "first")
        && has_menus(items, 19, "again", "first")
        && has_menus(items, 20, "after", "after")
        && has_menus(items, 15, "later", "after")
        && has_menus(items, 9, "before", "before");
    let made = AtomicUsize::new(0);
    let together = Barrier::new(CALLERS);
    // What is kept now does not hold then.
    let call = || {
        together.wait();
        let given = items.get_or_prepare(at(12), || {
            made.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(50));
            Ok::<_, ()>(menus("together"))
        });
        drop(given);
    };
    let ended = items.get_or_prepare(at(30), || {
        let validity = Validity::default();
        let until = Some(at(5));
        let prepared = menus("ended").prepared;
        Ok::<_, ()>(KeptPrepared {
            prepared,
            validity: Validity { until, ..validity },
        })
    });
    std::thread::scope(|scope| {
        for _ in 0..CALLERS {
            scope.spawn(call);
        }
    });
    (clean, reused && ended.is_ok(), made.load(Ordering::SeqCst))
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

/// Whether a store without `one` starts with the content of `other` and nothing else that `items` keeps, and whether
/// neither gets what is put into the other afterwards.
fn starts_again<K: RenderedItems>(items: &K, one: &ContentId, other: &ContentId) -> (bool, bool) {
    let html = |items: &K, id: &ContentId| {
        let given = items.get_or_make(id, at(15), || Err(()));
        given.map_or_default(|(content, _)| content.html.clone())
    };
    let post = ContentKind::Post;
    // At a moment for which nothing is valid, so that all of it is made again.
    ask(items, one, 9, "one");
    ask(items, other, 9, "other");
    let counted = counts(items, post, 9, 1) == Some(1);
    let prepared = has_menus(items, 9, "former", "former");
    let next = items.without(&[one.clone()].into());
    let right = (html(&next, one), html(&next, other)) == (String::new(), "other".to_owned())
        && counts(&next, post, 15, 2) == Some(2)
        && has_menus(&next, 15, "new", "new");
    let kept = (html(items, one), html(items, other)) == ("one".to_owned(), "other".to_owned())
        && counts(items, post, 15, 2) == Some(1)
        && has_menus(items, 15, "new", "former");
    // As a request does that still answers from the former site, and one after it.
    ask(items, one, 9, "former");
    ask(&next, other, 9, "new");
    let apart = (html(&next, one), html(items, other)) == (String::new(), "other".to_owned());
    (counted && prepared && right, kept && apart)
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
    let counted = keeps_counts(items);
    let (clean, menus, prepared) = keeps_menus(items);
    let (starts, separate) = starts_again(items, one, other);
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
            (
                counted,
                "the size of a listing must be counted once while it is valid",
            ),
            (menus, "menus must be kept for as long as they are valid"),
            (
                clean,
                "after an error or a panic, menus must be made by the next call",
            ),
            (
                prepared == 1,
                "calls at the same time must make the menus once",
            ),
            (
                starts,
                "a store without some items must start with the content of the others, and nothing else",
            ),
            (
                separate,
                "neither store may get what is put into the other afterwards",
            ),
        ],
    )
}
