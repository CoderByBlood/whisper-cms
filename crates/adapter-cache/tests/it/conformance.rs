//! Contract tests of `MemoryItems` (specs/018-server-runtime FR-022, research R6) and
//! `MemorySnippets` (specs/026-plugin-response-proposals research R6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Arc;

use adapter_cache::{MemoryItems, MemorySnippets};
use application::proposals::KeptSnippets as _;
use application::serving::{Kept, RenderedItems as _, Validity};
use domain::address::Target;
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::html::RenderedContent;
use jiff::Timestamp;
use testkit::conformance::kept_snippets;
use testkit::conformance::rendered_items::{LIMIT, check};

fn id(name: &str) -> ContentId {
    ContentId::new(ContentKind::Post, ContentPath::new(name).unwrap())
}

/// Puts content of `size` bytes in `items` for `name`, if none is kept, and tells whether it was made.
fn made(items: &MemoryItems, name: &str, size: usize) -> bool {
    let fresh = || {
        Ok::<_, ()>(Kept {
            content: Arc::new(RenderedContent {
                html: "x".repeat(size),
                outline: Vec::new(),
                uses: Vec::new(),
            }),
            validity: Validity::default(),
        })
    };
    let (content, made) = items
        .get_or_make(&id(name), Timestamp::UNIX_EPOCH, fresh)
        .unwrap();
    assert_eq!(content.html.len(), size);
    made
}

#[test]
fn it_conforms() {
    assert_eq!(check(&MemoryItems::new(LIMIT)), Ok(()));
}

#[test]
fn what_was_not_used_for_longest_goes_first() {
    // Room for nine of them, with what is kept beside the text.
    let items = MemoryItems::new(100_000);
    for number in 0..9 {
        assert!(made(&items, &format!("item-{number}"), 10_000));
    }
    assert!(!made(&items, "item-0", 10_000));
    assert!(made(&items, "another", 10_000));
    assert!(!made(&items, "item-0", 10_000));
    assert!(!made(&items, "item-2", 10_000));
    assert!(made(&items, "item-1", 10_000));
}

#[test]
fn a_large_result_is_given_and_pushes_nothing_out() {
    let items = MemoryItems::new(100_000);
    assert!(made(&items, "small", 10));
    for _ in 0..2 {
        assert!(made(&items, "large", 13_000));
    }
    assert!(!made(&items, "small", 10));
    // A limit of nothing keeps nothing.
    let items = MemoryItems::new(0);
    assert!(made(&items, "small", 0) && made(&items, "small", 0));
}

#[test]
fn snippets_conform() {
    let snippets = MemorySnippets::new(kept_snippets::LIMIT);
    assert_eq!(kept_snippets::check(&snippets), Ok(()));
}

#[test]
fn a_snippet_that_is_used_stays_and_a_large_one_pushes_nothing_out() {
    let snippets = MemorySnippets::new(100_000);
    let kept = |html: &str| snippets.get_or_make(html, || None).is_some();
    let make = |html: &str| snippets.get_or_make(html, || Some(String::new()));
    assert!(make("used").is_some());
    for number in 0..50 {
        assert!(make(&format!("{number:010000}")).is_some());
        assert!(kept("used"), "{number}");
    }
    assert!(!kept(&format!("{:010000}", 0)));
    assert!(make(&"x".repeat(60_000)).is_some());
    assert!(!kept(&"x".repeat(60_000)) && kept("used"));
}

/// The bytes that a post with this `name` and an empty content takes: the content, what is kept beside it, and its
/// identity twice.
fn taken(name: &str) -> usize {
    let kept = Kept {
        content: Arc::default(),
        validity: Validity::default(),
    };
    let id = id(name);
    let names = 2 * (size_of_val(&id) + id.path().to_string().len());
    kept.size() + size_of::<(Kept, usize, u64)>() + names
}

/// One takes an eighth of all at most, and eight that take so much are all there.
#[test]
fn the_limit_is_kept_to_the_byte() {
    for name in ["item-0", "a-longer-name-0"] {
        let limit = 8 * taken(name);
        let items = MemoryItems::new(limit - 1);
        assert!(made(&items, name, 0) && made(&items, name, 0), "{name}");
        let items = MemoryItems::new(limit);
        let named = |number: usize| name.replace('0', &number.to_string());
        for number in 0..8 {
            assert!(made(&items, &named(number), 0), "{name}");
        }
        for number in 0..8 {
            assert!(!made(&items, &named(number), 0), "{name} {number}");
        }
        assert!(made(&items, &named(8), 0));
        assert!(!made(&items, &named(1), 0));
        assert!(made(&items, &named(0), 0));
    }
}

/// Whether somebody makes the content of `name`, or waits for it, as far as `items` knows.
fn has_turn(items: &MemoryItems, name: &str) -> bool {
    let shown = format!("{items:?}");
    let (_, turns) = shown.split_once("turns: {").unwrap();
    let (turns, _) = turns.split_once("}, ").unwrap_or((turns, ""));
    turns.contains(&format!("\"{name}\""))
}

/// Asks `items` for the content of `name`, which `make` makes if it is not there.
fn ask(items: &MemoryItems, name: &str, make: impl FnOnce() -> Result<Kept, ()>) -> Result<(), ()> {
    let answer = items.get_or_make(&id(name), Timestamp::UNIX_EPOCH, make);
    answer.map(|_| ())
}

/// Who makes a content is known until nobody waits for it, and no longer.
#[test]
fn a_turn_is_forgotten_when_nobody_waits_for_it() {
    let items = MemoryItems::new(100_000);
    let kept = || Kept {
        content: Arc::default(),
        validity: Validity::default(),
    };
    let first = |waits: &std::sync::Barrier| {
        // Another that is made meanwhile takes only its own turn along.
        assert_eq!(ask(&items, "other", || Ok(kept())), Ok(()));
        assert!(has_turn(&items, "one") && !has_turn(&items, "other"));
        waits.wait();
        // Time for the second to begin to wait. With too little, less is checked, and nothing fails.
        std::thread::sleep(std::time::Duration::from_millis(50));
        Err(())
    };
    let waits = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let _ = scope.spawn(|| assert_eq!(ask(&items, "one", || first(&waits)), Err(())));
        waits.wait();
        let second = || {
            assert!(has_turn(&items, "one"));
            Ok(kept())
        };
        assert_eq!(ask(&items, "one", second), Ok(()));
    });
    assert!(!has_turn(&items, "one"));
}

/// The size of a listing is counted once, whatever else is counted.
#[test]
fn sizes_are_kept_beside_each_other() {
    let items = MemoryItems::new(0);
    let counted = |kind: ContentKind| {
        let mut count = 0;
        let size = items.get_or_count(&Target::Listing(kind), kind, Timestamp::UNIX_EPOCH, || {
            count += 1;
            Ok::<_, ()>((7, Validity::default()))
        });
        assert_eq!(size, Ok(7));
        count
    };
    let kinds = [ContentKind::Post, ContentKind::Page];
    assert_eq!(kinds.map(counted), [1, 1]);
    assert_eq!(kinds.map(counted), [0, 0]);
}
