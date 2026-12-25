//! How a search is read (specs/030-site-search data-model.md *Reading a search*, and the edge cases of
//! spec.md).

use domain::search::{Language, Part, SearchTerms, Sought, Typed, Word};
use proptest::prelude::*;

fn read(typed: &str) -> SearchTerms {
    SearchTerms::read(&Typed::new(typed), Language::new("en").ok().as_ref())
}

fn phrase(parts: &[Part]) -> String {
    let parts = parts.iter().map(|part| match part {
        Part::Word(word) => word.as_str().to_owned(),
        Part::Beginning(word) => format!("{}*", word.as_str()),
    });
    parts.collect::<Vec<_>>().join(" ")
}

/// What is sought and left out: words as they are, and phrases in quotes.
fn told(terms: &SearchTerms) -> String {
    let sought = terms.sought().iter().map(|one| match one {
        Sought::Word(form) => form.word().as_str().to_owned(),
        Sought::Phrase(parts) => format!("\"{}\"", phrase(parts)),
    });
    let out = terms
        .left_out()
        .iter()
        .map(|parts| format!("-\"{}\"", phrase(parts)));
    sought.chain(out).collect::<Vec<_>>().join(" ")
}

fn ignored(terms: &SearchTerms) -> Vec<&str> {
    terms.ignored().iter().map(Word::as_str).collect()
}

#[test]
fn words_quotations_and_what_is_left_out() {
    for (typed, expected) in [
        ("wooden boats", "wooden boats"),
        ("  Wooden\tBOATS  ", "wooden boats"),
        ("\"wooden boats\" old", "\"wooden boats\" old"),
        (
            "\u{201C}wooden boats\u{201D} \u{AB}old\u{BB}",
            "\"wooden boats\" \"old\"",
        ),
        // Without an end, it goes to the end.
        ("old \"wooden boats", "old \"wooden boats\""),
        ("old\"wooden boats\"new", "old \"wooden boats\" new"),
        (
            "boats -steam -\"big ship\"",
            "boats -\"steam\" -\"big ship\"",
        ),
        // Only right before a word or a quotation, and not within a word.
        ("boats - steam", "boats steam"),
        ("e-mail boats-", "e mail boats"),
        ("--boats sail", "sail -\"boats\""),
        ("boats -node.js", "boats -\"node js\""),
        ("node.js", "node js"),
        // Once is enough.
        (
            "boats Boats bóats \"boats\" \"boats\" -x -x",
            "boats \"boats\" -\"x\"",
        ),
        ("", ""),
        ("-", ""),
        ("-- \"\" -\"\" !?", ""),
        ("-steam", "-\"steam\""),
    ] {
        assert_eq!(told(&read(typed)), expected, "{typed}");
    }
}

#[test]
fn writing_without_spaces_is_sought_as_it_is() {
    for (typed, expected) in [
        ("東京都", "\"東京 京都\""),
        ("東", "\"東*\""),
        ("東京 boats", "\"東京\" boats"),
        ("x東京都y", "x \"東京 京都\" y"),
        // Within quotes, the end of a run is known when something follows it.
        ("\"東京 x\"", "\"東京 京 x\""),
        ("\"x 東\"", "\"x 東*\""),
        ("x -東京都", "x -\"東京 京都\""),
    ] {
        assert_eq!(told(&read(typed)), expected, "{typed}");
    }
}

#[test]
fn very_common_words_are_ignored_when_there_are_others() {
    for (typed, expected, left) in [
        ("the history of boats", "history boats", vec!["the", "of"]),
        ("the the", "the", vec![]),
        ("to be or not to be", "to be or not", vec![]),
        ("the \"of\"", "\"of\"", vec!["the"]),
        ("the -boats", "the -\"boats\"", vec![]),
        ("boats -the", "boats -\"the\"", vec![]),
    ] {
        let terms = read(typed);
        assert_eq!(told(&terms), expected, "{typed}");
        assert_eq!(ignored(&terms), left, "{typed}");
    }
    let without = SearchTerms::read(&Typed::new("the boats"), None);
    assert_eq!(told(&without), "the boats");
}

#[test]
fn ten_words_count() {
    let ten = "a1 a2 a3 a4 a5 a6 a7 a8 a9 a10";
    let all = read(ten);
    assert_eq!((all.words(), ignored(&all)), (10, vec![]));
    let more = read(&format!("{ten} a11 A11 -a12 a1"));
    assert_eq!(told(&more), told(&all));
    assert_eq!(ignored(&more), ["a11", "a12"]);
    // A quotation counts with each of its words, and what is over is cut off.
    let cut = read("a1 a2 a3 a4 a5 a6 a7 a8 \"b1 b2 b3\" \"c1\"");
    assert_eq!(told(&cut), "a1 a2 a3 a4 a5 a6 a7 a8 \"b1 b2\"");
    assert_eq!(ignored(&cut), ["b3", "c1"]);
    // One that is to be left out is taken whole or not at all.
    let out = read("a1 a2 a3 a4 a5 a6 a7 a8 -\"b1 b2 b3\" -b4");
    assert_eq!(told(&out), "a1 a2 a3 a4 a5 a6 a7 a8 -\"b4\"");
    assert_eq!(ignored(&out), ["b1", "b2", "b3"]);
}

#[test]
fn two_hundred_characters_count() {
    let long = format!("{} boats", "é".repeat(194));
    assert_eq!(Typed::new(&long).text(), long);
    assert_eq!(read(&long).words(), 2);
    let longer = format!("é{long}");
    assert_eq!(Typed::new(&longer).text().chars().count(), Typed::MAX);
    assert!(told(&read(&longer)).ends_with(" boat"));
}

#[test]
fn nothing_shows_a_search_by_accident() {
    let typed = Typed::new("illness");
    assert_eq!(format!("{typed:?}"), "Typed(7 characters)");
    let terms = read("illness \"of a\" -name");
    assert_eq!(format!("{terms:?}"), "SearchTerms(2 sought, 1 left out)");
    let words = terms.sought().iter().filter_map(|one| match one {
        Sought::Word(_) => None,
        Sought::Phrase(parts) => parts.first().map(Part::word),
    });
    assert_eq!(words.count(), 1);
}

proptest! {
    /// Any text gives a search within the limits, and the same again.
    #[test]
    fn any_text_is_a_search_within_the_limits(text in "(\\PC|[\" \\-東a]){0,250}") {
        let terms = read(&text);
        prop_assert!(terms.words() <= SearchTerms::MAX);
        prop_assert!(terms.sought().iter().all(|one| !matches!(one, Sought::Phrase(p) if p.is_empty())));
        prop_assert!(terms.left_out().iter().all(|parts| !parts.is_empty()));
        prop_assert!(terms == read(&text));
    }
}
