//! What an address names, and the answer to a request (specs/014-permalinks-url-resolution
//! data-model.md).

use jiff::Timestamp;
use jiff::civil::Date;

use super::Address;
use crate::configuration::{InvalidValue, TimeZoneName};
use crate::content::{ContentId, ContentKind, TermId};
use crate::discovery::DiscoveryFile;
use crate::feed::Feed;
use crate::policy::IdentityName;
use crate::redirect::{Destination, RedirectReason};

/// The period of a date archive: a year, a month of it, or a day of that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArchiveDate {
    year: i16,
    month: Option<i8>,
    day: Option<i8>,
}

impl ArchiveDate {
    /// The period `year`, or its `month`, or that month's `day`.
    ///
    /// ```
    /// # use domain::address::ArchiveDate;
    /// assert!(ArchiveDate::new(2026, Some(2), Some(28)).is_ok());
    /// assert!(ArchiveDate::new(2026, Some(2), Some(30)).is_err());
    /// assert!(ArchiveDate::new(2026, None, Some(1)).is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Date`] when it is not a date of the calendar, a year outside 0–9999, or a
    /// day without a month.
    pub fn new(year: i16, month: Option<i8>, day: Option<i8>) -> Result<Self, InvalidValue> {
        let valid = (0..=9999).contains(&year)
            && !(month.is_none() && day.is_some())
            && Date::new(year, month.unwrap_or(1), day.unwrap_or(1)).is_ok();
        if valid {
            Ok(Self { year, month, day })
        } else {
            Err(InvalidValue::Date)
        }
    }

    /// The year.
    #[must_use]
    pub const fn year(&self) -> i16 {
        self.year
    }

    /// The month, if the period is a month or a day.
    #[must_use]
    pub const fn month(&self) -> Option<i8> {
        self.month
    }

    /// The day, if the period is a day.
    #[must_use]
    pub const fn day(&self) -> Option<i8> {
        self.day
    }

    /// The instants the period covers in `zone`: from its first instant, up to but not including
    /// the first instant of the next period, or the last instant there is after year 9999.
    #[must_use]
    pub fn range(&self, zone: &TimeZoneName) -> (Timestamp, Timestamp) {
        let zone = zone.zone();
        let first = Date::new(self.year, self.month.unwrap_or(1), self.day.unwrap_or(1))
            .unwrap_or_default();
        let next = match (self.month, self.day) {
            (Some(_), Some(_)) => first.tomorrow(),
            (Some(_), None) => first.checked_add(jiff::Span::new().months(1)),
            (None, _) => first.checked_add(jiff::Span::new().years(1)),
        };
        let start = |date: Date| {
            date.to_zoned_datetime(zone.clone())
                .and_then(|zoned| zoned.start_of_day())
                .map_or(Timestamp::MAX, |start| start.timestamp())
        };
        (start(first), next.map_or(Timestamp::MAX, start))
    }
}

/// What an address names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    /// An item.
    Item(ContentId),
    /// A term's archive.
    Term(TermId),
    /// The listing of a kind: the posts at the home address, a type's at `/<base>/`.
    Listing(ContentKind),
    /// The items of a dated kind dated in a period.
    Date {
        /// The kind.
        kind: ContentKind,
        /// The period.
        date: ArchiveDate,
    },
    /// The posts of an author.
    Author {
        /// The kind: posts.
        kind: ContentKind,
        /// The author's name.
        name: IdentityName,
    },
    /// The search page (specs/030-site-search). What was searched for is in the query of the
    /// request.
    Search,
    /// A feed (specs/031-feeds). It has the visibility of the page that it belongs to.
    Feed(Feed),
}

/// A page number of a listing or archive: 1–999,999.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageNumber(u32);

impl Default for PageNumber {
    /// The first page.
    fn default() -> Self {
        Self::FIRST
    }
}

impl PageNumber {
    /// The first page.
    pub const FIRST: Self = Self(1);

    /// The last page number there may be.
    pub const MAX: u32 = 999_999;

    /// A page number written in decimal without leading zeros, from 1 to [`PageNumber::MAX`].
    ///
    /// ```
    /// # use domain::address::PageNumber;
    /// assert_eq!(PageNumber::parse("2").map(|p| p.get()), Some(2));
    /// assert_eq!(PageNumber::parse("02"), None);
    /// assert_eq!(PageNumber::parse("0"), None);
    /// ```
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(text)
            .filter(|text| {
                !text.is_empty()
                    && text.len() <= 6
                    && !text.starts_with('0')
                    && text.bytes().all(|b| b.is_ascii_digit())
            })
            .and_then(|text| text.parse().ok())
            .map(Self)
    }

    /// The number.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// The position of the page's first item when each page holds `per_page` items.
    #[must_use]
    pub fn offset(self, per_page: u8) -> u64 {
        u64::from(self.0.saturating_sub(1)) * u64::from(per_page)
    }
}

/// A target and a page of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Paged {
    /// What is named.
    pub target: Target,
    /// The page: [`PageNumber::FIRST`] for an item.
    pub page: PageNumber,
}

/// The answer for a request (FR-006).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// The request names `target`, written canonically as `address`.
    Found {
        /// What it names.
        target: Paged,
        /// Its canonical address.
        address: Address,
    },
    /// A caller redirects to another address.
    Redirect {
        /// Where to.
        to: Destination,
        /// What is there; `None` when `to` names nothing the site knows.
        target: Option<Paged>,
        /// Whether it is for good.
        permanent: bool,
        /// Why.
        reason: RedirectReason,
    },
    /// The request names a file for crawlers or browsers, or leads to one
    /// (specs/038-sitemaps-discovery research R15).
    File(DiscoveryFile),
    /// The request names nothing visitors see.
    NotFound,
}

impl Resolution {
    /// The answer for a request that names `target`, but is written otherwise than its canonical
    /// `address`.
    #[must_use]
    pub const fn canonical(target: Paged, address: Address) -> Self {
        Self::Redirect {
            to: Destination::site(address),
            target: Some(target),
            permanent: true,
            reason: RedirectReason::Canonical,
        }
    }
}

/// Why an item's address is reserved: it has the shape of an archive or a numbered page, or lies
/// under an archive base (research R7).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Reserved {
    /// The shape of a date archive.
    DateArchive,
    /// The author base, or below it.
    AuthorBase,
    /// The shape of a numbered page.
    NumberedPage,
    /// A taxonomy's archive base, or below it.
    TaxonomyBase {
        /// The setting that gives the base, such as `permalinks.category_base`.
        setting: String,
    },
    /// The address of the search page, or below it.
    SearchBase,
    /// The address of a feed of the posts or of a type (specs/031-feeds research R3).
    Feed,
    /// Below `/media/`, where the files of the site's `media/` folder are
    /// (specs/016-content-rendering research R6).
    Media,
}
