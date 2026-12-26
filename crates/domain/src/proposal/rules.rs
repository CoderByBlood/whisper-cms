//! What a theme accepts, and what becomes of a proposal (research R10).

use std::collections::BTreeMap;

use super::{Detour, Place, Proposal, ProposalKind};
use crate::feed::FeedPlace;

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
    /// Entries of menus.
    Menus,
    /// Widgets.
    Widgets,
}

impl AcceptanceRule {
    /// Every rule for pages, in the order of the documentation.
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
        Self::Menus,
        Self::Widgets,
    ];

    /// Every rule for feeds, in the order of the documentation. The first four are also for pages.
    pub const FEEDS: &'static [Self] = &[
        Self::Status,
        Self::Redirect,
        Self::Headers,
        Self::ContentPolicy,
        Self::Place(Place::Feed(FeedPlace::Feed)),
        Self::Place(Place::Feed(FeedPlace::Entry)),
        Self::Place(Place::Feed(FeedPlace::EntryTextStart)),
        Self::Place(Place::Feed(FeedPlace::EntryTextEnd)),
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
            Self::Place(Place::Feed(FeedPlace::Feed)) => "feed",
            Self::Place(Place::Feed(FeedPlace::Entry)) => "entry",
            Self::Place(Place::Feed(FeedPlace::EntryTextStart)) => "entry_text_start",
            Self::Place(Place::Feed(FeedPlace::EntryTextEnd)) => "entry_text_end",
            Self::Menus => "menus",
            Self::Widgets => "widgets",
        }
    }

    /// The rule for pages with `key`.
    #[must_use]
    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|rule| rule.key() == key)
    }

    /// The rule for feeds with `key`.
    #[must_use]
    pub fn of_feed_key(key: &str) -> Option<Self> {
        Self::FEEDS.iter().copied().find(|rule| rule.key() == key)
    }
}

/// What a theme accepts: everything but what it refuses, for pages and for feeds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceptanceRules {
    /// What it says about pages.
    pages: BTreeMap<AcceptanceRule, bool>,
    /// What it says about feeds.
    feeds: BTreeMap<AcceptanceRule, bool>,
}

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
        Self::saying(refused.into_iter().map(|rule| (rule, false)))
    }

    /// The rules of a theme that says `said` about pages: whether it accepts each. It accepts what it says
    /// nothing about.
    ///
    /// ```
    /// use domain::proposal::{AcceptanceRule, AcceptanceRules};
    ///
    /// let rules = AcceptanceRules::saying([(AcceptanceRule::Status, false), (AcceptanceRule::Headers, true)]);
    /// assert!(rules.refused().eq([AcceptanceRule::Status]));
    /// ```
    #[must_use]
    pub fn saying(said: impl IntoIterator<Item = (AcceptanceRule, bool)>) -> Self {
        Self {
            pages: said.into_iter().collect(),
            feeds: BTreeMap::new(),
        }
    }

    /// These rules of a child theme, and what its `parent` says where it says nothing itself, for pages and for
    /// feeds.
    ///
    /// ```
    /// use domain::proposal::{AcceptanceRule, AcceptanceRules};
    ///
    /// let parent = AcceptanceRules::refusing([AcceptanceRule::Status, AcceptanceRule::Headers]);
    /// let child = AcceptanceRules::saying([(AcceptanceRule::Status, true)]);
    /// assert!(child.over(&parent).refused().eq([AcceptanceRule::Headers]));
    /// ```
    #[must_use]
    pub fn over(&self, parent: &Self) -> Self {
        let both = |child: &BTreeMap<_, _>, parent: &BTreeMap<_, _>| {
            let all = parent.iter().chain(child);
            all.map(|(rule, accepts)| (*rule, *accepts)).collect()
        };
        Self {
            pages: both(&self.pages, &parent.pages),
            feeds: both(&self.feeds, &parent.feeds),
        }
    }

    /// These rules, of a theme that says `said` about feeds: whether it accepts each. What it does not say is
    /// as for pages.
    ///
    /// ```
    /// use domain::proposal::{AcceptanceRule, AcceptanceRules};
    ///
    /// let rules = AcceptanceRules::refusing([AcceptanceRule::Status]);
    /// assert!(rules.refused_in_feeds().eq([AcceptanceRule::Status]));
    /// let rules = rules.with_feeds([(AcceptanceRule::Status, true)]);
    /// assert_eq!(rules.refused_in_feeds().count(), 0);
    /// ```
    #[must_use]
    pub fn with_feeds(self, said: impl IntoIterator<Item = (AcceptanceRule, bool)>) -> Self {
        Self {
            feeds: said.into_iter().collect(),
            ..self
        }
    }

    /// What it says about pages, in the order of the documentation.
    pub fn of_pages(&self) -> impl Iterator<Item = (AcceptanceRule, bool)> {
        self.pages.iter().map(|(rule, accepts)| (*rule, *accepts))
    }

    /// What it says about feeds, in the order of the documentation.
    pub fn of_feeds(&self) -> impl Iterator<Item = (AcceptanceRule, bool)> {
        self.feeds.iter().map(|(rule, accepts)| (*rule, *accepts))
    }

    /// What it refuses for feeds, in the order of the documentation.
    pub fn refused_in_feeds(&self) -> impl Iterator<Item = AcceptanceRule> {
        let refuses = |rule: &AcceptanceRule| self.refuses(*rule, true);
        AcceptanceRule::FEEDS.iter().copied().filter(refuses)
    }

    /// Whether it refuses what `rule` is about, for a feed or for a page.
    fn refuses(&self, rule: AcceptanceRule, feed: bool) -> bool {
        let said = self.feeds.get(&rule).filter(|_| feed);
        let said = said.or_else(|| self.pages.get(&rule));
        said.is_some_and(|accepts| !accepts)
    }

    /// What it refuses for pages, in the order of the documentation.
    pub fn refused(&self) -> impl Iterator<Item = AcceptanceRule> {
        let refused = self.pages.iter().filter(|(_, accepts)| !**accepts);
        refused.map(|(rule, _)| *rule)
    }

    /// Whether it accepts `proposal`, for a `feed` or for a page.
    #[must_use]
    pub fn accepts(&self, proposal: &Proposal, feed: bool) -> bool {
        let refuses = |rule| self.refuses(rule, feed);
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
            Proposal::Menu(_) => self.accepts_entries(),
            Proposal::Widget(_) => self.accepts_widgets(),
        }
    }

    /// Whether it accepts entries of menus.
    #[must_use]
    pub fn accepts_entries(&self) -> bool {
        !self.refuses(AcceptanceRule::Menus, false)
    }

    /// Whether it accepts widgets of plugins.
    #[must_use]
    pub fn accepts_widgets(&self) -> bool {
        !self.refuses(AcceptanceRule::Widgets, false)
    }

    /// Whether it accepts no script, wherever it is.
    #[must_use]
    pub fn never_scripts(&self) -> bool {
        self.refuses(AcceptanceRule::Scripts, false) || self.no_place()
    }

    /// Whether it accepts nothing at all.
    #[must_use]
    pub fn never_anything(&self) -> bool {
        // A script needs a place too.
        let others = AcceptanceRule::ALL.iter();
        others
            .filter(|rule| **rule != AcceptanceRule::Scripts)
            .all(|rule| self.refuses(*rule, false))
            && AcceptanceRule::FEEDS
                .iter()
                .all(|rule| self.refuses(*rule, true))
    }

    fn no_place(&self) -> bool {
        let mut places = Place::ALL.iter();
        places.all(|place| self.refuses(AcceptanceRule::Place(*place), false))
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
    /// The page does not have the place, the theme not the location, or the owner did not place the widget.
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
