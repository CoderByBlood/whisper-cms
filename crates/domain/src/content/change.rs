//! What visitors can find different in the published content (specs/039-live-content-updates research R13).

use std::fmt::Write as _;

use super::ContentKind;
use crate::address::Address;

/// An item that visitors find different from before. It names nothing that they could not or cannot see. The order is
/// that in which they are told: by kind, then by address.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentChange {
    kind: ContentKind,
    address: Address,
    how: How,
}

/// What became of the item.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum How {
    Removed,
    Published,
    /// With the address that it had, if that was another one.
    Changed(Option<Address>),
}

impl ContentChange {
    /// An item of `kind` that is at `address` now, and was nowhere before.
    #[must_use]
    pub const fn published(kind: ContentKind, address: Address) -> Self {
        let how = How::Published;
        Self { kind, address, how }
    }

    /// An item of `kind` at `address` with something else in it than before, when it was at the `former` address.
    ///
    /// ```
    /// use domain::address::Address;
    /// use domain::content::{ContentChange, ContentKind};
    ///
    /// let (old, new) = (Address::new(["about-us"])?, Address::new(["about"])?);
    /// let moved = ContentChange::changed(ContentKind::Page, new.clone(), old.clone());
    /// assert_eq!((moved.as_str(), moved.former()), ("changed", Some(&old)));
    /// assert_eq!(ContentChange::changed(ContentKind::Page, new.clone(), new).former(), None);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn changed(kind: ContentKind, address: Address, former: Address) -> Self {
        let how = How::Changed(Some(former).filter(|former| *former != address));
        Self { kind, address, how }
    }

    /// An item of `kind` that was at `address`, and is nowhere now.
    #[must_use]
    pub const fn removed(kind: ContentKind, address: Address) -> Self {
        let how = How::Removed;
        Self { kind, address, how }
    }

    /// What became of it: `published`, `changed`, or `removed`.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self.how {
            How::Published => "published",
            How::Changed(_) => "changed",
            How::Removed => "removed",
        }
    }

    /// The kind of the item.
    #[must_use]
    pub const fn kind(&self) -> ContentKind {
        self.kind
    }

    /// Where it is, or was if it is nowhere now.
    #[must_use]
    pub const fn address(&self) -> &Address {
        &self.address
    }

    /// Where it was, if it is at another address now.
    #[must_use]
    pub const fn former(&self) -> Option<&Address> {
        match &self.how {
            How::Changed(former) => former.as_ref(),
            How::Published | How::Removed => None,
        }
    }

    /// It as the JSON of an event. Kinds and written addresses have no character that JSON would escape.
    pub(crate) fn to_json(&self) -> String {
        let (change, kind, address) = (self.as_str(), self.kind.name(), &self.address);
        let mut json =
            format!("{{\"change\":\"{change}\",\"kind\":\"{kind}\",\"address\":\"{address}\"");
        if let Some(former) = self.former() {
            let _ = write!(json, ",\"former\":\"{former}\"");
        }
        json.push('}');
        json
    }
}
