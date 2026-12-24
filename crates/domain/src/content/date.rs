//! Dates, as written and as the instants they mean (research R5).

use std::fmt;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::{AmbiguousOffset, Offset};

use crate::configuration::{InvalidValue, TimeZoneName};

/// A date as somebody wrote it, in one of TOML's date-time forms: a day (`2026-12-17`), a local
/// date and time (`2026-12-17T09:30:00`), or a date and time with an offset
/// (`2026-12-17T09:30:00+01:00` or `…Z`). A time without a day is refused. Seconds may be left
/// out, and fractions of a second beyond nanoseconds are cut. Files hold dates in UTC only
/// ([`ContentDate::parse`]); the other forms are for moments that somebody asks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WrittenDate(Form);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Form {
    Day(Date),
    Local(DateTime),
    Exact(DateTime, Offset),
}

impl WrittenDate {
    /// Reads a date.
    ///
    /// ```
    /// # use domain::content::WrittenDate;
    /// let date = WrittenDate::parse("2026-12-17 09:30").map(|d| d.to_string());
    /// assert_eq!(date.as_deref(), Ok("2026-12-17T09:30:00"));
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Date`] for any other text.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        form(text).map(Self).ok_or(InvalidValue::Date)
    }
}

/// The form of `text`, if it is one.
fn form(text: &str) -> Option<Form> {
    let day = day(text.get(..10)?)?;
    // The day is ten ASCII characters, so the rest starts on a character boundary.
    let rest = text.get(10..).unwrap_or_default();
    if rest.is_empty() {
        return Some(Form::Day(day));
    }
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let (time_text, offset_text) = rest.find(['Z', 'z', '+', '-']).map_or((rest, None), |at| {
        (rest.get(..at).unwrap_or_default(), rest.get(at..))
    });
    let local = day.to_datetime(time(time_text)?);
    match offset_text {
        None => Some(Form::Local(local)),
        Some(text) => offset(text).map(|offset| Form::Exact(local, offset)),
    }
}

/// The number `text`, if it is exactly `width` ASCII digits.
fn number<T: std::str::FromStr>(text: &str, width: usize) -> Option<T> {
    (text.len() == width && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// `YYYY-MM-DD`.
fn day(text: &str) -> Option<Date> {
    let [year, month, day] = <[&str; 3]>::try_from(text.split('-').collect::<Vec<_>>()).ok()?;
    Date::new(number(year, 4)?, number(month, 2)?, number(day, 2)?).ok()
}

/// `HH:MM`, `HH:MM:SS`, or `HH:MM:SS.fraction`.
fn time(text: &str) -> Option<Time> {
    let (hour, rest) = text.split_once(':')?;
    let (minute, seconds) = rest.split_once(':').unwrap_or((rest, "00"));
    let (second, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
    let nanos =
        (!fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit())).then(|| {
            let kept: String = fraction.chars().take(9).collect();
            format!("{kept:0<9}").parse().unwrap_or_default()
        })?;
    Time::new(
        number(hour, 2)?,
        number(minute, 2)?,
        number(second, 2)?,
        nanos,
    )
    .ok()
}

/// `Z`, `z`, or `±HH:MM` with hours to 23 and minutes to 59.
fn offset(text: &str) -> Option<Offset> {
    if text == "Z" || text == "z" {
        return Some(Offset::UTC);
    }
    let sign = if text.starts_with('-') { -1 } else { 1 };
    // The offset starts with an ASCII sign, so the rest starts on a character boundary.
    let (hours, minutes) = text.get(1..).unwrap_or_default().split_once(':')?;
    let (h, m): (i32, i32) = (number(hours, 2)?, number(minutes, 2)?);
    (h < 24 && m < 60)
        .then(|| Offset::from_seconds(sign * (h * 3600 + m * 60)).ok())
        .flatten()
}

impl fmt::Display for WrittenDate {
    /// The date in TOML's form: `2026-12-17`, `2026-12-17T09:30:00`, or with `Z` or `±HH:MM`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Form::Day(day) => write!(f, "{day}"),
            Form::Local(local) => write!(f, "{local}"),
            Form::Exact(local, offset) if offset == Offset::UTC => write!(f, "{local}Z"),
            Form::Exact(local, offset) => {
                let seconds = offset.seconds();
                let sign = if seconds < 0 { '-' } else { '+' };
                let minutes = seconds.abs() / 60;
                write!(f, "{local}{sign}{:02}:{:02}", minutes / 60, minutes % 60)
            }
        }
    }
}

/// A date of an item: an instant, always written in UTC. The site's time zone says how it is
/// shown, never what it is.
///
/// ```
/// # use domain::configuration::{InvalidValue, TimeZoneName};
/// # use domain::content::{ContentDate, WrittenDate};
/// let zone = TimeZoneName::parse("Europe/Paris")?;
/// let date = ContentDate::new(WrittenDate::parse("2026-12-17T09:30:00")?, &zone)?;
/// assert_eq!(date.to_string(), "2026-12-17T08:30:00Z");
/// assert_eq!(ContentDate::parse(&date.to_string()), Ok(date));
/// # Ok::<(), InvalidValue>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentDate(Timestamp);

impl ContentDate {
    /// Reads a date as files and the index hold it: in UTC.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::NotUtc`] for a date in another form, and [`InvalidValue::Date`] for any
    /// other text and for an instant outside the supported range.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        match WrittenDate::parse(text)?.0 {
            Form::Exact(local, Offset::UTC) => Offset::UTC
                .to_timestamp(local)
                .map(Self)
                .or(Err(InvalidValue::Date)),
            _ => Err(InvalidValue::NotUtc),
        }
    }

    /// The date `written`, in any form, means in `zone`. A day means its first instant.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::NoSuchLocalTime`] for a local time that `zone` skips,
    /// [`InvalidValue::AmbiguousLocalTime`] for one it repeats, and [`InvalidValue::Date`] for an
    /// instant outside the supported range.
    pub fn new(written: WrittenDate, zone: &TimeZoneName) -> Result<Self, InvalidValue> {
        let zone = zone.zone();
        match written.0 {
            Form::Day(day) => day
                .to_zoned_datetime(zone)
                .and_then(|start| start.start_of_day())
                .map(|start| start.timestamp())
                .or(Err(InvalidValue::Date)),
            Form::Local(local) => match zone.to_ambiguous_timestamp(local).offset() {
                AmbiguousOffset::Unambiguous { offset } => {
                    offset.to_timestamp(local).or(Err(InvalidValue::Date))
                }
                AmbiguousOffset::Gap { .. } => Err(InvalidValue::NoSuchLocalTime),
                AmbiguousOffset::Fold { .. } => Err(InvalidValue::AmbiguousLocalTime),
            },
            Form::Exact(local, offset) => offset.to_timestamp(local).or(Err(InvalidValue::Date)),
        }
        .map(Self)
    }

    /// The instant.
    #[must_use]
    pub const fn instant(&self) -> Timestamp {
        self.0
    }
}

impl fmt::Display for ContentDate {
    /// The date in UTC, such as `2026-12-17T08:30:00Z`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// An item's dates: when it was published, and when it was last updated, which needs a
/// publication date and is not before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Dates {
    date: Option<ContentDate>,
    updated: Option<ContentDate>,
}

impl Dates {
    /// Checks the dates.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::UpdatedWithoutDate`] or [`InvalidValue::UpdatedBeforeDate`].
    pub fn new(
        date: Option<ContentDate>,
        updated: Option<ContentDate>,
    ) -> Result<Self, InvalidValue> {
        match (date, updated) {
            (None, Some(_)) => Err(InvalidValue::UpdatedWithoutDate),
            (Some(date), Some(updated)) if updated < date => Err(InvalidValue::UpdatedBeforeDate),
            _ => Ok(Self { date, updated }),
        }
    }

    /// The publication date.
    #[must_use]
    pub const fn date(&self) -> Option<&ContentDate> {
        self.date.as_ref()
    }

    /// When it was last updated.
    #[must_use]
    pub const fn updated(&self) -> Option<&ContentDate> {
        self.updated.as_ref()
    }
}
