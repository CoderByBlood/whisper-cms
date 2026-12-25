//! The names by which readers know a feed and its entries (specs/031-feeds research R4).

use std::borrow::Borrow;
use std::fmt;

use sha2::{Digest, Sha256};

use super::FeedOf;
use crate::address::Address;
use crate::configuration::BaseAddress;
use crate::content::ContentId;

/// The name of an entry or of a feed: a `urn:uuid:` that stays the same when the title, the text, the
/// slug, the dates, or the site's scheme change, and that nobody else's entry has. Two different names
/// make a reader show a post twice, so only the site and the item's file decide it. It does not show
/// the file.
///
/// Nobody can make one by hand:
///
/// ```compile_fail
/// use domain::feed::Identity;
///
/// let mine = Identity("urn:uuid:1".to_owned());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Identity(String);

/// What tells these digests from all others.
const NAMESPACE: &[u8] = b"whispercms-feed-identity\0";

impl Identity {
    /// The name of the item `id` of the site at `base`.
    ///
    /// ```
    /// use domain::configuration::BaseAddress;
    /// use domain::content::{ContentId, ContentKind, ContentPath};
    /// use domain::feed::Identity;
    ///
    /// let id = ContentId::new(ContentKind::Post, ContentPath::new("hello")?);
    /// let plain = Identity::of_item(&BaseAddress::parse("http://example.com/")?, &id);
    /// let encrypted = Identity::of_item(&BaseAddress::parse("https://example.com/")?, &id);
    /// assert_eq!(plain, encrypted);
    /// assert!(plain.as_str().starts_with("urn:uuid:"));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn of_item(base: &BaseAddress, id: &ContentId) -> Self {
        Self::of(base, &["item", id.kind().folder(), &id.path().to_string()])
    }

    /// The name of the feed of `of` on the site at `base`: the same in both formats, and after its
    /// address changed.
    #[must_use]
    pub fn of_feed(base: &BaseAddress, of: &FeedOf) -> Self {
        match of {
            FeedOf::Posts => Self::of(base, &["posts"]),
            FeedOf::Type(slug) => Self::of(base, &["type", slug.as_str()]),
            FeedOf::Term(term) => Self::of(
                base,
                &["term", term.taxonomy().as_str(), term.path().as_str()],
            ),
            FeedOf::Author(name) => Self::of(base, &["author", name.as_str()]),
        }
    }

    /// The name of the feed that a theme has at an `address` of its own.
    #[must_use]
    pub fn of_address(base: &BaseAddress, address: &Address) -> Self {
        Self::of(base, &["address", &address.to_string()])
    }

    /// The name of what `parts` say, on the site at `base`. No part has a NUL, so different parts
    /// never read alike.
    fn of(base: &BaseAddress, parts: &[&str]) -> Self {
        let origin = base.origin();
        let host = origin.split_once("://").map_or("", |(_, host)| host);
        let mut hasher = Sha256::new_with_prefix(NAMESPACE);
        for part in [host, base.path()].into_iter().chain(parts.iter().copied()) {
            hasher.update(part.as_bytes());
            hasher.update([0]);
        }
        let digest: [u8; 32] = hasher.finalize().into();
        let bits = digest
            .iter()
            .take(16)
            .fold(0_u128, |bits, byte| (bits << 8) | u128::from(*byte));
        // Version 8, a UUID of the maker's own kind, and the variant of RFC 9562.
        let bits = (bits & !(0xF_u128 << 76)) | (8_u128 << 76);
        let bits = (bits & !(3_u128 << 62)) | (2_u128 << 62);
        Self(format!(
            "urn:uuid:{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            bits >> 96,
            (bits >> 80) & 0xFFFF,
            (bits >> 64) & 0xFFFF,
            (bits >> 48) & 0xFFFF,
            bits & 0xFFFF_FFFF_FFFF,
        ))
    }

    /// It, such as `urn:uuid:7d1c1f0e-…`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for Identity {
    /// So that a set of identities can be asked for one that is written somewhere.
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
