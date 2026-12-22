//! What a theme accepts, and what becomes of a proposal (research R10).

use std::collections::BTreeSet;

use super::{Detour, Place, Proposal, ProposalKind};

/// One thing that a theme's package can say about proposals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AcceptanceRule {
    /// Statuses.
    Status,
    /// Redirects.
    Redirect,
    /// Headers other than a content policy.
    Headers,
    /// Content policies.
    ContentPolicy,
    /// Scripts, which need their place too.
    Scripts,
    /// Everything at a place.
    Place(Place),
}

impl AcceptanceRule {
    /// Every rule, in the order of the documentation.
    pub const ALL: &'static [Self] = &[
        Self::Status,
        Self::Redirect,
        Self::Headers,
        Self::ContentPolicy,
        Self::Scripts,
        Self::Place(Place::HeadStart),
        Self::Place(Place::HeadEnd),
        Self::Place(Place::BodyStart),
        Self::Place(Place::BodyEnd),
    ];

    /// Its key in a manifest.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Redirect => "redirect",
            Self::Headers => "headers",
            Self::ContentPolicy => "content_policy",
            Self::Scripts => "scripts",
            Self::Place(Place::HeadStart) => "head_start",
            Self::Place(Place::HeadEnd) => "head_end",
            Self::Place(Place::BodyStart) => "body_start",
            Self::Place(Place::BodyEnd) => "body_end",
        }
    }

    /// The rule with `key`.
    #[must_use]
    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|rule| rule.key() == key)
    }
}

/// What a theme accepts: everything but what it refuses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceptanceRules(BTreeSet<AcceptanceRule>);

impl AcceptanceRules {
    /// The rules of a theme that refuses `refused`.
    ///
    /// ```
    /// use domain::proposal::{AcceptanceRule, AcceptanceRules};
    ///
    /// let rules = AcceptanceRules::refusing([AcceptanceRule::Scripts]);
    /// assert!(rules.never_scripts() && !rules.never_anything());
    /// ```
    #[must_use]
    pub fn refusing(refused: impl IntoIterator<Item = AcceptanceRule>) -> Self {
        Self(refused.into_iter().collect())
    }

    /// What it refuses, in the order of the documentation.
    pub fn refused(&self) -> impl Iterator<Item = AcceptanceRule> {
        self.0.iter().copied()
    }

    /// Whether it accepts `proposal`.
    #[must_use]
    pub fn accepts(&self, proposal: &Proposal) -> bool {
        let refuses = |rule| self.0.contains(&rule);
        match proposal {
            Proposal::Detour(Detour::Status(_)) => !refuses(AcceptanceRule::Status),
            Proposal::Detour(Detour::Redirect { .. }) => !refuses(AcceptanceRule::Redirect),
            Proposal::Header(header) if header.name() == "content-security-policy" => {
                !refuses(AcceptanceRule::ContentPolicy)
            }
            Proposal::Header(_) => !refuses(AcceptanceRule::Headers),
            Proposal::Insertion(insertion) => {
                let script = insertion.kind() == ProposalKind::Script;
                let no_script = script && refuses(AcceptanceRule::Scripts);
                !(no_script || refuses(AcceptanceRule::Place(insertion.place())))
            }
        }
    }

    /// Whether it accepts no script, wherever it is.
    #[must_use]
    pub fn never_scripts(&self) -> bool {
        self.0.contains(&AcceptanceRule::Scripts) || self.no_place()
    }

    /// Whether it accepts nothing at all.
    #[must_use]
    pub fn never_anything(&self) -> bool {
        // A script needs a place too.
        let others = AcceptanceRule::ALL.iter();
        others
            .filter(|rule| **rule != AcceptanceRule::Scripts)
            .all(|rule| self.0.contains(rule))
    }

    fn no_place(&self) -> bool {
        let mut places = Place::ALL.iter();
        places.all(|place| self.0.contains(&AcceptanceRule::Place(*place)))
    }
}

/// What became of a proposal that was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Decision {
    /// The visitor gets it.
    Applied,
    /// The theme's rules do not accept it.
    Discarded,
    /// The theme, or a plugin before it, said something else.
    Conflict,
    /// The page does not have the place.
    NoPlace,
    /// It is not for this page.
    NotHere,
    /// It did not fit with those before it.
    TooLarge,
    /// The active theme made no page.
    NoTheme,
}

impl Decision {
    /// Every decision there is.
    pub const ALL: &'static [Self] = &[
        Self::Applied,
        Self::Discarded,
        Self::Conflict,
        Self::NoPlace,
        Self::NotHere,
        Self::TooLarge,
        Self::NoTheme,
    ];

    /// The name in traces, metrics, and test files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Discarded => "discarded",
            Self::Conflict => "conflict",
            Self::NoPlace => "no-place",
            Self::NotHere => "not-here",
            Self::TooLarge => "too-large",
            Self::NoTheme => "no-theme",
        }
    }

    /// The decision named `name`.
    ///
    /// ```
    /// use domain::proposal::Decision;
    ///
    /// assert_eq!(Decision::named("no-place"), Some(Decision::NoPlace));
    /// assert_eq!(Decision::named("fine"), None);
    /// ```
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }
}
