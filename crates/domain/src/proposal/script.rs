//! Scripts that a plugin may add, and where they may come from (research R7).

use std::collections::BTreeSet;

use serde_json::{Map, Value as Json};
use url::Url;

use super::ProposalRefusal;
use super::insertion::{Inserted, is_line, texts};
use crate::configuration::InvalidValue;

/// The most `data-` attributes of a script.
const DATA: usize = 10;

/// The most bytes of the name of one, and of its value.
const DATA_NAME: usize = 50;
const DATA_VALUE: usize = 1_000;

/// The most characters of a digest in `integrity`: those of SHA-512.
const DIGEST: usize = 88;

/// When a script runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Loading {
    /// After the page is read, in the order of the page.
    #[default]
    Defer,
    /// As soon as it is there.
    Async,
    /// As a module.
    Module,
}

impl Loading {
    /// Its name in proposals.
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Defer => "defer",
            Self::Async => "async",
            Self::Module => "module",
        }
    }

    /// The attribute that says so.
    pub(super) const fn attribute(self) -> &'static str {
        match self {
            Self::Defer | Self::Async => self.as_str(),
            Self::Module => "type=\"module\"",
        }
    }
}

/// The addresses that a site lets a plugin's scripts come from: at most [`Self::MAX`], each whole,
/// or, if it ends in `/`, the beginning of others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptSources(BTreeSet<String>);

impl ScriptSources {
    /// The most addresses.
    pub const MAX: usize = 20;

    /// Checks addresses, and writes them as browsers do.
    ///
    /// ```
    /// use domain::proposal::ScriptSources;
    ///
    /// let sources = ScriptSources::new(&["https://Stats.example/js/"]).unwrap();
    /// assert_eq!(sources.iter().collect::<Vec<_>>(), ["https://stats.example/js/"]);
    /// ```
    ///
    /// # Errors
    ///
    /// The position of the first address that has a problem, and the problem:
    /// [`InvalidValue::TooMany`], [`InvalidValue::Malformed`], or [`InvalidValue::Duplicate`].
    pub fn new(addresses: &[impl AsRef<str>]) -> Result<Self, (usize, InvalidValue)> {
        if addresses.len() > Self::MAX {
            return Err((Self::MAX, InvalidValue::TooMany { max: Self::MAX }));
        }
        let mut sources = BTreeSet::new();
        for (position, address) in addresses.iter().enumerate() {
            let source =
                script_address(address.as_ref()).filter(|address| address.query().is_none());
            let source = source.ok_or((
                position,
                InvalidValue::Malformed {
                    reason: "must be an `https://` address without a user name, a query, or a \
                             fragment, such as `https://stats.example/js/`",
                },
            ))?;
            if !sources.insert(source.into()) {
                return Err((position, InvalidValue::Duplicate));
            }
        }
        Ok(Self(sources))
    }

    /// The addresses, in order.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether a script may come from `address`, written as browsers do.
    fn permit(&self, address: &str) -> bool {
        self.iter()
            .any(|one| address == one || (one.ends_with('/') && address.starts_with(one)))
    }
}

/// The address `text` of a script, as browsers read it; `None` when it is not encrypted, or has what
/// could make it lead elsewhere than it seems to.
fn script_address(text: &str) -> Option<Url> {
    let plain = text
        .bytes()
        .all(|byte| byte.is_ascii_graphic() && byte != b'\\');
    let address = Url::parse(text).ok().filter(|_| plain)?;
    let path = address.path().to_ascii_lowercase();
    let good = address.scheme() == "https"
        && address.username().is_empty()
        && address.password().is_none()
        && address.fragment().is_none()
        && address.host_str().is_some_and(|host| !host.contains('*'))
        // Some servers read these as `/`, after the `..` before them was taken for a name.
        && !["%2f", "%5c"].iter().any(|slash| path.contains(slash));
    good.then_some(address)
}

/// Whether `text` is a digest as `integrity` has it.
fn is_digest(text: &str) -> bool {
    text.split_once('-').is_some_and(|(kind, digest)| {
        ["sha256", "sha384", "sha512"].contains(&kind)
            && (1..=DIGEST).contains(&digest.len())
            && digest
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte))
    })
}

/// Reads a script from its `fields`.
pub(super) fn parse(
    mut fields: Map<String, Json>,
    sources: &ScriptSources,
) -> Result<Inserted, ProposalRefusal> {
    let data = fields.remove("data").map(texts).transpose()?;
    let data = data.unwrap_or_default();
    let mut fields = texts(Json::Object(fields))?;
    let address = fields.remove("script").ok_or(ProposalRefusal::Malformed)?;
    let (load, integrity) = (fields.remove("load"), fields.remove("integrity"));
    if !fields.is_empty() {
        return Err(ProposalRefusal::Malformed);
    }
    let address = script_address(&address).ok_or(ProposalRefusal::Value)?;
    let loading = match load.as_deref() {
        None | Some("defer") => Loading::Defer,
        Some("async") => Loading::Async,
        Some("module") => Loading::Module,
        Some(_) => return Err(ProposalRefusal::Value),
    };
    let good_data = data.len() <= DATA
        && data.iter().all(|(name, value)| {
            name.len() <= DATA_NAME
                && name.starts_with(|first: char| first.is_ascii_lowercase())
                && name
                    .bytes()
                    .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
                && value.len() <= DATA_VALUE
                && is_line(value)
        });
    if !good_data || !integrity.as_deref().is_none_or(is_digest) {
        Err(ProposalRefusal::Value)
    } else if !sources.permit(address.as_str()) {
        Err(ProposalRefusal::Source)
    } else {
        Ok(Inserted::Script {
            address: address.into(),
            loading,
            integrity,
            data,
        })
    }
}
