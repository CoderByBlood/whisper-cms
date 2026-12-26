//! The names of patterns: pieces of Markdown that a site keeps once and shows in many places
//! (specs/036-content-components research R7).

use super::Slug;
use crate::configuration::InvalidValue;

/// The name of a pattern: a slug, which its file has too.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PatternName(Slug);

impl PatternName {
    /// The folder of a site repository that holds patterns.
    pub const FOLDER: &'static str = "content/patterns";

    /// The name `text`.
    ///
    /// ```
    /// use domain::content::PatternName;
    ///
    /// let letters = PatternName::new("letters")?;
    /// assert_eq!(letters.file(), "content/patterns/letters.md");
    /// assert!(PatternName::new("Letters").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Slug::new`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        Slug::new(text).map(Self)
    }

    /// The name as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Its file, from the top of the repository.
    #[must_use]
    pub fn file(&self) -> String {
        format!("{}/{self}.md", Self::FOLDER)
    }
}

impl std::fmt::Display for PatternName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
