//! The languages with rules (specs/030-site-search FR-008 to FR-010, SC-009; research R2, R3, R5).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::collections::BTreeMap;

use domain::configuration::Fingerprint;
use domain::search::{Form, ItemWords, Language, Place, SearchTerms, Sought, Typed};

/// Pairs of words with the same published stem (`=`), and with different ones (`!`).
const PAIRS: &str = include_str!("../fixtures/search/forms.txt");

/// The languages of FR-009.
const CODES: [&str; 18] = [
    "ar", "da", "de", "el", "en", "es", "fi", "fr", "hu", "it", "nl", "no", "pt", "ro", "ru", "sv",
    "ta", "tr",
];

fn form(word: &str, code: &str) -> Form {
    let language = Language::new(code).unwrap();
    let item = ItemWords::of([(Place::Text, word)], Some(&language));
    let [spot] = item.spots(Place::Text) else {
        panic!("{code} {word} is one word");
    };
    spot.form().clone()
}

/// Whether two words share a stem.
fn related(first: &Form, second: &Form) -> bool {
    first
        .stems()
        .iter()
        .any(|stem| second.stems().contains(stem))
}

#[test]
fn a_code_is_a_standard_one() {
    for (code, usual) in [
        ("en", "en"),
        ("PT-br", "pt-BR"),
        ("zh-hant-tw", "zh-Hant-TW"),
        ("gsw", "gsw"),
    ] {
        let language = Language::new(code).unwrap();
        assert_eq!(language.as_str(), usual);
        assert_eq!(language.to_string(), usual);
    }
    for code in [
        "",
        "e",
        "e1",
        "english",
        "en_US",
        "en US",
        "und",
        "en-",
        "-",
        "en-u-ca-greg",
    ] {
        let error = Language::new(code).unwrap_err().to_string();
        assert!(error.contains("`pt-BR`"), "{code}: {error}");
    }
}

#[test]
fn regions_and_the_two_ways_of_norwegian_have_the_rules_of_their_language() {
    for code in CODES.into_iter().chain(["pt-BR", "nb", "nn", "en-GB"]) {
        assert!(Language::new(code).unwrap().has_rules(), "{code}");
    }
    assert!(!Language::new("ja").unwrap().has_rules());
    let of = |code| form("båtene", code);
    assert_eq!(of("nb"), of("no"));
    assert_eq!(of("nn"), of("no"));
}

#[test]
fn published_forms_find_each_other_and_unrelated_words_do_not() {
    let mut counts: BTreeMap<&str, [usize; 2]> = BTreeMap::new();
    let mut stems = String::new();
    for line in PAIRS.lines().filter(|line| !line.starts_with('#')) {
        let [code, sign, first, second] = line.split(' ').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        let (first, second) = (form(first, code), form(second, code));
        assert_eq!(related(&first, &second), sign == "=", "{line}");
        let [same, other] = counts.entry(code).or_default();
        *(if sign == "=" { same } else { other }) += 1;
        for stem in first.stems().iter().chain(second.stems()) {
            stems.push_str(stem.as_str());
            stems.push('\n');
        }
    }
    assert!(counts.keys().eq(CODES.iter()), "{counts:?}");
    assert!(
        counts
            .values()
            .all(|[same, other]| *same >= 20 && *other >= 5),
        "{counts:?}"
    );
    // An index has stems of the rules that built it. When this differs, raise `INDEX_SCHEMA_VERSION`,
    // so that no index with the old ones is read, and then change this.
    assert_eq!(
        Fingerprint::of(stems.as_bytes()).to_string(),
        "sha256:afa10c674efb808e592e98f34da6dd3aed6eb926c53cf2bd0e5b0a2290bb11b1"
    );
}

#[test]
fn a_word_is_listed_under_the_stems_with_and_without_its_accents() {
    let stems = |word: &str| -> Vec<String> {
        let form = form(word, "fr");
        form.stems()
            .iter()
            .map(|stem| stem.as_str().to_owned())
            .collect()
    };
    assert_eq!(stems("songèrent"), ["song", "songerent"]);
    assert_eq!(stems("songera"), ["song"]);
    assert_eq!(stems("bateaux"), ["bateau"]);
    // Without a language, or one without rules, there are only words.
    assert_eq!(form("boats", "ja").stems(), []);
}

#[test]
fn a_letter_of_its_own_makes_another_word() {
    for (code, first, second) in [
        ("es", "ano", "año"),
        ("sv", "ratt", "rätt"),
        ("tr", "ılık", "ilik"),
    ] {
        let (first, second) = (form(first, code), form(second, code));
        assert_ne!(first.word(), second.word());
        assert!(!related(&first, &second), "{code}");
    }
}

/// By the published rules of German, letters with dots are listed with those without, which joins
/// `Häuser` and `Haus`. As typed, they stay two words, and the one that was typed counts more.
#[test]
fn german_letters_with_dots_make_other_words_with_the_same_forms() {
    for (first, second) in [("haus", "häuser"), ("schon", "schön")] {
        let (first, second) = (form(first, "de"), form(second, "de"));
        assert_ne!(first.word(), second.word());
        assert!(related(&first, &second));
    }
}

/// The lists that the project wrote itself are as the others: each word is one that a search has.
#[test]
fn the_common_words_of_each_language_are_in_the_form_of_a_search() {
    let lists = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/search/common");
    let names = [
        "arabic",
        "danish",
        "german",
        "greek",
        "english",
        "spanish",
        "finnish",
        "french",
        "hungarian",
        "italian",
        "dutch",
        "norwegian",
        "portuguese",
        "romanian",
        "russian",
        "swedish",
        "tamil",
        "turkish",
    ];
    for (code, name) in CODES.into_iter().zip(names) {
        let list = std::fs::read_to_string(lists.join(format!("{name}.txt"))).unwrap();
        let language = Language::new(code).unwrap();
        assert!(list.lines().is_sorted_by(|a, b| a < b), "{name}");
        assert!(list.lines().count() >= 80, "{name}");
        for word in list.lines() {
            assert_eq!(form(word, code).word().as_str(), word, "{name}");
            // It is ignored beside another word, and sought in quotes or alone.
            let sought = |typed: &str| -> Vec<Sought> {
                let read = SearchTerms::read(&Typed::new(typed), Some(&language));
                read.sought().to_vec()
            };
            assert!(
                sought(&format!("{word} 4711")) == sought("4711"),
                "{name} {word}"
            );
            assert_eq!(
                sought(&format!("\"{word}\" 4711")).len(),
                2,
                "{name} {word}"
            );
            assert_eq!(sought(word).len(), 1, "{name} {word}");
        }
    }
}
