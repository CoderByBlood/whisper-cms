//! The language of a site.

use std::fmt;

use icu_locale_core::LanguageIdentifier;

use super::rules::Rules;
use crate::configuration::InvalidValue;

/// The language of a site: a standard code, such as `en` or `pt-BR`, in its usual spelling.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Language {
    code: String,
    rules: Option<Rules>,
}

impl Language {
    /// Checks a code: a language of two or three letters, and perhaps a script, a region, and
    /// variants.
    ///
    /// ```
    /// # use domain::search::Language;
    /// assert_eq!(Language::new("PT-br").unwrap().as_str(), "pt-BR");
    /// assert!(Language::new("english").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for what is no such code.
    pub fn new(code: &str) -> Result<Self, InvalidValue> {
        LanguageIdentifier::try_from_str(code)
            .ok()
            .filter(|_| !code.contains('_'))
            .filter(|parsed| !parsed.is_unknown() && parsed.language.as_str().len() <= 3)
            .map(|parsed| Self {
                code: parsed.to_string(),
                rules: Rules::of(parsed.language.as_str()),
            })
            .ok_or(InvalidValue::Malformed {
                reason: "must be the standard code of a language, such as `en` or `pt-BR`",
            })
    }

    /// The code.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.code
    }

    /// Whether the forms of its words are known here. Without, words are found as they are.
    #[must_use]
    pub const fn has_rules(&self) -> bool {
        self.rules.is_some()
    }

    /// The rules of its words.
    pub(super) const fn rules(&self) -> Option<Rules> {
        self.rules
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code)
    }
}
