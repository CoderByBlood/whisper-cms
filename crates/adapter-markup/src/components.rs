//! Components and patterns in a body (specs/036-content-components research R2, R3, R8, and R10).
//!
//! While Markdown becomes HTML, each tag of a component becomes a mark with a number, and a table beside it has
//! what was written. Then, for each document, [`pairs`] finds the beginning and the end that belong together, and
//! [`shown`] puts the forms in their places, with patterns as documents of their own. Forms come as tokens, so
//! nothing in a value can be a tag. The sanitizer still has the last word.

mod pairs;
mod places;
mod shown;

use application::markup::Used;
use domain::component::{ComponentTag, Components, Found};
use domain::content::PatternName;

use crate::tags::{Pair, Scan, Token, repeated};

pub(crate) use pairs::{Paired, paired};
pub(crate) use shown::{excess, render};

/// The element that marks a place: of a tag, before the forms are shown; of a component, after it.
pub(crate) const PLACE: &str = "whisper-place";
/// The attribute of [`PLACE`] with its number.
pub(crate) const NUMBER: &str = "n";

/// Whether `token` marks a place.
pub(crate) fn is_place(token: &Token) -> bool {
    matches!(token, Token::Open(name, _) | Token::Close(name) if name == PLACE)
}

/// The mark `number` of a place.
fn mark(number: impl std::fmt::Display) -> Token {
    Token::Open(
        PLACE.to_owned(),
        vec![(NUMBER.to_owned(), number.to_string())],
    )
}

/// The number of the tag that `token` marks.
fn number(token: &Token) -> Option<usize> {
    match token {
        Token::Open(name, attributes) if name == PLACE => attributes
            .first()
            .and_then(|(_, number)| number.parse().ok()),
        _ => None,
    }
}

/// What a tag of a component is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The beginning of one.
    Open,
    /// The end of one.
    Close,
    /// One without anything in it.
    Single,
}

/// A tag of a component or a pattern, as it was written.
#[derive(Debug)]
pub(crate) struct Tag {
    pub(crate) used: Used,
    pub(crate) kind: Kind,
    /// Its attributes, with one that was repeated once more for each time.
    pub(crate) attributes: Vec<Pair>,
    /// Its place in the body, in bytes.
    pub(crate) at: usize,
    /// Whether it is among the words for an image, where there are only words.
    pub(crate) in_words: bool,
}

impl Tag {
    /// Whether it is for blocks; one that the site does not have is taken for such.
    fn is_block(&self, components: &Components) -> bool {
        match &self.used {
            Used::Component(tag) => {
                !matches!(components.find(tag), Found::Component(_, one) if one.is_inline())
            }
            Used::Pattern(_) => true,
        }
    }
}

/// A body as HTML with a mark for each tag of a component.
#[derive(Debug, Default)]
pub(crate) struct Document {
    /// Its HTML, with the marks.
    pub(crate) html: String,
    /// The same as tokens.
    pub(crate) tokens: Vec<Token>,
    pub(crate) tags: Vec<Tag>,
}

/// What the element `name` with `attributes` uses, if it is no element of HTML.
pub(crate) fn used(name: &str, attributes: &[Pair]) -> Option<Used> {
    if name == Used::PATTERN {
        let name = attributes.iter().find(|(name, _)| name == "name");
        let name = name.and_then(|(_, value)| PatternName::new(value.trim()).ok());
        return Some(Used::Pattern(name));
    }
    ComponentTag::parse(name).map(Used::Component)
}

/// Puts a mark in the place of each tag of a component in `tokens`, which are those of a piece of HTML, and adds
/// these to `tags`. `html` is what was written, `scan` is where its tags are, and `at` gives their places in the body.
/// Among the words for an image, they are taken out.
pub(crate) fn mark_tags(
    tokens: Vec<Token>,
    (html, scan): (&str, &Scan),
    at: impl Fn(usize) -> usize,
    in_words: bool,
    tags: &mut Vec<Tag>,
) -> Vec<Token> {
    let mut places = scan.tags.iter().map(|(start, _)| *start);
    let marked = tokens.into_iter().filter_map(|token| {
        let (name, attributes, open) = match &token {
            Token::Text(_) => return Some(token),
            Token::Open(name, attributes) => (name, attributes.as_slice(), true),
            Token::Close(name) => (name, &[][..], false),
        };
        let start = places.next().unwrap_or_default();
        // Nobody else can mark a place.
        if name == PLACE {
            return None;
        }
        let Some(used) = used(name, attributes) else {
            return Some(token);
        };
        let (again, single) = if open {
            repeated(html, start)
        } else {
            (Vec::new(), false)
        };
        let again = again.into_iter().map(|name| (name, String::new()));
        let kind = match (open, single) {
            (false, _) => Kind::Close,
            (true, true) => Kind::Single,
            (true, false) => Kind::Open,
        };
        tags.push(Tag {
            used,
            kind,
            attributes: attributes.iter().cloned().chain(again).collect(),
            at: at(start),
            in_words,
        });
        (!in_words).then(|| mark(tags.len() - 1))
    });
    marked.collect()
}
