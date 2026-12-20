//! One declared redirect: its source and its destination (specs/015-redirects research R1).

use crate::address::{Address, AddressKey, MAX_REQUEST, Malformed, RequestPath};
use crate::configuration::{BaseAddress, InvalidValue};

/// The most segments a redirect's source may have.
pub const MAX_SOURCE_SEGMENTS: usize = 32;

/// Where a redirect leads.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Destination {
    /// An address below the site's base address.
    Site {
        /// The address.
        address: Address,
        /// Whether it is written with a trailing `/`, as every address of the site's content is;
        /// without one it names something else, such as a media file.
        slash: bool,
    },
    /// An `https://` address elsewhere, normalized.
    Elsewhere(String),
}

/// The error of an address the site cannot have.
fn malformed(error: Malformed) -> InvalidValue {
    InvalidValue::BadRedirect {
        reason: error.to_string(),
    }
}

/// The error of a broken rule of redirects.
fn bad(reason: &str) -> InvalidValue {
    InvalidValue::BadRedirect {
        reason: reason.to_owned(),
    }
}

/// `text` as a path below `base`, which may have no query or fragment, or why it is none.
pub(crate) fn path_on_site(text: &str, base: &BaseAddress) -> Result<RequestPath, String> {
    RequestPath::parse(text, base)
        .map_err(|error| error.to_string())
        .and_then(|path| {
            if text.contains(['?', '#']) {
                Err("must not have a query (`?`) or fragment (`#`)".to_owned())
            } else {
                Ok(path)
            }
        })
}

/// [`path_on_site`], for a redirect.
fn site_path(text: &str, base: &BaseAddress) -> Result<RequestPath, InvalidValue> {
    path_on_site(text, base).map_err(|reason| InvalidValue::BadRedirect { reason })
}

/// `text` as a full address without credentials.
fn full(text: &str) -> Result<url::Url, InvalidValue> {
    if text.len() > MAX_REQUEST {
        return Err(malformed(Malformed::TooLong));
    }
    if text.chars().any(char::is_control) {
        return Err(malformed(Malformed::ControlCharacter));
    }
    url::Url::parse(text)
        .map_err(|_| {
            bad("must be a path on the site that starts with `/`, or an `https://` address")
        })
        .and_then(|address| {
            if address.username().is_empty() && address.password().is_none() {
                Ok(address)
            } else {
                Err(InvalidValue::Credentials)
            }
        })
}

impl Destination {
    /// The address of the site's content at `address`, with a trailing `/`.
    #[must_use]
    pub const fn site(address: Address) -> Self {
        Self::Site {
            address,
            slash: true,
        }
    }

    /// Parses a destination: a path on the site, as a browser would send it; a full address, which
    /// is the site's when it is below `base`; or an `https://` address elsewhere.
    ///
    /// ```
    /// # use domain::configuration::BaseAddress;
    /// # use domain::redirect::Destination;
    /// let base = BaseAddress::parse("https://example.com/blog/")?;
    /// let shop = Destination::parse("/blog/shop/", &base)?;
    /// assert_eq!(shop, Destination::parse("https://example.com/blog/shop/", &base)?);
    /// assert_eq!(shop.written(&base), "https://example.com/blog/shop/");
    /// assert!(Destination::parse("http://other.example/", &base).is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::BadRedirect`] for a malformed address, one with a control character, one
    /// longer than [`MAX_REQUEST`] bytes, and a path outside `base` or with a query or fragment;
    /// [`InvalidValue::Credentials`]; [`InvalidValue::InsecureRedirect`] for `http://`; and
    /// [`InvalidValue::Scheme`] for any other scheme.
    pub fn parse(text: &str, base: &BaseAddress) -> Result<Self, InvalidValue> {
        if text.starts_with('/') {
            return site_path(text, base).map(|path| Self::on_site(&path));
        }
        let address = full(text)?;
        match RequestPath::parse(text, base) {
            Err(Malformed::OutsideBase) => Self::https(address),
            _ => site_path(text, base).map(|path| Self::on_site(&path)),
        }
    }

    /// The destination elsewhere at the full address `text`, whatever the site's base address is.
    ///
    /// # Errors
    ///
    /// As [`Destination::parse`], for an address that is not on the site.
    pub fn elsewhere(text: &str) -> Result<Self, InvalidValue> {
        full(text).and_then(Self::https)
    }

    /// The destination at `address`, which is not on the site.
    fn https(address: url::Url) -> Result<Self, InvalidValue> {
        match address.scheme() {
            "https" => Ok(Self::Elsewhere(address.into())),
            "http" => Err(InvalidValue::InsecureRedirect),
            _ => Err(InvalidValue::Scheme {
                allowed: &["https"],
            }),
        }
    }

    /// The destination `path` names on the site.
    fn on_site(path: &RequestPath) -> Self {
        Self::Site {
            address: path.address(),
            slash: path.ends_in_slash(),
        }
    }

    /// The full address: below `base` for one on the site, percent-encoded.
    #[must_use]
    pub fn written(&self, base: &BaseAddress) -> String {
        match self {
            Self::Site { address, slash } => {
                let mut written = address.written(base);
                if !slash {
                    written.pop();
                }
                written
            }
            Self::Elsewhere(address) => address.clone(),
        }
    }

    /// This destination with the segments `rest` after it, ending in `/` when `slash`.
    fn below(&self, rest: &[String], slash: bool) -> Self {
        if rest.is_empty() {
            return self.clone();
        }
        match self {
            Self::Site { address, .. } => Self::Site {
                address: address.clone().join(rest.iter().cloned()),
                slash,
            },
            Self::Elsewhere(address) => {
                let mut written = address.clone();
                // The home address's written path is `/`, so this is `rest` without its first `/`.
                let path = Address::of(rest.to_vec()).to_string();
                written.push_str(path.trim_start_matches('/'));
                if !slash {
                    written.pop();
                }
                Self::Elsewhere(written)
            }
        }
    }
}

/// A redirect the site configuration declares: from one address, or from it and everything below
/// it, to a destination, for good or for now.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Declared {
    from: Address,
    to: Destination,
    permanent: bool,
    below: bool,
}

impl Declared {
    /// Parses a source: a path on the site, as a browser would send it, or a full address below
    /// `base`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::BadRedirect`] for an address the site cannot have, one with a query or
    /// fragment, the home address, and one of more than [`MAX_SOURCE_SEGMENTS`] segments.
    pub fn source(text: &str, base: &BaseAddress) -> Result<Address, InvalidValue> {
        site_path(text, base).and_then(|path| match path.segments().len() {
            0 => Err(bad(
                "must not be the home address, which cannot be redirected",
            )),
            1..=MAX_SOURCE_SEGMENTS => Ok(path.address()),
            _ => Err(bad("must have at most 32 segments")),
        })
    }

    /// The redirect from `from`, and with `below` from everything below it, to `to`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::BadRedirect`] when `to` is `from`, or, with `below`, when it is an address
    /// below `from`, or one elsewhere that the rest of a path cannot be appended to: one that does
    /// not end in `/`, or has a query or fragment.
    pub fn new(
        from: Address,
        to: Destination,
        permanent: bool,
        below: bool,
    ) -> Result<Self, InvalidValue> {
        let refused = match &to {
            Destination::Site { address, .. } => {
                let (from, to) = (from.key(), address.key());
                if from == to {
                    Some("must not lead to the address it redirects")
                } else if below && to.is_below(&from) {
                    Some("must not lead below the address it redirects, which it covers")
                } else {
                    None
                }
            }
            Destination::Elsewhere(address) => {
                (below && (!address.ends_with('/') || address.contains(['?', '#']))).then_some(
                    "must end in `/` and have no query or fragment, as the rest of the path is \
                 appended to it",
                )
            }
        };
        refused.map_or(
            Ok(Self {
                from,
                to,
                permanent,
                below,
            }),
            |reason| Err(bad(reason)),
        )
    }

    /// The address it leads from.
    #[must_use]
    pub const fn from(&self) -> &Address {
        &self.from
    }

    /// Where it leads from its own address.
    #[must_use]
    pub const fn to(&self) -> &Destination {
        &self.to
    }

    /// Whether it is for good.
    #[must_use]
    pub const fn permanent(&self) -> bool {
        self.permanent
    }

    /// Whether it covers everything below its address too.
    #[must_use]
    pub const fn below(&self) -> bool {
        self.below
    }

    /// Whether it leads from the address with the key `key`.
    #[must_use]
    pub fn covers(&self, key: &AddressKey) -> bool {
        let from = self.from.key();
        from == *key || (self.below && key.is_below(&from))
    }

    /// Where it leads from `address`, which it covers and which is written with a trailing `/`
    /// when `slash`: its destination, with what `address` has below its own appended.
    #[must_use]
    pub fn destination(&self, address: &Address, slash: bool) -> Destination {
        let rest = address
            .segments()
            .get(self.from.segments().len()..)
            .unwrap_or_default();
        self.to.below(rest, slash)
    }
}
