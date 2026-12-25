//! How a site's feeds are made: the `[feeds]` table without the address
//! (specs/031-feeds data-model.md).

use super::InvalidValue;

/// How many entries a feed has at most: 1–100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FeedEntries(u8);

impl FeedEntries {
    /// The most entries a feed may have.
    pub const MAX: u8 = 100;

    /// Checks a number of entries.
    ///
    /// ```
    /// use domain::configuration::FeedEntries;
    ///
    /// assert_eq!(FeedEntries::new(20)?.get(), 20);
    /// assert!(FeedEntries::new(0).is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::OutOfRange`] outside 1–100.
    pub fn new(value: u64) -> Result<Self, InvalidValue> {
        u8::try_from(value)
            .ok()
            .filter(|value| (1..=Self::MAX).contains(value))
            .map(Self)
            .ok_or(InvalidValue::OutOfRange {
                min: 1,
                max: u64::from(Self::MAX),
            })
    }

    /// The number.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Default for FeedEntries {
    /// Ten, as on WordPress.
    fn default() -> Self {
        Self(10)
    }
}

/// What a feed has of each item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeedText {
    /// The whole text, and a summary.
    #[default]
    Full,
    /// A summary only.
    Summary,
}

impl FeedText {
    /// Its name in `site.toml`: `full` or `summary`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Summary => "summary",
        }
    }

    /// What [`Self::as_str`] writes as `name`.
    ///
    /// ```
    /// use domain::configuration::FeedText;
    ///
    /// assert_eq!(FeedText::parse("summary"), Ok(FeedText::Summary));
    /// assert!(FeedText::parse("some").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for any other word.
    pub fn parse(name: &str) -> Result<Self, InvalidValue> {
        [Self::Full, Self::Summary]
            .into_iter()
            .find(|text| text.as_str() == name)
            .ok_or(InvalidValue::Malformed {
                reason: "must be `full`, for the whole text, or `summary`",
            })
    }
}

/// How the feeds of a site are made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FeedSettings {
    /// How many entries each has at most.
    pub entries: FeedEntries,
    /// What each has of an item.
    pub text: FeedText,
}
