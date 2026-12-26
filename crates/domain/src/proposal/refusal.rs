//! Why a proposal is refused when it is made (contracts/host-interface.md *Results*).

/// The reason that a plugin gets for a proposal that is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum ProposalRefusal {
    /// It is not the JSON of a proposal.
    #[error("it is not written as a proposal is")]
    Malformed,
    /// The handler made as many as it may, or the plugin added as many entries to the menus of the page.
    #[error(
        "a handler may make at most 16 proposals, and a plugin may add at most 20 entries to the menus of a page"
    )]
    TooMany,
    /// It, or all insertions and widgets of the handler together, are too large.
    #[error("an insertion or a widget may have at most 16 KiB, and those of one handler 128 KiB")]
    TooLarge,
    /// A status, a redirect, an entry of a menu, or a widget, and the page is made.
    #[error(
        "a status, a redirect, an entry of a menu, or a widget is possible only before the page is made"
    )]
    TooLate,
    /// A status that is not on the list.
    #[error("a status must be 403, 404, 410, 451, or 503")]
    Status,
    /// A redirect that leads elsewhere, or nowhere else, or an address that a feed or a menu may not have.
    #[error(
        "a redirect must lead to another address of the site, an address in a feed begins with `/` or \
         `https://`, and one in a menu begins with `/`, `https://`, `http://`, `mailto:`, or `tel:`"
    )]
    Address,
    /// A header that is not on the list.
    #[error("it is no header that a plugin may add")]
    Header,
    /// A value that is not valid, or that would weaken the page.
    #[error("one of its values is not permitted")]
    Value,
    /// An entry at a place where it does not belong, or a place that does not exist.
    #[error("it does not belong at this place")]
    Place,
    /// A `meta` name, the relation of a link, or an element of a feed, that is not permitted.
    #[error(
        "it is no name of a `meta` entry, no relation of a link, or no element of a feed, that is permitted"
    )]
    Entry,
    /// HTML that the site does not permit in content, or a widget with an `id`.
    #[error("it has HTML that the site does not permit in content, or is a widget with an `id`")]
    Markup,
    /// A script from an address that is not granted.
    #[error("the site does not grant scripts from this address")]
    Source,
}

impl ProposalRefusal {
    /// Every reason, in the order of the numbers.
    pub const ALL: &'static [Self] = &[
        Self::Malformed,
        Self::TooMany,
        Self::TooLarge,
        Self::TooLate,
        Self::Status,
        Self::Address,
        Self::Header,
        Self::Value,
        Self::Place,
        Self::Entry,
        Self::Markup,
        Self::Source,
    ];

    /// The number that the host function returns.
    ///
    /// ```
    /// use domain::proposal::ProposalRefusal;
    ///
    /// assert_eq!(ProposalRefusal::Malformed.number(), 1);
    /// assert_eq!(ProposalRefusal::Source.number(), 12);
    /// ```
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Malformed => 1,
            Self::TooMany => 2,
            Self::TooLarge => 3,
            Self::TooLate => 4,
            Self::Status => 5,
            Self::Address => 6,
            Self::Header => 7,
            Self::Value => 8,
            Self::Place => 9,
            Self::Entry => 10,
            Self::Markup => 11,
            Self::Source => 12,
        }
    }

    /// The name in reports, metrics, and test files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::TooMany => "too-many",
            Self::TooLarge => "too-large",
            Self::TooLate => "too-late",
            Self::Status => "status",
            Self::Address => "address",
            Self::Header => "header",
            Self::Value => "value",
            Self::Place => "place",
            Self::Entry => "entry",
            Self::Markup => "markup",
            Self::Source => "source",
        }
    }

    /// The reason named `name`.
    ///
    /// ```
    /// use domain::proposal::ProposalRefusal;
    ///
    /// assert_eq!(ProposalRefusal::named("too-many"), Some(ProposalRefusal::TooMany));
    /// assert_eq!(ProposalRefusal::named("fine"), None);
    /// ```
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }
}
