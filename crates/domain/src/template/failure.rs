//! Why a rendering fails.

use std::fmt;

use super::{PARENT, TemplateName};

/// Why a rendering stopped (research R10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderReason {
    /// The page would be larger than [`super::TemplateLimits::OUTPUT`].
    TooLarge,
    /// The rendering did more than [`super::TemplateLimits::WORK`], or a range was longer than
    /// [`super::TemplateLimits::RANGE`].
    TooMuchWork,
    /// A value was not of the kind its use needs, such as a loop over a number.
    WrongKind,
    /// The theme has no template of the name asked for.
    NoTemplate,
}

impl RenderReason {
    /// The name in logs and metrics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TooLarge => "too-large",
            Self::TooMuchWork => "too-much-work",
            Self::WrongKind => "wrong-kind",
            Self::NoTemplate => "no-template",
        }
    }

    /// What happened, for people.
    #[must_use]
    pub const fn says(self) -> &'static str {
        match self {
            Self::TooLarge => "the page is too large",
            Self::TooMuchWork => "the template did too much work",
            Self::WrongKind => "a value is not of the kind that its use needs",
            Self::NoTemplate => "the theme has no such template",
        }
    }
}

/// A rendering that stopped: why, and where. It never holds a value of the context.
#[derive(Clone, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[error("{}{template}:{line}:{column}: {}", if *original { PARENT } else { "" }, reason.says())]
pub struct RenderFailure {
    /// Why.
    pub reason: RenderReason,
    /// The template where it stopped.
    pub template: TemplateName,
    /// Whether it is the parent theme's own template of that name, which a child theme's names as `parent:<name>`.
    pub original: bool,
    /// The line, from 1; 0 when not known.
    pub line: u32,
    /// The column in characters, from 1; 0 when not known.
    pub column: u32,
}

impl fmt::Display for RenderReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
