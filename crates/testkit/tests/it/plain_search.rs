//! What the reference of all searches finds, by hand-written cases (specs/030-site-search FR-001 to
//! FR-006, FR-012, FR-013, and FR-015).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{Among, IndexedItem, Search};
use domain::content::{ContentKind, VisibleFrom};
use domain::search::{ItemWords, Language, Place, SearchTerms, Typed};
use jiff::Timestamp;
use testkit::content::{generated_indexed_items, sample_types};
use testkit::plain_search::plain_search;

/// Posts with these titles and texts, each a day older than the one before it.
fn posts(texts: &[(&str, &str)], language: &str) -> Vec<(IndexedItem, ItemWords)> {
    let language = Language::new(language).unwrap();
    // The status at this position is that of a published post.
    let published = domain::content::ContentStatus::ALL
        .iter()
        .position(|status| *status == domain::content::ContentStatus::Published);
    let published = u8::try_from(published.unwrap()).unwrap();
    let made: Vec<_> = (0..24)
        .map(|n| (published, -24 * n, false, 0))
        .take(texts.len())
        .collect();
    generated_indexed_items(&made)
        .into_iter()
        .zip(texts)
        .map(|(item, (title, text))| {
            let texts = [(Place::Title, *title), (Place::Text, *text)];
            (item, ItemWords::of(texts, Some(&language)))
        })
        .collect()
}

/// The positions among `items` of what `typed` finds, in order.
fn found(items: &[(IndexedItem, ItemWords)], typed: &str, language: &str) -> Vec<usize> {
    let language = Language::new(language).unwrap();
    let terms = SearchTerms::read(&Typed::new(typed), Some(&language));
    let search = Search {
        terms: &terms,
        kinds: &[ContentKind::Post],
        among: Among::All,
        by_date: false,
    };
    let given = items.iter().map(|(item, words)| (item, words));
    let kinds = sample_types();
    let matches = plain_search(&kinds, given, Timestamp::MAX, &search, (0, 100));
    assert_eq!(usize::try_from(matches.total).unwrap(), matches.items.len());
    let at = |id| items.iter().position(|(item, _)| item.item.id() == id);
    matches
        .items
        .into_iter()
        .map(|(id, _)| at(id).unwrap())
        .collect()
}

#[test]
fn an_item_is_found_by_its_words_their_forms_phrases_and_what_it_lacks() {
    let items = posts(
        &[
            ("Steam", "wooden boats on a lake"),
            ("A boat", "of steel"),
            ("Boats", "wooden toys, and boats"),
        ],
        "en",
    );
    for (typed, expected) in [
        ("boats", vec![2, 1, 0]),
        ("boat", vec![1, 2, 0]),
        ("wooden boat", vec![2, 0]),
        ("\"wooden boats\"", vec![0]),
        ("\"wooden boat\"", vec![]),
        ("boat -wooden", vec![1]),
        ("boats -\"wooden boats\"", vec![2, 1]),
        ("the boat of steel", vec![1]),
        ("plane", vec![]),
        ("boat plane", vec![]),
        ("-boat", vec![]),
    ] {
        assert_eq!(found(&items, typed, "en"), expected, "{typed}");
    }
}

#[test]
fn a_word_without_its_accents_finds_the_forms_of_the_word_that_has_them() {
    let items = posts(
        &[("", "ils songèrent"), ("", "elle songera"), ("", "le port")],
        "fr",
    );
    assert_eq!(found(&items, "songerent", "fr"), [0, 1]);
    assert_eq!(found(&items, "songèrent", "fr"), [0, 1]);
    // Without the item that has the accent, nothing tells which word is meant.
    assert_eq!(found(&items[1..], "songerent", "fr"), [0; 0]);
}

#[test]
fn writing_without_spaces_is_found_by_its_characters_in_order() {
    let items = posts(
        &[("", "東京都の港"), ("", "京都の寺"), ("", "東の京")],
        "ja",
    );
    assert_eq!(found(&items, "京都", "ja"), [1, 0]);
    assert_eq!(found(&items, "東京都", "ja"), [0]);
    assert_eq!(found(&items, "京", "ja"), [2, 1, 0]);
    assert_eq!(found(&items, "都京", "ja"), [0; 0]);
}

#[test]
fn equal_matches_come_newest_first_and_hidden_items_change_nothing() {
    let mut items = posts(
        &[
            ("Boat", ""),
            ("Boat", ""),
            ("Boat", "boat boat"),
            ("Lake", ""),
        ],
        "en",
    );
    // The third has the word more often, but among more words.
    assert_eq!(found(&items, "boat", "en"), [0, 1, 2]);
    let language = Language::new("en").unwrap();
    let terms = SearchTerms::read(&Typed::new("boat"), Some(&language));
    let search = Search {
        terms: &terms,
        kinds: &[ContentKind::Post],
        among: Among::All,
        by_date: true,
    };
    let types = sample_types();
    let ask = |items: &[(IndexedItem, ItemWords)], window| {
        let given = items.iter().map(|(item, words)| (item, words));
        plain_search(&types, given, Timestamp::MAX, &search, window)
    };
    let before = ask(&items, (0, 100));
    let ids: Vec<_> = before.items.iter().map(|(id, _)| id.clone()).collect();
    assert_eq!(ids, [0, 1, 2].map(|at: usize| items[at].0.item.id()));
    let page = ask(&items, (1, 1));
    assert_eq!((page.total, page.items), (3, before.items[1..2].to_vec()));
    let mut hidden = items[2].clone();
    hidden.0.visible_from = VisibleFrom::Never;
    items.push(hidden);
    assert_eq!(ask(&items, (0, 100)), before);
}
