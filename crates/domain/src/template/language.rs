//! The languages that templates are written in.

use std::fmt;

/// A template language that the host compiles and renders. A theme names one in its manifest
/// (`template_language`), and all its templates are written in it (research R16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TemplateLanguage {
    /// Twig/Jinja style: `{{ post.title }}`, `{% if %}`, `{% extends %}`
    /// (specs/023-template-engine/contracts/template-languages.md).
    Jinja,
}

impl TemplateLanguage {
    /// Every language this host offers, in order.
    pub const ALL: &'static [Self] = &[Self::Jinja];

    /// The name in a manifest.
    ///
    /// ```
    /// use domain::template::TemplateLanguage;
    ///
    /// assert_eq!(TemplateLanguage::Jinja.as_str(), "jinja");
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Jinja => "jinja",
        }
    }

    /// The language named `name`, exactly as a manifest writes it; `None` for one this host does not
    /// offer.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|language| language.as_str() == name)
    }
}

impl fmt::Display for TemplateLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
