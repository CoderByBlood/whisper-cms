//! Request addresses: decoded, checked, and compared with canonical ones
//! (specs/014-permalinks-url-resolution research R5).

use super::path::{MAX_REQUEST, checked, fold};
use super::{Address, AddressKey, PageNumber, Segment};
use crate::configuration::{BaseAddress, InvalidValue};
use crate::feed::FeedFormat;

/// Why a request names nothing before any lookup (FR-010).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum Malformed {
    /// Not below the base address.
    #[error("is not below the site's base address")]
    OutsideBase,
    /// Longer than [`super::MAX_REQUEST`] bytes.
    #[error("is longer than 2,048 bytes")]
    TooLong,
    /// A `%` not followed by two hexadecimal digits, or bytes that are not UTF-8.
    #[error("has invalid percent-encoding or is not UTF-8")]
    BadEncoding,
    /// An encoded `/` (`%2F`).
    #[error("has an encoded `/`")]
    EncodedSlash,
    /// A control character.
    #[error("has a control character")]
    ControlCharacter,
    /// An empty segment, as in `//`.
    #[error("has an empty segment")]
    EmptySegment,
    /// A segment `.` or `..`.
    #[error("has a `.` or `..` segment")]
    DotSegment,
}

/// A request's path below the base address, decoded and composed, and whether it was written as
/// its canonical form would be.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RequestPath {
    segments: Vec<String>,
    canonical: bool,
    slash: bool,
}

impl RequestPath {
    /// Parses `request`, a path such as `/2026/hello/` or a full address under `base`. A query
    /// and fragment are dropped. The path must be below the base address's path, compared as
    /// keys are; it is canonical when it is written exactly as [`Address::written`] would write
    /// its segments, with the base's path as the base writes it.
    ///
    /// ```
    /// # use domain::address::RequestPath;
    /// # use domain::configuration::BaseAddress;
    /// let base = BaseAddress::parse("https://example.com/")?;
    /// let request = RequestPath::parse("/2026/Hello?x=1", &base).map_err(|_| domain::configuration::InvalidValue::Empty)?;
    /// assert_eq!(request.segments(), ["2026", "Hello"]);
    /// assert!(!request.is_canonical());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`Malformed`] case, checked in the order its variants are listed after
    /// [`Malformed::TooLong`], which is checked before anything is decoded.
    pub fn parse(request: &str, base: &BaseAddress) -> Result<Self, Malformed> {
        if request.len() > MAX_REQUEST {
            return Err(Malformed::TooLong);
        }
        let without_fragment = request.split('#').next().unwrap_or_default();
        let path = without_fragment.split('?').next().unwrap_or_default();
        let path = below_origin(path, base)?;
        let written: Vec<&str> = split(path)?;
        let decoded = written
            .iter()
            .map(|segment| decode(segment))
            .collect::<Result<Vec<_>, _>>()?;
        let below = below(&decoded, &base_path(base))
            .ok_or(Malformed::OutsideBase)?
            .to_vec();
        let written = Address::of(below.clone()).to_string();
        let canonical = path == format!("{}{}", base.path(), written.get(1..).unwrap_or_default());
        Ok(Self {
            segments: below,
            canonical,
            slash: path.ends_with('/'),
        })
    }

    /// The request for `address`, written as [`Address::written`] writes it, but for the trailing
    /// `/` when not `slash`.
    #[must_use]
    pub fn of(address: &Address, slash: bool) -> Self {
        Self {
            segments: address.segments().to_vec(),
            canonical: slash,
            slash,
        }
    }

    /// Its segments below the base address, decoded and composed.
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    /// Whether it was written exactly as its canonical form, segments included.
    #[must_use]
    pub const fn is_canonical(&self) -> bool {
        self.canonical
    }

    /// The address it names, its segments as the request has them, decoded and composed.
    #[must_use]
    pub fn address(&self) -> Address {
        Address::of(self.segments.clone())
    }

    /// Whether it was written with a trailing `/`.
    #[must_use]
    pub const fn ends_in_slash(&self) -> bool {
        self.slash
    }

    /// The key it is looked up by.
    #[must_use]
    pub fn key(&self) -> AddressKey {
        AddressKey::of(&self.segments)
    }

    /// Splits off a trailing `<page_base>/<n>/`, with `n` a [`PageNumber`]; the request is left
    /// whole when it has none. The base is compared as keys are; [`Self::is_written_as`] tells a
    /// page base written in another case from the canonical one.
    #[must_use]
    pub fn split_page(self, page_base: &Segment) -> (Self, Option<PageNumber>) {
        let split = match self.segments.as_slice() {
            [rest @ .., base, number] if fold(base) == page_base.as_str() => {
                PageNumber::parse(number).map(|page| (rest.to_vec(), page))
            }
            _ => None,
        };
        match split {
            Some((rest, page)) => (
                Self {
                    segments: rest,
                    canonical: self.canonical,
                    slash: self.slash,
                },
                Some(page),
            ),
            None => (self, None),
        }
    }

    /// Splits off the ending of a feed, with `base` the segment of feeds: `<base>/` for RSS and
    /// `<base>/atom/` for Atom, or `<base>/rss2/`, `<base>/rss/`, or `<base>/rdf/`, by which other
    /// systems name an RSS feed. Gives the request for the page before it, the format, and whether the
    /// ending is written as the site writes it; `None` when the request does not end like a feed
    /// (specs/031-feeds research R1).
    ///
    /// ```
    /// # use domain::address::{RequestPath, Segment};
    /// # use domain::configuration::{BaseAddress, InvalidValue};
    /// # use domain::feed::FeedFormat;
    /// let (site, base) = (BaseAddress::parse("https://example.com/")?, Segment::new("feed")?);
    /// let request = RequestPath::parse("/tag/rust/feed/atom/", &site).map_err(|_| InvalidValue::Empty)?;
    /// let (page, format, canonical) = request.split_feed(&base).ok_or(InvalidValue::Empty)?;
    /// assert_eq!(page.segments(), ["tag", "rust"]);
    /// assert_eq!((format, canonical), (FeedFormat::Atom, true));
    /// # Ok::<(), InvalidValue>(())
    /// ```
    #[must_use]
    pub fn split_feed(&self, base: &Segment) -> Option<(Self, FeedFormat, bool)> {
        let named = match self.segments.as_slice() {
            [rest @ .., word, last] => named(last).map(|format| (rest, word, format)),
            _ => None,
        };
        let plain = self.segments.split_last();
        let plain = plain.map(|(word, rest)| (rest, word, (FeedFormat::Rss, true)));
        let (rest, word, (format, usual)) = [named, plain]
            .into_iter()
            .flatten()
            .find(|(_, word, _)| fold(word) == base.as_str())?;
        let page = Self {
            segments: rest.to_vec(),
            canonical: self.canonical,
            slash: self.slash,
        };
        Some((page, format, usual && word == base.as_str()))
    }

    /// Whether it names `address` written exactly as `address` is.
    #[must_use]
    pub fn is_written_as(&self, address: &Address) -> bool {
        self.canonical && self.segments == address.segments()
    }
}

impl Address {
    /// The same address from the top of its host: the path of `base`, then its own segments.
    ///
    /// ```
    /// # use domain::address::Address;
    /// # use domain::configuration::BaseAddress;
    /// let blog = BaseAddress::parse("https://example.com/blog/")?;
    /// let hello = Address::new(["hello"])?;
    /// assert_eq!(hello.on_host(&blog), Address::new(["blog", "hello"])?);
    /// assert_eq!(hello.on_host(&blog).below(&blog), Some(hello));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn on_host(&self, base: &BaseAddress) -> Self {
        Self::of(base_path(base)).join(self.segments().iter().cloned())
    }

    /// What this address, from the top of its host, is below `base`, whose path is compared as keys
    /// are; `None` when it is outside it.
    #[must_use]
    pub fn below(&self, base: &BaseAddress) -> Option<Self> {
        below(self.segments(), &base_path(base)).map(|rest| Self::of(rest.to_vec()))
    }
}

/// The format of a feed that `last` names after the segment of feeds, and whether this is how the
/// site writes it.
fn named(last: &str) -> Option<(FeedFormat, bool)> {
    let name = fold(last);
    FeedFormat::named(&name).map(|(format, usual)| (format, usual && name == last))
}

/// What `segments` have after those of `base`, compared as keys are; `None` when they do not start
/// with them.
fn below<'a>(segments: &'a [String], base: &[String]) -> Option<&'a [String]> {
    segments.get(base.len()..).filter(|_| {
        segments
            .iter()
            .zip(base)
            .all(|(given, base)| fold(given) == fold(base))
    })
}

/// The path of a request: `request` itself when it starts with `/`, or what follows the base
/// address's origin in a full address, its scheme and host compared without case.
fn below_origin<'a>(request: &'a str, base: &BaseAddress) -> Result<&'a str, Malformed> {
    if request.starts_with('/') {
        return Ok(request);
    }
    let origin = base.as_str().strip_suffix(base.path()).unwrap_or_default();
    request
        .get(..origin.len())
        .filter(|given| given.eq_ignore_ascii_case(origin))
        .and_then(|_| request.get(origin.len()..))
        .filter(|path| path.starts_with('/'))
        .ok_or(Malformed::OutsideBase)
}

/// The written segments of `path`, which starts with `/`: none for `/`. A path without a trailing
/// `/` has the same segments as with one.
pub(super) fn split(path: &str) -> Result<Vec<&str>, Malformed> {
    let inner = path.get(1..).unwrap_or_default();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    let segments: Vec<&str> = inner.split('/').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        Err(Malformed::EmptySegment)
    } else {
        Ok(segments)
    }
}

/// One written segment, percent-decoded, checked, and composed.
pub(super) fn decode(written: &str) -> Result<String, Malformed> {
    let text = unescape(written)?;
    checked(&text).map_err(|error| match error {
        InvalidValue::ControlCharacter => Malformed::ControlCharacter,
        _ => Malformed::DotSegment,
    })
}

/// One written segment with its percent-encoding undone, which may not hide a `/`.
pub(crate) fn unescape(written: &str) -> Result<String, Malformed> {
    let mut bytes = Vec::with_capacity(written.len());
    let mut rest = written.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        if byte == b'%' {
            let value = after
                .get(..2)
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                .ok_or(Malformed::BadEncoding)?;
            if value == b'/' {
                return Err(Malformed::EncodedSlash);
            }
            bytes.push(value);
            rest = after.get(2..).unwrap_or_default();
        } else {
            bytes.push(byte);
            rest = after;
        }
    }
    String::from_utf8(bytes).map_err(|_| Malformed::BadEncoding)
}

/// The base address's path segments, decoded.
fn base_path(base: &BaseAddress) -> Vec<String> {
    split(base.path())
        .unwrap_or_default()
        .iter()
        .filter_map(|segment| decode(segment).ok())
        .collect()
}
