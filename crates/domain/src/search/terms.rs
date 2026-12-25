//! Reading a search.

use std::fmt;
use std::sync::Arc;

use super::word::{Kind, Token};
use super::{Form, Language, Vocabulary, Word};

/// A search as its visitor typed it, cut after [`Typed::MAX`] characters. People search for names and
/// illnesses, so nothing shows its text by accident: it has no `Display`, and `Debug` gives only its
/// length.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Typed(String);

impl Typed {
    /// The most characters that count.
    pub const MAX: usize = 200;

    /// What was typed.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self(text.chars().take(Self::MAX).collect())
    }

    /// What the first field `name` of the form that `query` sends holds; `None` without such a field.
    ///
    /// ```
    /// use domain::search::Typed;
    ///
    /// let typed = Typed::of_form("page=2&q=wooden+b%C3%B6at&q=x", "q").unwrap();
    /// assert_eq!(typed.text(), "wooden böat");
    /// assert_eq!(typed.as_form("q"), "q=wooden+b%C3%B6at");
    /// ```
    #[must_use]
    pub fn of_form(query: &str, name: &str) -> Option<Self> {
        url::form_urlencoded::parse(query.as_bytes())
            .find(|(field, _)| field == name)
            .map(|(_, text)| Self::new(&text))
    }

    /// The query of a form whose field `name` holds this.
    #[must_use]
    pub fn as_form(&self, name: &str) -> String {
        url::form_urlencoded::Serializer::new(String::new())
            .append_pair(name, &self.0)
            .finish()
    }

    /// The text, for showing it to the one who typed it.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Typed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Typed({} characters)", self.0.chars().count())
    }
}

/// A part of a phrase.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Part {
    /// This word.
    Word(Word),
    /// Any word that begins with this one, a single character of writing without spaces. Only the
    /// last part of a phrase is one.
    Beginning(Word),
}

/// One thing that a result must have.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Sought {
    /// The word, or another form of it.
    Word(Arc<Form>),
    /// These one after the other, as they are written.
    Phrase(Vec<Part>),
}

impl Sought {
    /// Whether it is the same thing as `other`: also the same word, typed with other accents.
    fn is_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Word(one), Self::Word(another)) => one.word() == another.word(),
            _ => self == other,
        }
    }
}

/// A search: what a result must have, and what it must not have.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SearchTerms {
    sought: Vec<Sought>,
    left_out: Vec<Vec<Part>>,
    ignored: Vec<Word>,
}

impl fmt::Debug for SearchTerms {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (sought, left_out) = (self.sought.len(), self.left_out.len());
        write!(f, "SearchTerms({sought} sought, {left_out} left out)")
    }
}

/// A piece of a search: a word, or what is in quotes.
struct Piece<'a> {
    text: &'a str,
    quoted: bool,
    out: bool,
}

/// Whether `character` begins or ends a quotation, also as telephones and word processors write it.
const fn is_quote(character: char) -> bool {
    matches!(
        character,
        '"' | '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{AB}' | '\u{BB}'
    )
}

/// The pieces of `typed`.
fn pieces(typed: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = typed.trim_start();
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let after = rest.strip_prefix('-');
        let after = after.filter(|after| !after.starts_with(char::is_whitespace));
        let out = after.is_some();
        rest = after.unwrap_or(rest);
        let inner = rest.strip_prefix(is_quote);
        let quoted = inner.is_some();
        let (text, left) = inner.map_or_else(
            || {
                let end =
                    rest.find(|character: char| character.is_whitespace() || is_quote(character));
                rest.split_at(end.unwrap_or(rest.len()))
            },
            |inner| inner.split_once(is_quote).unwrap_or((inner, "")),
        );
        rest = left.trim_start();
        Some(Piece { text, quoted, out })
    })
}

/// The phrase of `tokens`.
fn phrase(tokens: &[Token]) -> Vec<Part> {
    let word = |token: &Token| Part::Word(token.form.word().clone());
    match tokens.split_last() {
        // What follows the last character is not known, so a longer text has other words there.
        Some((last, before)) if last.kind == Kind::Last { alone: false } => {
            before.iter().map(word).collect()
        }
        Some((last, before)) if last.kind == Kind::Last { alone: true } => {
            let last = Part::Beginning(last.form.word().clone());
            before.iter().map(word).chain([last]).collect()
        }
        _ => tokens.iter().map(word).collect(),
    }
}

/// What a result must have for `tokens`, which are not in quotes: each word by itself, and writing
/// without spaces as it is.
fn each(tokens: &[Token]) -> impl Iterator<Item = Sought> {
    tokens
        .split_inclusive(|token| token.kind != Kind::Pair)
        .map(|run| match run {
            [token] if token.kind == Kind::Spaced => Sought::Word(Arc::clone(&token.form)),
            run => Sought::Phrase(phrase(run)),
        })
}

impl SearchTerms {
    /// The most words that count.
    pub const MAX: usize = 10;

    /// Reads what was typed on a site in `language`. Words in quotes are a phrase, and a quotation
    /// without an end goes to the end; `-` right before a word or a quotation leaves out what has it.
    /// Very common words are ignored unless they are in quotes, or there is nothing else to find.
    ///
    /// ```
    /// # use domain::search::{Language, SearchTerms, Typed};
    /// let english = Language::new("en").unwrap();
    /// let read = |typed| SearchTerms::read(&Typed::new(typed), Some(&english));
    /// assert_eq!(read("the history of \"wooden boats\" -steam").sought().len(), 2);
    /// assert!(read("-steam").sought().is_empty());
    /// ```
    #[must_use]
    pub fn read(typed: &Typed, language: Option<&Language>) -> Self {
        let mut vocabulary = Vocabulary::new(language);
        let (mut sought, mut left_out) = (Vec::new(), Vec::new());
        for piece in pieces(typed.text()) {
            let mut tokens = Vec::new();
            vocabulary.read(piece.text, |token| tokens.push(token.clone()));
            if tokens.is_empty() {
                // Nothing in it is a word.
            } else if piece.out {
                left_out.push(phrase(&tokens));
            } else if piece.quoted {
                sought.push(Sought::Phrase(phrase(&tokens)));
            } else {
                sought.extend(each(&tokens));
            }
        }
        let common = |one: &Sought| match one {
            Sought::Word(form) => vocabulary.is_common(form.word()),
            Sought::Phrase(_) => false,
        };
        let others = sought.iter().any(|one| !common(one));
        let mut terms = Self::default();
        let mut room = Self::MAX;
        for one in sought {
            if terms.sought.iter().any(|before| before.is_as(&one)) {
                continue;
            }
            let ignored = others && common(&one);
            match one {
                Sought::Word(form) if ignored || room == 0 => terms.ignore([form.word().clone()]),
                Sought::Word(form) => {
                    room -= 1;
                    terms.sought.push(Sought::Word(form));
                }
                Sought::Phrase(mut parts) => {
                    let over = parts.split_off(parts.len().min(room));
                    room -= parts.len();
                    terms.ignore(over.into_iter().map(Part::into_word));
                    if !parts.is_empty() {
                        terms.sought.push(Sought::Phrase(parts));
                    }
                }
            }
        }
        for parts in left_out {
            // A part of a phrase would leave out more than was asked for.
            if parts.len() > room {
                terms.ignore(parts.into_iter().map(Part::into_word));
            } else if !terms.left_out.contains(&parts) {
                room -= parts.len();
                terms.left_out.push(parts);
            }
        }
        terms
    }

    /// Notes that `words` do not count.
    fn ignore(&mut self, words: impl IntoIterator<Item = Word>) {
        for word in words {
            if !self.ignored.contains(&word) {
                self.ignored.push(word);
            }
        }
    }

    /// What a result must have, in the order of the search. With nothing, there are no results.
    #[must_use]
    pub fn sought(&self) -> &[Sought] {
        &self.sought
    }

    /// The phrases that a result must not have; a single word is a phrase of one.
    #[must_use]
    pub fn left_out(&self) -> &[Vec<Part>] {
        &self.left_out
    }

    /// The words that did not count, because they are very common or over the limit. Only for whom
    /// typed them.
    #[must_use]
    pub fn ignored(&self) -> &[Word] {
        &self.ignored
    }

    /// How many words count.
    #[must_use]
    pub fn words(&self) -> usize {
        let sought = self.sought.iter().map(|one| match one {
            Sought::Word(_) => 1,
            Sought::Phrase(parts) => parts.len(),
        });
        sought.chain(self.left_out.iter().map(Vec::len)).sum()
    }
}

impl Part {
    /// The word, or the beginning of one.
    #[must_use]
    pub const fn word(&self) -> &Word {
        match self {
            Self::Word(word) | Self::Beginning(word) => word,
        }
    }

    fn into_word(self) -> Word {
        match self {
            Self::Word(word) | Self::Beginning(word) => word,
        }
    }
}
