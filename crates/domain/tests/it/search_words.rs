//! What a word is (specs/030-site-search FR-003, FR-004, FR-006; research R4).

use domain::search::{ItemWords, Language, Place, Spot, Typed, Vocabulary};
use proptest::prelude::*;
use unicode_normalization::UnicodeNormalization as _;

/// The words of `text` in the language `code`, or in none if it is empty.
fn words(text: &str, code: &str) -> Vec<String> {
    let language = Language::new(code).ok();
    let item = ItemWords::of([(Place::Text, text)], language.as_ref());
    let spots = item.spots(Place::Text).iter();
    spots
        .map(|spot| spot.form().word().as_str().to_owned())
        .collect()
}

#[test]
fn letters_digits_and_marks_make_words_and_everything_else_separates_them() {
    for (text, expected) in [
        ("Two wooden boats.", vec!["two", "wooden", "boats"]),
        (
            "e-mail node.js C++ 3,5",
            vec!["e", "mail", "node", "js", "c", "3", "5"],
        ),
        ("don\u{2019}t <b>_x_</b>", vec!["don", "t", "b", "x", "b"]),
        ("-- !? \u{1F600} \u{301}", vec![]),
        ("", vec![]),
        // A soft hyphen and characters that join are not there.
        (
            "boat\u{AD}s \u{6A9}\u{200C}\u{62A} x\u{FEFF}y",
            vec!["boats", "\u{6A9}\u{62A}", "xy"],
        ),
        // The stroke that makes Arabic words longer, also as part of another character.
        (
            "\u{FE71} \u{643}\u{640}\u{640}\u{62A}",
            vec!["\u{643}\u{62A}"],
        ),
        // Compatible characters are the same: full width, a ligature, a fraction of two numbers.
        (
            "\u{FF22}oat \u{FB01}n 1\u{BD}",
            vec!["boat", "fin", "11", "2"],
        ),
    ] {
        assert_eq!(words(text, ""), expected, "{text}");
    }
}

#[test]
fn accents_go_and_so_do_the_ways_to_encode_them() {
    for (text, expected) in [
        ("CAFÉ cafe\u{301} Café", vec!["cafe"; 3]),
        (
            "Straße Æsir œuvre Øre Đuro Łódź",
            vec!["strasse", "aesir", "oeuvre", "ore", "duro", "lodz"],
        ),
        ("ΟΔΟΣ οδός", vec!["οδοσ"; 2]),
        ("ёлка й", vec!["елка", "и"]),
        // Vowels of Arabic and Hebrew are signs that most texts leave out; so is a longer stroke.
        ("كَتَبَ كتـــب שָׁלוֹם", vec!["كتب", "كتب", "שלום"]),
        ("İstanbul IĞDIR ısı", vec!["istanbul", "igdir", "isi"]),
        // Korean syllables stay whole.
        ("한국", vec!["한국"]),
    ] {
        assert_eq!(words(text, ""), expected, "{text}");
    }
}

#[test]
fn a_language_keeps_its_own_letters() {
    for (code, text, expected) in [
        ("es", "año ano canción", vec!["año", "ano", "cancion"]),
        ("en", "año ano", vec!["ano", "ano"]),
        ("da", "Ærø på ö", vec!["ærø", "på", "o"]),
        ("no", "blåbær é", vec!["blåbær", "e"]),
        ("sv", "Räksmörgås é", vec!["räksmörgås", "e"]),
        ("fi", "Äiti", vec!["äiti"]),
        (
            "de",
            "Häuser Haus Straße Café",
            vec!["häuser", "haus", "straße", "cafe"],
        ),
        ("hu", "Kör kőr è", vec!["kör", "kőr", "e"]),
        (
            "ro",
            "\u{15F}i \u{219}i \u{163}ar\u{103} é",
            vec!["și", "și", "țară", "e"],
        ),
        ("tr", "IŞIK İğne âlem", vec!["ışık", "iğne", "alem"]),
        ("ru", "Йод ёж", vec!["йод", "еж"]),
        // An accent on such a letter goes, and the letter stays.
        ("da", "\u{1FB}", vec!["å"]),
    ] {
        assert_eq!(words(text, code), expected, "{code} {text}");
        let decomposed: String = text.nfd().collect();
        assert_eq!(words(&decomposed, code), expected, "{code} {text}");
    }
}

#[test]
fn writing_without_spaces_has_each_two_characters_and_the_last() {
    for (text, expected) in [
        ("東京都", vec!["東京", "京都", "都"]),
        ("東", vec!["東"]),
        (
            "カフェ。がらす",
            vec!["カフ", "フェ", "ェ", "がら", "らす", "す"],
        ),
        ("v2東京x", vec!["v2", "東京", "京", "x"]),
        // Thai has marks for vowels and tones, which are characters as others.
        ("เรือ", vec!["เร", "รื", "ือ", "อ"]),
    ] {
        for code in ["", "en"] {
            assert_eq!(words(text, code), expected, "{text}");
        }
    }
}

#[test]
fn marks_that_are_vowels_belong_to_their_word() {
    let read = words("படகு படகி", "ta");
    assert_eq!(read, ["படகு", "படகி"]);
}

#[test]
fn texts_stay_apart() {
    let item = ItemWords::of(
        [
            (Place::Title, "Two boats"),
            (Place::Text, "One two"),
            (Place::Text, "\u{2026}"),
            (Place::Text, "three"),
            (Place::Summary, ""),
        ],
        None,
    );
    let positions = |place| -> Vec<u32> {
        let spots = item.spots(place).iter();
        spots.map(Spot::position).collect()
    };
    assert_eq!(positions(Place::Title), [0, 1]);
    assert_eq!(positions(Place::Text), [0, 1, 3]);
    assert_eq!(positions(Place::Summary), Vec::<u32>::new());
    assert_eq!(item.length(), 5);
    let title = item.spots(Place::Title).first().unwrap();
    assert_eq!(title.form().stems(), []);
}

#[test]
fn of_an_endless_word_as_much_counts_as_can_be_typed() {
    let endless = "x".repeat(100_000);
    assert_eq!(words(&endless, "en"), ["x".repeat(Typed::MAX)]);
}

#[test]
fn a_mark_from_elsewhere_is_no_character_of_writing_without_spaces() {
    assert_eq!(words("一\u{DCA}ぁ", ""), words("一ぁ", ""));
    assert_eq!(words("東\u{301}京", ""), words("東京", ""));
    // One of its own is a character.
    assert_ne!(words("ก่า", ""), words("กา", ""));
}

#[test]
fn a_reader_that_has_read_much_reads_the_same() {
    let english = Language::new("en").unwrap();
    let mut vocabulary = Vocabulary::new(Some(&english));
    let many: Vec<String> = (0..140_000).map(|n| format!("w{n}")).collect();
    let many = many.join(" ");
    let once = |vocabulary: &mut Vocabulary| vocabulary.item([(Place::Text, "Two boats, two")]);
    let before = once(&mut vocabulary);
    assert_eq!(
        vocabulary.item([(Place::Text, many.as_str())]).length(),
        140_000
    );
    assert_eq!(once(&mut vocabulary), before);
    assert_eq!(
        before,
        ItemWords::of([(Place::Text, "Two boats, two")], Some(&english))
    );
}

proptest! {
    /// A word is what it is read as: reading it again changes nothing.
    #[test]
    fn a_word_finds_itself(text in "\\PC{0,40}", code in "(|en|es|tr|de|hu)") {
        let read = words(&text, &code);
        // The last mark of a run of Thai is a word that nobody can type by itself.
        for word in read.iter().filter(|word| word.contains(char::is_alphanumeric)) {
            let again = words(word, &code);
            prop_assert_eq!(again.first(), Some(word), "{:?}", text);
        }
    }

    /// Case, encoding, and accents make no difference to words of Latin letters.
    #[test]
    fn case_encoding_and_accents_change_nothing(text in "[a-zàâçéèêëîïôùûüÿ ]{0,40}") {
        let plain: String = text.nfd().filter(|c| !('\u{300}'..='\u{36F}').contains(c)).collect();
        let expected = words(&plain, "fr");
        for other in [
            text.to_uppercase(),
            text.nfd().collect(),
            text.nfc().collect(),
            text.clone(),
        ] {
            prop_assert_eq!(&words(&other, "fr"), &expected, "{:?}", other);
        }
    }
}

/// Only a word that has accents and whose stem depends on them has a stem of its own for them.
#[test]
fn a_stem_that_a_word_has_only_with_its_accents_is_known() {
    let accented = |text: &str| {
        let language = Language::new("fr").ok();
        let item = ItemWords::of([(Place::Text, text)], language.as_ref());
        let spots = item.spots(Place::Text).iter();
        spots
            .map(|spot| {
                let form = spot.form();
                let of_accents = form.accented_stem();
                assert!(of_accents.is_none_or(|stem| form.stems().contains(stem)));
                of_accents.is_some()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(accented("ete"), [false]);
    assert_eq!(accented("\u{E9}t\u{E9}"), [true]);
}
