//! Slugs: the name of an item in its address.

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::{UnicodeNormalization, is_nfc};

use crate::configuration::InvalidValue;

/// The part of an item's address that names it: 1–100 lowercase letters and digits of any
/// script, the marks that follow them, and single hyphens between them, in Unicode composed form
/// (NFC), so two slugs that look the same are the same.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Slug(String);

impl Slug {
    /// The most characters a slug may have.
    pub const MAX: usize = 100;

    /// Checks a slug.
    ///
    /// ```
    /// # use domain::content::Slug;
    /// assert!(Slug::new("hello-world").is_ok());
    /// assert!(Slug::new("Hello World").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], or [`InvalidValue::Slug`] with the
    /// closest valid slug, when there is one.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        let value = value.into();
        Self::check(&value).map(|()| Self(value))
    }

    /// Whether `value` is a slug: as [`Slug::new`], without keeping it.
    pub(super) fn check(value: &str) -> Result<(), InvalidValue> {
        let length = value.chars().count();
        if length == 0 {
            Err(InvalidValue::Empty)
        } else if length > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: length,
            })
        } else if follows_rule(value) {
            Ok(())
        } else {
            Err(InvalidValue::Slug {
                suggestion: Self::suggest(value),
            })
        }
    }

    /// The slug an item gets from its file name, `name`, when its front matter gives none.
    ///
    /// # Errors
    ///
    /// As [`Slug::new`], once `name` is in composed form.
    pub fn from_file_name(name: &str) -> Result<Self, InvalidValue> {
        Self::new(name.nfc().collect::<String>())
    }

    /// The valid slug closest to `text`: in composed form and lowercase, with every run of other
    /// characters made one hyphen, without hyphens at either end, cut to 100 characters.
    #[must_use]
    pub fn suggest(text: &str) -> Option<Self> {
        let lower: String = text.nfc().flat_map(char::to_lowercase).nfc().collect();
        let mut candidate = String::new();
        let mut after_base = false;
        for c in lower.chars() {
            if is_base(c) || (after_base && is_combining_mark(c)) {
                candidate.push(c);
                after_base = true;
            } else {
                if !candidate.is_empty() && !candidate.ends_with('-') {
                    candidate.push('-');
                }
                after_base = false;
            }
        }
        let cut: String = candidate.chars().take(Self::MAX).collect();
        let trimmed = cut.trim_end_matches('-');
        follows_rule(trimmed).then(|| Self(trimmed.to_owned()))
    }

    /// The slug.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A letter or digit that is its own lowercase form.
fn is_base(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_lowercase() || c.is_ascii_digit()
    } else {
        c.is_alphanumeric() && !c.is_uppercase() && c.to_lowercase().eq([c])
    }
}

/// Whether `text` is in composed form and made of bases, the marks that follow them, and single
/// hyphens between them.
fn follows_rule(text: &str) -> bool {
    let mut previous: Option<char> = None;
    let mut valid = (text.is_ascii() || is_nfc(text)) && !text.is_empty();
    for c in text.chars() {
        let after_base = previous.is_some_and(|p| p != '-');
        valid &= is_base(c) || (after_base && (c == '-' || is_combining_mark(c)));
        previous = Some(c);
    }
    valid && previous != Some('-')
}
