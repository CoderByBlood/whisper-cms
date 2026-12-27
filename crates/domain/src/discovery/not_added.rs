//! Why an address that an extension adds is not in the sitemap (specs/038-sitemaps-discovery research R5).

/// Why an address that an extension adds is not in the sitemap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, thiserror::Error)]
pub enum NotAdded {
    /// It is not below the site's address, or it is no address, or it has a query.
    #[error("it is no address of this site without a query")]
    NoAddress,
    /// It is longer than an address in a sitemap may be.
    #[error("it is longer than an address in a sitemap may be")]
    TooLong,
    /// Visitors find nothing there. It says the same of what is hidden.
    #[error("visitors find nothing there")]
    Nothing,
    /// An item, a listing, or an archive that the sitemap has, unless it is to be left out.
    #[error("the sitemap has what is there by itself, unless it is left out")]
    Own,
    /// A redirect, a search, a feed, a file, or a later page of an archive.
    #[error("what is there does not belong into a sitemap")]
    Unfit,
    /// It was added before.
    #[error("it was added before")]
    Twice,
    /// The extension has added as many as it may.
    #[error("an extension adds at most 10,000 addresses")]
    TooMany,
}

impl NotAdded {
    /// Every reason.
    pub const ALL: &'static [Self] = &[
        Self::NoAddress,
        Self::TooLong,
        Self::Nothing,
        Self::Own,
        Self::Unfit,
        Self::Twice,
        Self::TooMany,
    ];

    /// The name in test files and reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoAddress => "no-address",
            Self::TooLong => "too-long",
            Self::Nothing => "nothing",
            Self::Own => "own",
            Self::Unfit => "unfit",
            Self::Twice => "twice",
            Self::TooMany => "too-many",
        }
    }

    /// The reason named `name`.
    ///
    /// ```
    /// use domain::discovery::NotAdded;
    ///
    /// assert_eq!(NotAdded::named("own"), Some(NotAdded::Own));
    /// assert_eq!(NotAdded::named("mine"), None);
    /// ```
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }
}
