//! A redirect as the content index keeps it (specs/015-redirects research R4 and R7).

use super::Declared;
use crate::address::{Address, Target};
use crate::configuration::InvalidValue;
use crate::repository::CommitId;

/// Why a request is redirected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RedirectReason {
    /// The address is written otherwise than canonically.
    Canonical,
    /// The site configuration declares it.
    Declared,
    /// What the address named has another address now.
    Automatic,
}

impl RedirectReason {
    /// Its name: `canonical`, `declared`, or `automatic`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Canonical => "canonical",
            Self::Declared => "declared",
            Self::Automatic => "automatic",
        }
    }
}

/// What an address used to name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Holder {
    /// The item, term archive, or listing.
    pub target: Target,
    /// The commit since which the address does not name it.
    pub since: CommitId,
}

/// The redirects from one address: a declared one, what the address used to name, or both.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StoredRedirect {
    address: Address,
    declared: Option<Declared>,
    holders: Vec<Holder>,
}

impl StoredRedirect {
    /// The redirects from `address`: `declared`, and to its former `holders`, the last to leave it
    /// first.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`] with neither; [`InvalidValue::Duplicate`] for a holder given twice;
    /// and [`InvalidValue::BadRedirect`] when `declared` leads from another address, a holder is a
    /// date or author archive, or an item holds an address with a declared redirect, which always
    /// answers before it.
    pub fn new(
        address: Address,
        declared: Option<Declared>,
        holders: Vec<Holder>,
    ) -> Result<Self, InvalidValue> {
        let bad = |reason: &str| {
            Err(InvalidValue::BadRedirect {
                reason: reason.to_owned(),
            })
        };
        let twice = holders.iter().enumerate().any(|(place, holder)| {
            holders
                .iter()
                .take(place)
                .any(|other| other.target == holder.target)
        });
        if declared.is_none() && holders.is_empty() {
            Err(InvalidValue::Empty)
        } else if twice {
            Err(InvalidValue::Duplicate)
        } else if declared
            .as_ref()
            .is_some_and(|redirect| redirect.from().key() != address.key())
        {
            bad("must lead from its own address")
        } else if !holders.iter().all(|holder| match holder.target {
            Target::Item(_) => declared.is_none(),
            Target::Term(_) | Target::Listing(_) => true,
            Target::Date { .. } | Target::Author { .. } | Target::Search | Target::Feed(_) => false,
        }) {
            bad("has a former holder that never redirects")
        } else {
            Ok(Self {
                address,
                declared,
                holders,
            })
        }
    }

    /// The address they lead from.
    #[must_use]
    pub const fn address(&self) -> &Address {
        &self.address
    }

    /// The declared redirect from it, if any.
    #[must_use]
    pub const fn declared(&self) -> Option<&Declared> {
        self.declared.as_ref()
    }

    /// What it used to name, the last to leave it first.
    #[must_use]
    pub fn holders(&self) -> &[Holder] {
        &self.holders
    }
}
