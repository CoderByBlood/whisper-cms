//! Canonical addresses, their written form, and the keys they collide on
//! (specs/014-permalinks-url-resolution research R3).

use std::fmt::{self, Write as _};

use crate::configuration::{BaseAddress, InvalidValue};

/// The most bytes a request address may have; a longer one names nothing.
pub const MAX_REQUEST: usize = 2048;

/// The path at which a server says whether it is healthy, from the top of its host whatever the
/// base address is (specs/018-server-runtime research R8).
pub const HEALTH_ADDRESS: &str = "/_whisper/health";

/// The path at which a server takes notices that something was pushed to its repository, from the top of its host
/// whatever the base address is (specs/039-live-content-updates contracts/http.md).
pub const NOTICE_ADDRESS: &str = "/_whisper/repository/notice";

/// The first segment of the addresses that are the server's own, as keys write it.
pub(super) const SERVER: &str = "_whisper";

/// The canonical address of an item, archive, listing, or numbered page: its segments below the
/// base address, each non-empty, in Unicode composed form, with no `/` and no control character.
/// The home address has no segment.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address(Vec<String>);

impl Address {
    /// The home address: no segment.
    #[must_use]
    pub const fn home() -> Self {
        Self(Vec::new())
    }

    /// Checks an address's segments and puts each in composed form.
    ///
    /// ```
    /// # use domain::address::Address;
    /// let address = Address::new(["2026", "hello-world"])?;
    /// assert_eq!(address.to_string(), "/2026/hello-world/");
    /// assert!(Address::new(["a/b"]).is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`] for an empty segment, [`InvalidValue::ControlCharacter`], and
    /// [`InvalidValue::Malformed`] for a `/` in a segment, or a segment `.` or `..`.
    pub fn new<S: AsRef<str>>(segments: impl IntoIterator<Item = S>) -> Result<Self, InvalidValue> {
        segments
            .into_iter()
            .map(|segment| checked(segment.as_ref()))
            .collect::<Result<_, _>>()
            .map(Self)
    }

    /// An address of segments known to be valid: slugs, term paths, and base segments.
    pub(crate) fn of(segments: Vec<String>) -> Self {
        Self(segments)
    }

    /// Its segments.
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.0
    }

    /// The same address with `more` segments after its own.
    pub(crate) fn join(self, more: impl IntoIterator<Item = String>) -> Self {
        Self(self.0.into_iter().chain(more).collect())
    }

    /// Whether it is `/_whisper/` or below it, where the server's own addresses are, such as
    /// [`HEALTH_ADDRESS`], compared as keys are. No item, archive, or listing has such an address, as
    /// no slug, base, or name starts with `_`; a redirect or base address there is refused.
    #[must_use]
    pub fn is_servers(&self) -> bool {
        self.0.first().is_some_and(|first| fold(first) == SERVER)
    }

    /// The key it collides on: its segments lowercased and composed, joined by `/`.
    #[must_use]
    pub fn key(&self) -> AddressKey {
        AddressKey::of(&self.0)
    }

    /// The full address under `base`: the base address, then each segment percent-encoded,
    /// each followed by `/`.
    ///
    /// ```
    /// # use domain::address::Address;
    /// # use domain::configuration::BaseAddress;
    /// let base = BaseAddress::parse("https://example.com/blog")?;
    /// let address = Address::new(["café"])?;
    /// assert_eq!(address.written(&base), "https://example.com/blog/caf%C3%A9/");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn written(&self, base: &BaseAddress) -> String {
        let mut written = base.as_str().to_owned();
        self.0.iter().for_each(|segment| {
            encode(segment, &mut written);
            written.push('/');
        });
        written
    }
}

impl fmt::Display for Address {
    /// The path below the base address, percent-encoded: `/` for the home address.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut path = String::from("/");
        self.0.iter().for_each(|segment| {
            encode(segment, &mut path);
            path.push('/');
        });
        f.write_str(&path)
    }
}

/// The key two addresses collide on and the index looks addresses up by: the segments lowercased
/// and in composed form, joined by `/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AddressKey(String);

impl AddressKey {
    /// The key of `segments`.
    pub(crate) fn of(segments: &[String]) -> Self {
        Self(
            segments
                .iter()
                .map(|segment| fold(segment))
                .collect::<Vec<_>>()
                .join("/"),
        )
    }

    /// The key that [`Self::as_str`] gave as `stored`. Any other text is the key of no address.
    ///
    /// ```
    /// # use domain::address::{Address, AddressKey};
    /// let key = Address::new(["Docs", "install"])?.key();
    /// assert_eq!(AddressKey::stored(key.as_str()), key);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn stored(stored: &str) -> Self {
        Self(stored.to_owned())
    }

    /// The key, as stored.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the address with this key is below the one with the key `above`, and not it. Every
    /// other address is below the home address.
    ///
    /// ```
    /// # use domain::address::Address;
    /// let key = |segments: &[&str]| Address::new(segments).map(|address| address.key());
    /// assert!(key(&["Docs", "install"])?.is_below(&key(&["docs"])?));
    /// assert!(!key(&["docs-old"])?.is_below(&key(&["docs"])?));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn is_below(&self, above: &Self) -> bool {
        if above.0.is_empty() {
            !self.0.is_empty()
        } else {
            self.0
                .strip_prefix(&above.0)
                .is_some_and(|rest| rest.starts_with('/'))
        }
    }

    /// The key of the first page of a listing, of which this is that of another page: without `page/2`.
    ///
    /// ```
    /// # use domain::address::Address;
    /// let key = |segments: &[&str]| Address::new(segments).map(|address| address.key());
    /// assert_eq!(key(&["news", "page", "2"])?.first_page(), key(&["news"])?);
    /// assert_eq!(key(&["page", "2"])?.first_page(), key(&[])?);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn first_page(&self) -> Self {
        let listing = self.0.rsplitn(3, '/').nth(2);
        Self(listing.unwrap_or_default().to_owned())
    }

    /// The keys of the address and of those above it, the nearest first and the home address left
    /// out, starting with the first of at most `most` segments.
    pub fn up(&self, most: usize) -> impl Iterator<Item = Self> {
        let segments = self.0.split('/').count();
        std::iter::successors(Some(self.0.as_str()), |key| {
            key.rsplit_once('/').map(|(above, _)| above)
        })
        .skip(segments.saturating_sub(most))
        .filter(|key| !key.is_empty())
        .map(|key| Self(key.to_owned()))
    }
}

/// A segment lowercased, then composed.
pub(crate) fn fold(segment: &str) -> String {
    crate::composed::lowercase(segment)
}

/// One segment, checked and composed.
pub(crate) fn checked(segment: &str) -> Result<String, InvalidValue> {
    if segment.is_empty() {
        Err(InvalidValue::Empty)
    } else if segment.chars().any(char::is_control) {
        Err(InvalidValue::ControlCharacter)
    } else if segment.contains('/') || segment == "." || segment == ".." {
        Err(InvalidValue::Malformed {
            reason: "must not hold `/` or be `.` or `..`",
        })
    } else {
        Ok(crate::composed::composed(segment))
    }
}

/// Appends `segment` percent-encoded: every byte outside `A-Z a-z 0-9 - . _ ~` as `%XX`.
pub(crate) fn encode(segment: &str, out: &mut String) {
    segment.bytes().for_each(|byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    });
}
