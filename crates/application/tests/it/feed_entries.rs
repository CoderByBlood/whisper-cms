//! What a feed lists (specs/031-feeds research R2): the newest visible items with a date, of what the
//! page of the feed shows.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::atomic::Ordering;

use application::index::{ContentIndex as _, IndexError, IndexedItem};
use application::visibility::{ItemDates, Visitors};
use domain::content::{ContentKind, TaxonomySlug, TermId, TermPath, TypeSlug};
use domain::feed::FeedOf;
use domain::policy::IdentityName;
use proptest::prelude::*;
use proptest::test_runner::TestRunner;

use crate::history::published;
use crate::nth::Nth;
use crate::served::Served;
use crate::themed::{damaged, now, post, site};

/// The files of the entries of the feed of `of`, at most `limit`, in their order.
fn entries(served: &Served, of: &FeedOf, limit: u64) -> Vec<String> {
    let visitors = Visitors::new(&served.index, now());
    let found = visitors.entries(of, limit, &ItemDates::default()).unwrap();
    let path = |item: &IndexedItem| item.item.path().to_string();
    found.iter().map(path).collect()
}

/// The feed of the term `path` of `taxonomy`.
fn term(taxonomy: &str, path: &str) -> FeedOf {
    let taxonomy = TaxonomySlug::new(taxonomy).unwrap();
    FeedOf::Term(TermId::new(taxonomy, TermPath::new(path).unwrap()))
}

/// The feed of the type `slug`, which `served` declares.
fn listing(served: &Served, slug: &str) -> FeedOf {
    let mut kinds = served.index.build().types.kinds();
    let found = kinds.find_map(|kind| match kind {
        ContentKind::Custom(own) if own.as_str() == slug => Some(own),
        _ => None,
    });
    let own: TypeSlug = found.unwrap();
    FeedOf::Type(own)
}

#[test]
fn the_newest_posts_come_first_and_sticky_ones_have_no_advantage() {
    let served = site(&[
        (
            "content/posts/old.md",
            &post("Old", 1, "sticky = true", "x\n"),
        ),
        ("content/posts/b.md", &post("B", 5, "", "x\n")),
        ("content/posts/a.md", &post("A", 5, "", "x\n")),
        ("content/posts/new.md", &post("New", 9, "", "x\n")),
        (
            "content/posts/draft.md",
            &post("Draft", 10, "", "x\n").replace("published", "draft"),
        ),
        ("content/recipes/soup.md", &post("Soup", 11, "", "x\n")),
        ("content/pages/about.md", &post("About", 12, "", "x\n")),
    ]);
    // Those with the same date are in the order of listings.
    assert_eq!(
        entries(&served, &FeedOf::Posts, 100),
        ["new", "a", "b", "old"]
    );
    assert_eq!(entries(&served, &FeedOf::Posts, 2), ["new", "a"]);
    let soup = listing(&served, "recipes");
    assert_eq!(entries(&served, &soup, 100), ["soup"]);
}

#[test]
fn a_site_without_posts_has_no_entries() {
    let served = site(&[("content/pages/about.md", &post("About", 12, "", "x\n"))]);
    assert_eq!(entries(&served, &FeedOf::Posts, 10), [""; 0]);
}

#[test]
fn items_of_a_type_with_parents_are_sorted_by_date_and_need_one() {
    let below = |day: u8| post("Below", day, "parent = \"a\"", "x\n");
    let served = site(&[
        ("content/docs/a.md", &post("A", 3, "", "x\n")),
        ("content/docs/b.md", &post("B", 7, "", "x\n")),
        ("content/docs/c.md", &published("", "x\n")),
        ("content/docs/e.md", &below(9)),
        ("content/docs/d.md", &below(3)),
        // What is below a hidden item is hidden too.
        (
            "content/docs/h.md",
            &post("H", 4, "", "x\n").replace("published", "draft"),
        ),
        ("content/docs/i.md", &post("I", 4, "parent = \"h\"", "x\n")),
    ]);
    let docs = listing(&served, "docs");
    // `a` stands before `d` in the listing, which shows what is below an item after it.
    assert_eq!(entries(&served, &docs, 100), ["e", "b", "a", "d"]);
    assert_eq!(entries(&served, &docs, 1), ["e"]);
}

/// However many items there are (specs/089-page-feed-repairs FR-019).
#[test]
fn only_the_entries_are_texts_read() {
    let of = "topics = [\"sea\"]";
    let mut files = vec![(
        "content/taxonomies/topics.toml".to_owned(),
        "[[terms]]\npath = \"sea\"\nname = \"Sea\"\n".to_owned(),
    )];
    for day in 1..=28 {
        for kind in ["docs", "pages", "posts", "recipes"] {
            // The taxonomy of this site does not classify documents.
            let of = if kind == "docs" { "" } else { of };
            files.push((
                format!("content/{kind}/{kind}{day}.md"),
                post("T", day, of, "x\n"),
            ));
        }
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let served = site(&files);
    let read = |feed: &FeedOf, limit: u64| {
        let before = served.index.index.texts_read();
        let shown = entries(&served, feed, limit).len();
        (shown, served.index.index.texts_read() - before)
    };
    let docs = listing(&served, "docs");
    assert_eq!(read(&docs, 5), (5, 0));
    assert_eq!(read(&docs, 100), (28, 0));
    assert_eq!(read(&docs, 0), (0, 0));
    assert_eq!(read(&FeedOf::Posts, 5), (5, 0));
    // Several kinds together, with parents and by date.
    assert_eq!(read(&term("topics", "sea"), 7), (7, 0));
}

#[test]
fn a_term_has_the_items_of_every_kind_and_of_the_terms_below_it() {
    let of = |term: &str| format!("topics = [\"{term}\"]");
    let served = site(&[
        (
            "content/taxonomies/topics.toml",
            "[[terms]]\npath = \"sea\"\nname = \"Sea\"\n[[terms]]\npath = \"sea/boats\"\nname = \"Boats\"\n\
             [[terms]]\npath = \"land\"\nname = \"Land\"\n",
        ),
        ("content/posts/p.md", &post("P", 2, &of("sea"), "x\n")),
        ("content/posts/q.md", &post("Q", 6, &of("sea/boats"), "x\n")),
        ("content/recipes/r.md", &post("R", 4, &of("sea"), "x\n")),
        ("content/pages/dated.md", &post("D", 5, &of("sea"), "x\n")),
        ("content/pages/undated.md", &published(&of("sea"), "x\n")),
    ]);
    let sea = term("topics", "sea");
    assert_eq!(entries(&served, &sea, 100), ["q", "dated", "r", "p"]);
    assert_eq!(entries(&served, &sea, 3), ["q", "dated", "r"]);
    assert_eq!(entries(&served, &term("topics", "sea/boats"), 9), ["q"]);
    assert_eq!(entries(&served, &term("topics", "land"), 9), [""; 0]);
}

#[test]
fn an_author_has_their_posts() {
    let by = |name: &str, day| post("T", day, "", "x\n").replace("\"ana\"", &format!("\"{name}\""));
    let served = site(&[
        ("content/posts/a.md", &by("ana", 2)),
        ("content/posts/b.md", &by("ben", 3)),
        ("content/posts/c.md", &by("ana", 4)),
    ]);
    let ana = FeedOf::Author(IdentityName::new("ana").unwrap());
    assert_eq!(entries(&served, &ana, 9), ["c", "a"]);
}

#[test]
fn an_index_that_cannot_be_read_has_no_entries() {
    let index = damaged(&[("content/posts/a.md", post("A", 2, "", "x\n"))], "a");
    let found = Visitors::new(&index, now()).entries(&FeedOf::Posts, 9, &ItemDates::default());
    assert!(matches!(found, Err(IndexError::Damaged { .. })));
}

/// Every read that a feed needs may fail, and then the feed does, also while the dates of content with parents are read
/// for the first time.
#[test]
fn a_feed_fails_when_any_read_of_the_index_does() {
    let page = |day| post("Page", day, "topics = [\"sea\"]", "x\n");
    let served = site(&[
        (
            "content/taxonomies/topics.toml",
            "[[terms]]\npath = \"sea\"\nname = \"Sea\"\n",
        ),
        ("content/docs/a.md", &post("Doc", 2, "", "x\n")),
        ("content/docs/b.md", &post("Doc", 3, "", "x\n")),
        ("content/pages/a.md", &page(2)),
        ("content/pages/b.md", &page(3)),
    ]);
    for of in [listing(&served, "docs"), term("topics", "sea")] {
        let failed = (0..100)
            .take_while(|left| {
                served.index.left.store(*left, Ordering::Relaxed);
                let visitors = Visitors::new(&served.index, now());
                visitors.entries(&of, 9, &ItemDates::default()) == Err(Nth::<()>::failure())
            })
            .count();
        // The items with parents, each of them, and each that is shown.
        assert!(failed >= 5, "{of:?}: {failed}");
        served.index.left.store(usize::MAX, Ordering::Relaxed);
        assert_eq!(entries(&served, &of, 9), ["b", "a"]);
    }
}

/// What a file of a random site is: its kind, its day, and what it is of.
type Any = (usize, Option<u8>, bool, bool, bool);

/// The entries of random sites are those that a comparison of all items gives, sorted by nothing but their date.
#[test]
fn the_entries_of_random_sites_are_those_of_a_plain_comparison() {
    const KINDS: [&str; 4] = ["posts", "docs", "recipes", "pages"];
    let any = (
        0..KINDS.len(),
        prop::option::of(1_u8..6),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    );
    let sites = (prop::collection::vec(any, 0..14), 0_u64..8);
    let mut runner = TestRunner::new(ProptestConfig {
        cases: 150,
        failure_persistence: None,
        ..ProptestConfig::default()
    });
    let checked = runner.run(&sites, |(items, limit)| {
        let text = |(kind, day, sea, hidden, below): &Any| {
            let of = if *sea && *kind != 1 {
                "topics = [\"sea\"]\n"
            } else {
                ""
            };
            let parent = if *below && *kind == 1 {
                "parent = \"top\"\n"
            } else {
                ""
            };
            let more = format!("{of}{parent}");
            let day = day.or((*kind != 1 && *kind != 3).then_some(3));
            let text = day.map_or_else(
                || published(&more, "x\n"),
                |day| post("T", day, &more, "x\n"),
            );
            if *hidden {
                text.replace("published", "draft")
            } else {
                text
            }
        };
        let terms = "[[terms]]\npath = \"sea\"\nname = \"Sea\"\n".to_owned();
        let mut files = vec![
            ("content/taxonomies/topics.toml".to_owned(), terms),
            ("content/docs/top.md".to_owned(), published("", "x\n")),
        ];
        files.extend(
            items
                .iter()
                .enumerate()
                .map(|(at, item)| (format!("content/{}/i{at}.md", KINDS[item.0]), text(item))),
        );
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let served = site(&files);
        let days = |feed: &FeedOf| {
            let visitors = Visitors::new(&served.index, now());
            let found = visitors
                .entries(feed, limit, &ItemDates::default())
                .unwrap();
            assert!(found.iter().all(|item| item.body.is_empty()));
            let day = |item: &IndexedItem| item.item.details().dates.date().unwrap().instant();
            let day = |item| day(item).strftime("%d").to_string().parse::<u8>().unwrap();
            found.iter().map(day).collect::<Vec<_>>()
        };
        prop_assert_eq!(
            days(&FeedOf::Posts),
            plain(&items, limit, |item| item.0 == 0)
        );
        prop_assert_eq!(
            days(&listing(&served, "docs")),
            plain(&items, limit, |item| item.0 == 1)
        );
        prop_assert_eq!(
            days(&term("topics", "sea")),
            plain(&items, limit, |item| item.2 && item.0 != 1)
        );
        // Those with the same date are in the same order whatever the limit is.
        for feed in [
            FeedOf::Posts,
            listing(&served, "docs"),
            term("topics", "sea"),
        ] {
            let all = entries(&served, &feed, 100);
            let most = all.len().min(usize::try_from(limit).unwrap());
            prop_assert_eq!(&entries(&served, &feed, limit), &all[..most]);
        }
        Ok(())
    });
    checked.unwrap();
}

/// The dates that are kept are those of the index, not of a moment: what is not seen yet comes in when its time comes.
#[test]
fn an_item_whose_time_comes_is_in_the_feed_from_then_on() {
    let served = site(&[
        ("content/docs/a.md", &post("A", 3, "", "x\n")),
        ("content/docs/b.md", &post("B", 5, "", "x\n")),
        ("content/docs/c.md", &post("C", 4, "parent = \"b\"", "x\n")),
        (
            "content/docs/d.md",
            &post("D", 2, "", "x\n").replace("published", "draft"),
        ),
    ]);
    let docs = listing(&served, "docs");
    let dates = ItemDates::default();
    let newest = Visitors::new(&served.index, now());
    let newest = newest.entries(&docs, 1, &ItemDates::default()).unwrap();
    let comes = newest.first().unwrap().item.details().dates.date();
    let comes = comes.unwrap().instant();
    let at = |moment| {
        let found = Visitors::new(&served.index, moment)
            .entries(&docs, 9, &dates)
            .unwrap();
        let path = |item: &IndexedItem| item.item.path().to_string();
        found.iter().map(path).collect::<Vec<_>>()
    };
    // `c` is older than `b`, and is seen only with it.
    assert_eq!(at(comes - jiff::Span::new().seconds(1)), ["a"]);
    assert_eq!(at(comes), ["b", "c", "a"]);
    let before = served.index.index.texts_read();
    assert_eq!(at(now()), ["b", "c", "a"]);
    assert_eq!(served.index.index.texts_read() - before, 0);
}

/// An index that fails at any of its reads has no entries, and those that are asked for again are there.
#[test]
fn a_feed_that_could_not_read_the_dates_reads_them_again() {
    let mut served = site(&[
        ("content/docs/a.md", &post("A", 3, "", "x\n")),
        ("content/docs/b.md", &post("B", 5, "parent = \"a\"", "x\n")),
    ]);
    let docs = listing(&served, "docs");
    let dates = ItemDates::default();
    let mut failed = 0;
    loop {
        served.index.left = failed.into();
        let visitors = Visitors::new(&served.index, now());
        if let Ok(found) = visitors.entries(&docs, 9, &dates) {
            assert_eq!(found.len(), 2);
            break;
        }
        failed += 1;
    }
    assert!(failed > 2, "{failed}");
}

/// The days of the entries that a plain comparison gives: at most `limit` of the `wanted` that are not hidden, the
/// latest first.
fn plain(items: &[Any], limit: u64, wanted: impl Fn(&Any) -> bool) -> Vec<u8> {
    let shown = items.iter().filter(|item| !item.3 && wanted(item));
    let mut days: Vec<u8> = shown
        .filter_map(|item| item.1.or((item.0 != 1 && item.0 != 3).then_some(3)))
        .collect();
    days.sort_unstable_by(|one, another| another.cmp(one));
    days.truncate(usize::try_from(limit).unwrap());
    days
}
