//! The names of endpoints, and of the headers that they use (contracts/configuration.md).

use std::fmt;

use crate::configuration::InvalidValue;
use crate::plugin_event::name::{checked, plain};

/// The name of an endpoint within its plugin, such as `order-paid`: lower-case letters, digits, and
/// `-`, beginning with a letter and not ending with `-`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EndpointName(String);

/// Reads a name of 1 to `max` bytes as an endpoint has it.
pub(crate) fn hyphened(text: &str, max: usize) -> Result<String, InvalidValue> {
    let right = |text: &str| plain(text, b'-') && !text.ends_with('-');
    let reason = "must be a name such as `order-paid`: lower-case letters, digits, and `-`, beginning \
                  with a letter and not ending with `-`";
    checked(text, max, right, reason)
}

impl EndpointName {
    /// The most bytes of a name.
    pub const MAX: usize = 32;

    /// Checks a name.
    ///
    /// ```
    /// use domain::endpoint::EndpointName;
    ///
    /// assert!(EndpointName::new("order-paid").is_ok());
    /// assert!(EndpointName::new("Order paid").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] and [`InvalidValue::Malformed`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        hyphened(text, Self::MAX).map(Self)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EndpointName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The name of a header of a request, in lower case.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeaderName(String);

impl HeaderName {
    /// The most bytes of a name.
    pub const MAX: usize = 100;

    /// Checks a name, which may be in any case.
    ///
    /// ```
    /// use domain::endpoint::HeaderName;
    ///
    /// assert_eq!(HeaderName::new("X-Gitlab-Token")?.as_str(), "x-gitlab-token");
    /// assert!(HeaderName::new("X Gitlab").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] and [`InvalidValue::Malformed`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        let right = |text: &str| {
            let good = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
            !text.is_empty() && text.bytes().all(good)
        };
        let reason = "must be the name of a header, such as `X-Gitlab-Token`";
        checked(text, Self::MAX, right, reason).map(|name| Self(name.to_ascii_lowercase()))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for HeaderName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// How the names of headers begin that say where a request came from.
const FORWARDED: &str = "x-forwarded-";

/// The other headers that no plugin sees: they say who a visitor is or where they are, or prove who
/// sent a message.
const UNSEEN: [&str; 22] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "x-api-key",
    "x-csrf-token",
    "forwarded",
    "x-real-ip",
    "x-client-ip",
    "x-cluster-client-ip",
    "true-client-ip",
    "cf-connecting-ip",
    "fastly-client-ip",
    "via",
    "x-hub-signature",
    "x-hub-signature-256",
    "stripe-signature",
    "x-shopify-hmac-sha256",
    "shopify-hmac-sha256",
    "x-slack-signature",
    "x-slack-request-timestamp",
    "webhook-signature",
    "x-gitlab-token",
];

/// A header of requests that an endpoint asks to be given.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeenHeader(HeaderName);

impl SeenHeader {
    /// Checks a name, which may be in any case.
    ///
    /// ```
    /// use domain::endpoint::SeenHeader;
    ///
    /// assert_eq!(SeenHeader::new("Webhook-Id")?.as_str(), "webhook-id");
    /// assert!(SeenHeader::new("Cookie").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`HeaderName::new`], and [`InvalidValue::Malformed`] for a header that no plugin sees.
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        let name = HeaderName::new(text)?;
        let text = name.as_str();
        if UNSEEN.contains(&text) || text.starts_with(FORWARDED) {
            Err(InvalidValue::Malformed {
                reason: "must not be a header that says who a visitor is or proves who sent a message, \
                         which no plugin sees",
            })
        } else {
            Ok(Self(name))
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// The name, as one of any header.
    #[must_use]
    pub const fn name(&self) -> &HeaderName {
        &self.0
    }
}
