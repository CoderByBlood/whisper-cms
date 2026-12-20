//! Which other websites may read the site's answers (specs/019-ingress-controller research R8).

use std::collections::{BTreeMap, BTreeSet};

use crate::address::{Address, AddressKey};
use crate::configuration::{BaseAddress, InvalidValue};
use crate::redirect::{MAX_SOURCE_SEGMENTS, path_on_site};

/// The most rules a site may have.
pub const MAX_CORS_RULES: usize = 100;

/// The most origins one rule may name.
pub const MAX_ORIGINS: usize = 100;

/// Another website: its scheme, host, and port, written as browsers send them.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Origin(String);

impl Origin {
    /// Reads an origin and puts it in the form browsers send.
    ///
    /// ```
    /// # use domain::ingress::Origin;
    /// let origin = Origin::parse("https://App.Example.com:443/")?;
    /// assert_eq!(origin.as_str(), "https://app.example.com");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Scheme`] for another scheme than `http` and `https`,
    /// [`InvalidValue::Credentials`], and [`InvalidValue::Malformed`] for anything else that is not
    /// an origin, such as an address with a path or a host with a `*`.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        let address = url::Url::parse(value).map_err(|_| InvalidValue::Malformed {
            reason: "must be an origin such as `https://app.example.com`",
        })?;
        if !matches!(address.scheme(), "http" | "https") {
            Err(InvalidValue::Scheme {
                allowed: &["http", "https"],
            })
        } else if !address.username().is_empty() || address.password().is_some() {
            Err(InvalidValue::Credentials)
        } else if address.path() != "/" || address.query().is_some() || address.fragment().is_some()
        {
            Err(InvalidValue::Malformed {
                reason: "must have no path, query, or fragment after the host",
            })
        } else if address.host_str().is_some_and(|host| host.contains('*')) {
            Err(InvalidValue::Malformed {
                reason: "must name one host; `*` stands only for every origin, by itself",
            })
        } else {
            Ok(Self(address.origin().ascii_serialization()))
        }
    }

    /// The origin, as browsers send it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why a list of rules, or of the origins of one, is refused. Entries are named by their place in
/// the list, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum CorsError {
    /// More than [`MAX_CORS_RULES`] rules, or more than [`MAX_ORIGINS`] origins.
    #[error("must have at most 100 entries")]
    TooMany,
    /// A rule without an origin.
    #[error("must name at least one origin")]
    NoOrigin,
    /// The same path, or origin, twice.
    #[error("is the same as another")]
    Duplicate {
        /// The earlier one.
        first: usize,
        /// The later one.
        second: usize,
    },
}

/// The places of `keys` by key, or every key that repeats another.
fn distinct<K: Ord>(keys: impl Iterator<Item = K>) -> Result<BTreeMap<K, usize>, Vec<CorsError>> {
    let mut places = BTreeMap::new();
    let repeated: Vec<CorsError> = keys
        .enumerate()
        .filter_map(|(second, key)| {
            let first = *places.entry(key).or_insert(second);
            (first != second).then_some(CorsError::Duplicate { first, second })
        })
        .collect();
    if repeated.is_empty() {
        Ok(places)
    } else {
        Err(repeated)
    }
}

/// Whom a rule permits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Permitted {
    Everyone,
    Named(BTreeSet<Origin>),
}

/// Whether a rule permits a request's origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Permission {
    /// Every origin is permitted.
    Everyone,
    /// The request's own is, and others may not be.
    This,
    /// It is not, or the request has none, and others may be.
    No,
}

/// Which other websites may read the answers at one address and everything below it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CorsRule {
    path: Address,
    permitted: Permitted,
}

impl CorsRule {
    /// Reads the path of a rule on a site at `base`: an address on the site, the home address
    /// included.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::BadPath`] for an address the site cannot have, one with a query or
    /// fragment, and one of more than [`MAX_SOURCE_SEGMENTS`] segments: the rules of a redirect's
    /// source.
    pub fn parse_path(text: &str, base: &BaseAddress) -> Result<Address, InvalidValue> {
        path_on_site(text, base)
            .and_then(|path| {
                if path.segments().len() > MAX_SOURCE_SEGMENTS {
                    Err(format!("must have at most {MAX_SOURCE_SEGMENTS} segments"))
                } else {
                    Ok(path.address())
                }
            })
            .map_err(|reason| InvalidValue::BadPath { reason })
    }

    /// Permits every origin at `path` and below.
    #[must_use]
    pub const fn everyone(path: Address) -> Self {
        Self {
            path,
            permitted: Permitted::Everyone,
        }
    }

    /// Permits `origins` at `path` and below.
    ///
    /// # Errors
    ///
    /// [`CorsError::NoOrigin`], [`CorsError::TooMany`], or every [`CorsError::Duplicate`].
    pub fn named(path: Address, origins: Vec<Origin>) -> Result<Self, Vec<CorsError>> {
        match origins.len() {
            0 => Err(vec![CorsError::NoOrigin]),
            1..=MAX_ORIGINS => distinct(origins.into_iter()).map(|origins| Self {
                path,
                permitted: Permitted::Named(origins.into_keys().collect()),
            }),
            _ => Err(vec![CorsError::TooMany]),
        }
    }

    /// The address it applies at and below.
    #[must_use]
    pub const fn path(&self) -> &Address {
        &self.path
    }

    /// The origins it names, in order; `None` when it permits every one.
    #[must_use]
    pub fn origins(&self) -> Option<impl Iterator<Item = &Origin>> {
        match &self.permitted {
            Permitted::Everyone => None,
            Permitted::Named(named) => Some(named.iter()),
        }
    }

    /// Whether it permits a request with the `Origin` `origin`, compared as it is, since browsers
    /// send the form [`Origin`] keeps.
    #[must_use]
    pub fn permits(&self, origin: Option<&str>) -> Permission {
        match &self.permitted {
            Permitted::Everyone => Permission::Everyone,
            Permitted::Named(named)
                if origin.is_some_and(|origin| named.iter().any(|one| one.as_str() == origin)) =>
            {
                Permission::This
            }
            Permitted::Named(_) => Permission::No,
        }
    }

    /// Whom it permits, as a line of a fingerprint.
    fn line(&self) -> String {
        self.origins().map_or_else(
            || "*".to_owned(),
            |named| named.map(Origin::as_str).collect::<Vec<_>>().join(" "),
        )
    }
}

/// A site's rules, each with a path of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CorsRules(BTreeMap<AddressKey, CorsRule>);

impl CorsRules {
    /// Checks a site's rules together.
    ///
    /// # Errors
    ///
    /// [`CorsError::TooMany`], or every [`CorsError::Duplicate`] path, compared as addresses are.
    pub fn new(rules: Vec<CorsRule>) -> Result<Self, Vec<CorsError>> {
        if rules.len() > MAX_CORS_RULES {
            return Err(vec![CorsError::TooMany]);
        }
        distinct(rules.iter().map(|rule| rule.path.key())).map(|_| {
            Self(
                rules
                    .into_iter()
                    .map(|rule| (rule.path.key(), rule))
                    .collect(),
            )
        })
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The rules, in the order of their paths.
    pub fn iter(&self) -> impl Iterator<Item = &CorsRule> {
        self.0.values()
    }

    /// The rule that applies at `address`: the one with the longest path that is `address` or above
    /// it.
    #[must_use]
    pub fn of(&self, address: &Address) -> Option<&CorsRule> {
        address
            .key()
            .up(MAX_SOURCE_SEGMENTS)
            .chain([Address::home().key()])
            .find_map(|key| self.0.get(&key))
    }

    /// Each rule, as a line of a fingerprint.
    pub(crate) fn lines(&self) -> impl Iterator<Item = (String, String)> {
        self.iter()
            .map(|rule| (format!("cors.{}", rule.path), rule.line()))
    }
}
