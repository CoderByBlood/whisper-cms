//! Requests to the endpoints of a plugin in its tests, and what they must be answered
//! (specs/027-plugin-endpoints/contracts/test-file.md).

use std::collections::BTreeMap;
use std::fmt;

use jiff::Timestamp;

use super::{Difference, NEAR, differs, parts};
use crate::configuration::InvalidValue;
use crate::proof::SecretLabel;
use crate::secrets::SecretValue;

/// A secret that a test makes up for its plugin. No text form shows it, as somebody may write a real one
/// into a test.
///
/// ```
/// use domain::extension::trial::MadeUpSecret;
///
/// let secret = MadeUpSecret::new("made up")?;
/// assert_eq!(format!("{secret:?}"), "[redacted]");
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct MadeUpSecret(String);

impl MadeUpSecret {
    /// The secret `text`.
    ///
    /// # Errors
    ///
    /// As [`SecretValue::new`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        SecretValue::new(text.as_bytes().to_vec()).map(|_| Self(text.to_owned()))
    }

    /// It, as a server reads it.
    ///
    /// # Errors
    ///
    /// None: what is no secret is refused by [`Self::new`].
    pub fn value(&self) -> Result<SecretValue, InvalidValue> {
        SecretValue::new(self.0.as_bytes().to_vec())
    }
}

impl fmt::Debug for MadeUpSecret {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

/// A request to an endpoint of the plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointSent {
    /// The path below the plugin's own address, from its `/`, and the query after a `?` if there is one.
    pub address: String,
    /// The method.
    pub method: String,
    /// The headers, by their names in lower case. They take the place of those of a proof.
    pub headers: BTreeMap<String, String>,
    /// The message.
    pub message: Vec<u8>,
    /// Who signs it: then it has a right proof, by the form of the endpoint.
    pub signed: Option<SignedBy>,
}

impl EndpointSent {
    /// The method when a test gives none.
    pub const METHOD: &'static str = "GET";

    /// The path and the query of the address.
    #[must_use]
    pub fn parts(&self) -> (&str, Option<&str>) {
        parts(&self.address)
    }
}

/// With what a test signs a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedBy {
    /// The secret.
    pub secret: SecretLabel,
    /// The moment of the proof; `None` for that of the test.
    pub at: Option<Timestamp>,
}

/// What an endpoint must answer. Only what is given is compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExpectedReply {
    /// The status.
    pub status: Option<u16>,
    /// The type of the content, without its character set.
    pub of: Option<String>,
    /// The values of these headers, by their names in lower case.
    pub headers: BTreeMap<String, String>,
    /// The address that a redirect leads to.
    pub redirect: Option<String>,
    /// All of the content.
    pub content: Option<Vec<u8>>,
}

/// What a request to an endpoint was answered. A page of the server's own has only a status here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replied {
    /// The status.
    pub status: u16,
    /// The headers, by their names in lower case.
    pub headers: BTreeMap<String, String>,
    /// The content.
    pub content: Vec<u8>,
}

impl Replied {
    /// The type of the content, without its character set.
    #[must_use]
    pub fn of(&self) -> Option<&str> {
        let of = self.headers.get("content-type")?;
        of.split(';').next()
    }

    /// The address that a redirect leads to.
    #[must_use]
    pub fn redirect(&self) -> Option<&str> {
        self.headers.get("location").map(String::as_str)
    }
}

impl ExpectedReply {
    /// What of this does not hold for `found`, in the order of the fields.
    pub(super) fn compare(&self, found: Option<&Replied>) -> Vec<Difference> {
        let status = found.map(|found| found.status);
        let of = found.and_then(Replied::of).map(str::to_owned);
        let redirect = found.and_then(Replied::redirect).map(str::to_owned);
        let headers = self.headers.iter().filter_map(|(name, expected)| {
            let value = found.and_then(|found| found.headers.get(name));
            differs(format!("headers.{name}"), Some(expected), value)
        });
        let content = found.map_or(&[][..], |found| &found.content);
        let content = self
            .content
            .as_ref()
            .filter(|expected| *expected != content)
            .map(|expected| {
                let (expected, found) = near_difference(expected, content);
                Difference::new("content", &expected, &found)
            });
        [
            differs("status", self.status.as_ref(), status.as_ref()),
            differs("type", self.of.as_ref(), of.as_ref()),
        ]
        .into_iter()
        .flatten()
        .chain(headers)
        .chain(differs(
            "redirect",
            self.redirect.as_ref(),
            redirect.as_ref(),
        ))
        .chain(content)
        .collect()
    }
}

/// `expected` and `found` as a difference shows them: near the first character that is not the same, or how
/// large they are if one is no text.
pub(super) fn near_difference(expected: &[u8], found: &[u8]) -> (String, String) {
    let texts = std::str::from_utf8(expected)
        .ok()
        .zip(std::str::from_utf8(found).ok());
    let Some((one, other)) = texts else {
        let size = |bytes: &[u8]| format!("{} bytes", bytes.len());
        return (size(expected), format!("{} other bytes", found.len()));
    };
    let same = one.chars().zip(other.chars());
    let same = same.take_while(|(one, other)| one == other).count();
    let skipped = same.saturating_sub(NEAR / 4);
    let shown = |text: &str| {
        let part: String = text.chars().skip(skipped).take(NEAR).collect();
        format!("{part:?}")
    };
    (shown(one), shown(other))
}
