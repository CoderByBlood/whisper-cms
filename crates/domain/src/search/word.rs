//! What a word is (specs/030-site-search research R3, R4).

use std::collections::HashMap;
use std::sync::Arc;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::{compose, decompose_canonical, is_combining_mark};

use super::Language;
use super::rules::Rules;

/// The most characters of a word that count, as many as a search has.
const LONGEST: usize = super::Typed::MAX;

/// The longest piece of a text, in bytes, whose words are remembered, and how many pieces are.
const REMEMBERED: (usize, usize) = (48, 1 << 17);

/// A word as it is stored and searched for: in lower case, in one encoding, and without accents,
/// except on the letters that the site's language counts as its own. In writing without spaces, it is
/// two characters that follow each other, or the last one.
///
/// Only a [`Vocabulary`] makes one, so that a word that is not in this form cannot exist:
///
/// ```compile_fail
/// let word = domain::search::Word("Boat".into());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Word(Arc<str>);

impl Word {
    /// The word.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the forms of a word share, by the rules of the site's language: `boat` for `boats`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stem(Arc<str>);

impl Stem {
    /// The stem.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A word and the stems it is listed under: that of the word as written, and that of the word without
/// accents if it is another. None without rules, and in writing without spaces.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Form {
    word: Word,
    stems: Vec<Stem>,
    accented: bool,
}

impl Form {
    /// The word.
    #[must_use]
    pub const fn word(&self) -> &Word {
        &self.word
    }

    /// Its stems.
    #[must_use]
    pub fn stems(&self) -> &[Stem] {
        &self.stems
    }

    /// The stem that it has only because it is written with accents, if there is one. A search for the
    /// word without them finds that stem only here.
    #[must_use]
    pub fn accented_stem(&self) -> Option<&Stem> {
        self.stems.first().filter(|_| self.accented)
    }
}

/// How a word was found in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Between separators.
    Spaced,
    /// Two characters of writing without spaces.
    Pair,
    /// The last character of writing without spaces, and whether it is the only one.
    Last { alone: bool },
}

/// A word of a text.
#[derive(Clone, Debug)]
pub(super) struct Token {
    pub form: Arc<Form>,
    pub kind: Kind,
}

/// Reads the words of texts in one language, or in none. It remembers words that it has read, which
/// makes nothing but reading them again quicker.
#[derive(Debug, Default)]
pub struct Vocabulary {
    rules: Option<Rules>,
    known: HashMap<String, Arc<[Token]>>,
}

impl Vocabulary {
    /// A reader of texts in `language`.
    #[must_use]
    pub fn new(language: Option<&Language>) -> Self {
        Self {
            rules: language.and_then(Language::rules),
            known: HashMap::new(),
        }
    }

    /// Shows `each` the words of `text` in order.
    pub(super) fn read(&mut self, text: &str, mut each: impl FnMut(&Token)) {
        // A space never becomes part of a word, so each piece can be read by itself.
        for piece in text.split_ascii_whitespace() {
            if let Some(known) = self.known.get(piece) {
                known.iter().for_each(&mut each);
                continue;
            }
            let tokens = tokens(piece, self.rules);
            tokens.iter().for_each(&mut each);
            self.remember(piece, tokens);
        }
    }

    /// Remembers that `piece` has the words `tokens`, unless it is long.
    fn remember(&mut self, piece: &str, tokens: Vec<Token>) {
        if piece.len() <= REMEMBERED.0 {
            if self.known.len() >= REMEMBERED.1 {
                self.known.clear();
            }
            self.known.insert(piece.to_owned(), tokens.into());
        }
    }

    /// Whether `word` is one of the very common words of the language.
    pub(super) fn is_common(&self, word: &Word) -> bool {
        self.rules
            .is_some_and(|rules| rules.is_common(word.as_str()))
    }
}

/// What a character is to the words of a text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    /// It separates words.
    Between,
    /// A letter, digit, or mark of writing with spaces between words.
    Spaced,
    /// One of writing without.
    Unspaced,
}

impl Sort {
    fn of(character: char) -> Self {
        if !character.is_alphanumeric() && !is_combining_mark(character) {
            return Self::Between;
        }
        match u32::from(character) {
            // Thai and Lao; Burmese; Khmer; Chinese and Japanese.
            0x0E00..=0x0EFF
            | 0x1000..=0x109F
            | 0xA9E0..=0xA9FF
            | 0xAA60..=0xAA7F
            | 0x1780..=0x17FF
            | 0x19E0..=0x19FF
            | 0x2E80..=0x30FF
            | 0x31F0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0x1_B000..=0x1_B16F
            | 0x2_0000..=0x3_FFFF => Self::Unspaced,
            _ => Self::Spaced,
        }
    }
}

/// Whether `character` only changes the letter before it. Some of the signs over Arabic are letters to
/// Unicode, and accents here.
fn is_mark(character: char) -> bool {
    is_combining_mark(character) || is_accent(character)
}

/// The words of `piece`, which has no spaces.
fn tokens(piece: &str, rules: Option<Rules>) -> Vec<Token> {
    let written = written(piece, rules);
    let mut runs: Vec<(Sort, String)> = Vec::new();
    let mut last = Sort::Between;
    for character in written.chars() {
        // A mark belongs to the letter before it, whatever writing it is from. One of writing with
        // spaces is left out where it has no letter before it, and in writing without spaces, whose
        // words are of characters, as it would count as one.
        let sort = match Sort::of(character) {
            Sort::Between => Sort::Between,
            Sort::Spaced if is_mark(character) && last != Sort::Spaced => continue,
            _ if is_mark(character) && last != Sort::Between => last,
            sort => sort,
        };
        match runs.last_mut() {
            Some((before, run)) if last == sort && *before == sort => run.push(character),
            _ if sort != Sort::Between => runs.push((sort, character.to_string())),
            _ => {}
        }
        last = sort;
    }
    runs.iter()
        .filter(|(_, run)| {
            run.chars()
                .any(|character| character.is_alphanumeric() && !is_accent(character))
        })
        .flat_map(|(sort, run)| {
            if *sort == Sort::Unspaced {
                pairs(run)
            } else {
                vec![spaced(run, rules)]
            }
        })
        .collect()
}

/// `piece` in lower case and one encoding, with its accents.
fn written(piece: &str, rules: Option<Rules>) -> String {
    let turkish = rules == Some(Rules::Turkish);
    if piece.is_ascii() && !turkish {
        return piece.to_ascii_lowercase();
    }
    let lower = |character: char| {
        let first = match character {
            'I' if turkish => Some('ı'),
            'İ' if turkish => Some('i'),
            _ => None,
        };
        first
            .into_iter()
            .chain(character.to_lowercase().filter(move |_| first.is_none()))
    };
    piece
        .nfkc()
        // A soft hyphen, characters that join or do not, and the stroke that makes Arabic words longer.
        .filter(|character| {
            !matches!(
                character,
                '\u{AD}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}' | '\u{640}'
            )
        })
        .flat_map(lower)
        .nfc()
        .map(|character| match character {
            // Romanian letters are often written with a cedilla instead of their comma.
            'ş' if rules == Some(Rules::Romanian) => 'ș',
            'ţ' if rules == Some(Rules::Romanian) => 'ț',
            // The Greek letter at the end of a word.
            'ς' => 'σ',
            other => other,
        })
        .collect()
}

/// The word that is written as `run`.
fn spaced(run: &str, rules: Option<Rules>) -> Token {
    let written: String = run.chars().take(LONGEST).collect();
    let word = unaccented(&written, rules.map_or("", Rules::letters));
    let stem = |form: &str| {
        let stem = rules.map(|rules| Stem(rules.stem(form).into()));
        stem.filter(|stem| !stem.0.is_empty())
    };
    let own = stem(&word);
    let accented = stem(&written).filter(|stem| own.as_ref() != Some(stem));
    let (is_accented, stems) = (
        accented.is_some(),
        accented.into_iter().chain(own).collect(),
    );
    Token {
        form: Arc::new(Form {
            word: Word(word.into()),
            stems,
            accented: is_accented,
        }),
        kind: Kind::Spaced,
    }
}

/// The words of `run`, writing without spaces: each two characters, and the last.
fn pairs(run: &str) -> Vec<Token> {
    let run = unaccented(run, "");
    let after = run.chars().skip(1).map(Some).chain([None]);
    let alone = run.chars().nth(1).is_none();
    run.chars()
        .zip(after)
        .map(|(first, second)| Token {
            form: Arc::new(Form {
                word: Word([first].into_iter().chain(second).collect::<String>().into()),
                stems: Vec::new(),
                accented: false,
            }),
            kind: second.map_or(Kind::Last { alone }, |_| Kind::Pair),
        })
        .collect()
}

/// Whether `mark` is an accent or another sign that readers do without, and not a vowel as the marks of
/// Tamil or Thai are.
const fn is_accent(mark: char) -> bool {
    matches!(
        mark as u32,
        // Latin, Greek, and Cyrillic; Hebrew; Arabic.
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE20..=0xFE2F
            | 0x0591..=0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06ED
    )
}

/// `written` without accents, except on `letters`.
fn unaccented(written: &str, letters: &str) -> String {
    if written.is_ascii() {
        return written.to_owned();
    }
    let mut plain = String::with_capacity(written.len());
    for character in written.chars() {
        let mut kept: Option<char> = None;
        let mut marks: Vec<char> = Vec::new();
        // The letter without its marks comes first.
        decompose_canonical(character, |part| match kept {
            None => kept = Some(part),
            Some(letter) if is_accent(part) => {
                let own = compose(letter, part).filter(|both| letters.contains(*both));
                kept = own.or(kept);
            }
            Some(_) => marks.push(part),
        });
        match kept {
            Some(letter) if letters.contains(letter) => plain.push(letter),
            Some(letter) if is_accent(letter) => {}
            // Letters that are others with a stroke, or two in one.
            Some('ß') => plain.push_str("ss"),
            Some('æ') => plain.push_str("ae"),
            Some('œ') => plain.push_str("oe"),
            Some('ø') => plain.push('o'),
            Some('đ') => plain.push('d'),
            Some('ł') => plain.push('l'),
            Some('ı') => plain.push('i'),
            other => plain.extend(other),
        }
        plain.extend(marks);
    }
    plain.nfc().collect()
}
