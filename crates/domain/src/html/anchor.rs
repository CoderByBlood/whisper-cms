//! Heading anchors (specs/016-content-rendering research R7).

use std::fmt;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The identifier of a heading's element, which a link's `#` part names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Anchor(String);

impl Anchor {
    /// The anchor of a heading with the text `heading`: its letters, digits, and combining marks
    /// of any script, lowercase and composed, with one hyphen for each run of anything else
    /// between them; `section` when nothing is left.
    ///
    /// ```
    /// # use domain::html::Anchor;
    /// assert_eq!(Anchor::of("Überblick & Ziele").as_str(), "überblick-ziele");
    /// ```
    #[must_use]
    pub fn of(heading: &str) -> Self {
        let text: String = heading.chars().flat_map(char::to_lowercase).nfc().collect();
        let words: Vec<&str> = text
            .split(|c: char| !c.is_alphanumeric() && !is_combining_mark(c))
            .filter(|word| !word.is_empty())
            .collect();
        if words.is_empty() {
            Self::written("section")
        } else {
            Self(words.join("-"))
        }
    }

    /// The anchor an author wrote as the identifier of a heading's element.
    #[must_use]
    pub fn written(identifier: &str) -> Self {
        Self(identifier.to_owned())
    }

    /// The same anchor with `-` and `number` after it, for a heading whose anchor is taken.
    #[must_use]
    pub fn numbered(&self, number: u32) -> Self {
        Self(format!("{}-{number}", self.0))
    }

    /// The anchor, without `#`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
