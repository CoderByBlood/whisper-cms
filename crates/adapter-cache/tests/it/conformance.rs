//! Contract tests of `MemoryItems` (specs/018-server-runtime FR-022, research R6) and
//! `MemorySnippets` (specs/026-plugin-response-proposals research R6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Arc;

use adapter_cache::{MemoryItems, MemorySnippets};
use application::proposals::KeptSnippets as _;
use application::serving::{Kept, RenderedItems as _, Validity};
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
