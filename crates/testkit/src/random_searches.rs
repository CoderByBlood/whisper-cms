//! Random words of items and random searches for them, made of few words, so that searches find
//! something, some of it in several forms (specs/030-site-search SC-007).

use domain::search::{ItemWords, Language, Place, SearchTerms, Typed, Vocabulary};

use crate::random_answers::{below, one};
use crate::random_modules::next;

/// Words that follow each other in texts: forms of French words with and without accents, very common
/// ones, writing without spaces, numbers, and what separates words.
const PIECES: [&str; 40] = [
    "bateau",
    "Bateaux",
    "BATEAU",
    "chanter",
    "chantera",
    "chantèrent",
    "chanterent",
    "songèrent",
    "songerent",
    "songera",
    "élève",
    "eleve",
    "ELEVÉ",
    "le",
    "la",
    "de",
    "et",
    "port",
    "ports",
    "mer",
    "vieux port",
    "vieux",
    "C++",
    "node.js",
    "2026",
    "20-26",
    "l'été",
    "ete",
    "東京都",
    "京都",
    "東",
    "東京",
    "京",
    "まち",
    "mer東",
    "—",
    "…",
    "naïve",
    "naïf",
    "Straße",
];

/// What a search has besides words.
const SIGNS: [&str; 8] = ["\"", "\"", "-", "-\"", "«", "»", " - ", "\"\""];

/// `count` pieces of text.
fn text(state: &mut u64, count: usize) -> String {
    let pieces: Vec<&str> = (0..count).map(|_| one(state, &PIECES)).collect();
    pieces.join(" ")
}

/// The words of an item, as `vocabulary` reads them: often few, sometimes many, and perhaps none in a
/// place.
pub fn words(state: &mut u64, vocabulary: &mut Vocabulary) -> ItemWords {
    let texts: Vec<(Place, String)> = [
        (Place::Title, 4),
        (Place::Summary, 5),
        (Place::Summary, 3),
        (Place::Text, 30),
        (Place::Text, 4),
    ]
    .into_iter()
    .map(|(place, most)| {
        let count = below(state, most);
        (place, text(state, count))
    })
    .collect();
    vocabulary.item(texts.iter().map(|(place, text)| (*place, text.as_str())))
}

/// What a visitor types: one to five pieces, some in quotes or left out.
pub fn typed(state: &mut u64) -> Typed {
    let mut typed = String::new();
    for _ in 0..=below(state, 5) {
        if below(state, 4) == 0 {
            typed.push_str(one(state, &SIGNS));
        }
        typed.push_str(one(state, &PIECES));
        if below(state, 8) != 0 {
            typed.push(' ');
        }
    }
    Typed::new(&typed)
}

/// A search in `language`.
pub fn terms(state: &mut u64, language: Option<&Language>) -> SearchTerms {
    SearchTerms::read(&typed(state), language)
}

/// The language that has the most of these words.
#[must_use]
pub fn language() -> Option<Language> {
    Language::new("fr").ok()
}

/// One of `list`.
pub fn choice<'a, T>(state: &mut u64, list: &'a [T]) -> Option<&'a T> {
    list.get(below(state, list.len()))
}

/// Whether something with the chance of one in `of` happens.
pub fn chance(state: &mut u64, of: u64) -> bool {
    next(state).is_multiple_of(of.max(1))
}
