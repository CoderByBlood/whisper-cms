//! What a feed lists (specs/031-feeds research R2): the newest visible items with a date, of what the
//! page of the feed shows.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{ContentIndex as _, IndexError};
use application::visibility::Visitors;
use domain::content::{ContentKind, TaxonomySlug, TermId, TermPath, TypeSlug};
use domain::feed::FeedOf;
use domain::policy::IdentityName;

use crate::history::published;
use crate::served::Served;
use crate::themed::{damaged, now, post, site};

/// The files of the entries of the feed of `of`, at most `limit`, in their order.
fn entries(served: &Served, of: &FeedOf, limit: u64) -> Vec<String> {
    let visitors = Visitors::new(&served.index, now());
    let found = visitors.entries(of, limit).unwrap();
    let path = |item: &application::index::IndexedItem| item.item.path().to_string();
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
    let found = Visitors::new(&index, now()).entries(&FeedOf::Posts, 9);
    assert!(matches!(found, Err(IndexError::Damaged { .. })));
}
