//! Titles and excerpts.

use crate::configuration::InvalidValue;
use crate::configuration::site::text;

/// An item's title: 1–200 characters on one line, without control characters or surrounding
/// whitespace.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentTitle(String);

impl ContentTitle {
    /// The most characters a title may have.
    pub const MAX: usize = 200;

    /// Checks a title.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], [`InvalidValue::ControlCharacter`]
    /// (line breaks included), or [`InvalidValue::SurroundingWhitespace`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        let value = value.into();
        if value.contains(['\u{2028}', '\u{2029}']) {
            Err(InvalidValue::ControlCharacter)
        } else {
            text(value, Self::MAX, false).map(Self)
        }
    }

    /// The title.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A short summary of an item: 1–1,000 characters of plain text, line feeds allowed. Surrounding
/// whitespace is removed and Windows line endings become line feeds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Excerpt(String);

impl Excerpt {
    /// The most characters an excerpt may have.
    pub const MAX: usize = 1000;

    /// Checks an excerpt.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`] when nothing is left after trimming, [`InvalidValue::TooLong`], or
    /// [`InvalidValue::ControlCharacter`] for a control character other than a line feed.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        let value = value.into().replace("\r\n", "\n");
        text(value.trim().to_owned(), Self::MAX, true).map(Self)
    }

    /// The excerpt.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
