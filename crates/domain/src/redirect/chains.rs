//! All the redirects a site declares, and the chains they form (specs/015-redirects research R6).

use std::collections::{BTreeMap, BTreeSet};

use super::{Declared, Destination, MAX_SOURCE_SEGMENTS};
use crate::address::{Address, AddressKey};
use crate::configuration::{BaseAddress, Fingerprint};

/// The most declared redirects that may follow one another.
pub const MAX_CHAIN: usize = 10;

/// The most redirects a site may declare.
pub const MAX_REDIRECTS: usize = 10_000;

/// Why a site's declared redirects are refused. Redirects are named by their place in the list,
/// from 0.
#[derive(Clone, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum RedirectError {
    /// More than [`MAX_REDIRECTS`].
    #[error("must have at most {MAX_REDIRECTS} entries")]
    TooMany,
    /// Two redirects from one address.
    #[error("redirects the same address as another redirect")]
    Duplicate {
        /// The earlier one.
        first: usize,
        /// The later one.
        second: usize,
    },
    /// Redirects that lead to one another, each to the next and the last to the first.
    #[error("leads back to itself")]
    Loop(Vec<usize>),
    /// A redirect that more than [`MAX_CHAIN`] redirects may follow from.
    #[error("goes through more than {MAX_CHAIN} redirects")]
    TooLong(usize),
}

/// A site's redirect settings: those it declares, each from an address of its own, and whether
/// changed addresses redirect by themselves.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Redirects {
    automatic: bool,
    declared: Vec<Declared>,
    /// The place of each in `declared`, by the key of its address.
    places: BTreeMap<AddressKey, usize>,
}

impl Default for Redirects {
    /// No declared redirect, and changed addresses redirect.
    fn default() -> Self {
        Self {
            automatic: true,
            declared: Vec::new(),
            places: BTreeMap::new(),
        }
    }
}

impl Redirects {
    /// Checks a site's redirects together.
    ///
    /// Refused are two redirects from one address, and any set with a loop or a chain of more than
    /// [`MAX_CHAIN`] redirects from the address of one of them, or from an address below it that no
    /// redirect names. With the others, every request ends. Only one that repeats a redirected path
    /// in itself, such as `/blog/blog/blog/` with `/blog/` and everything below it leading to `/`,
    /// may take more than [`MAX_CHAIN`] steps.
    ///
    /// # Errors
    ///
    /// [`RedirectError::TooMany`]; or every [`RedirectError::Duplicate`]; or else each loop and
    /// each chain that is too long, in the order of `declared`.
    pub fn new(automatic: bool, declared: Vec<Declared>) -> Result<Self, Vec<RedirectError>> {
        if declared.len() > MAX_REDIRECTS {
            return Err(vec![RedirectError::TooMany]);
        }
        let mut errors = Vec::new();
        let mut places: BTreeMap<AddressKey, usize> = BTreeMap::new();
        for (place, redirect) in declared.iter().enumerate() {
            let first = *places.entry(redirect.from().key()).or_insert(place);
            if first != place {
                errors.push(RedirectError::Duplicate {
                    first,
                    second: place,
                });
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let redirects = Self {
            automatic,
            declared,
            places,
        };
        let errors = redirects.chains();
        if errors.is_empty() {
            Ok(redirects)
        } else {
            Err(errors)
        }
    }

    /// Whether an address that changed redirects to the present one by itself.
    #[must_use]
    pub const fn automatic(&self) -> bool {
        self.automatic
    }

    /// The declared redirects, in the order they were declared.
    #[must_use]
    pub fn declared(&self) -> &[Declared] {
        &self.declared
    }

    /// The declared redirect that applies to the address with the key `key`: the one from exactly
    /// it, or else the nearest one above it that covers everything below.
    #[must_use]
    pub fn covering(&self, key: &AddressKey) -> Option<&Declared> {
        self.covering_place(key).map(|(_, redirect)| redirect)
    }

    /// Whether a declared redirect covers the address with the key `key` with everything below it,
    /// as one of everything below that address or one above it does.
    #[must_use]
    pub fn covers_below(&self, key: &AddressKey) -> bool {
        key.up(MAX_SOURCE_SEGMENTS)
            .filter_map(|above| self.places.get(&above))
            .filter_map(|place| self.declared.get(*place))
            .any(Declared::below)
    }

    /// [`Self::covering`], with its place.
    fn covering_place(&self, key: &AddressKey) -> Option<(usize, &Declared)> {
        key.up(MAX_SOURCE_SEGMENTS)
            .filter_map(|above| self.places.get(&above))
            .filter_map(|place| self.declared.get(*place).map(|found| (*place, found)))
            .find(|(_, redirect)| redirect.covers(key))
    }

    /// Identifies these settings on a site at `base`: equal exactly when every setting, and the
    /// path of `base`, are.
    #[must_use]
    pub fn digest(&self, base: &BaseAddress) -> Fingerprint {
        let path = std::iter::once(("base".to_owned(), base.path().to_owned()));
        Fingerprint::of_lines(b"whispercms-redirects\n", path.chain(self.lines(base)))
    }

    /// Each setting that is not its default, as a line of a fingerprint.
    pub(crate) fn lines(&self, base: &BaseAddress) -> Vec<(String, String)> {
        let automatic = (!self.automatic).then(|| {
            (
                "permalinks.automatic_redirects".to_owned(),
                "false".to_owned(),
            )
        });
        let by_key = self
            .places
            .values()
            .filter_map(|place| self.declared.get(*place));
        let declared = by_key.map(|redirect| {
            let value = format!(
                "{} {} {}",
                redirect.permanent(),
                redirect.below(),
                redirect.to().written(base)
            );
            (format!("redirects.{}", redirect.from()), value)
        });
        automatic.into_iter().chain(declared).collect()
    }

    /// The loops, and the chains that are too long, in the order of the redirects. An endless
    /// chain of any request repeats from the address of one of its redirects, or from an address
    /// below that nothing else names, so those are all that need following.
    fn chains(&self) -> Vec<RedirectError> {
        let mut loops: BTreeSet<Vec<usize>> = BTreeSet::new();
        let mut errors = Vec::new();
        for (place, redirect) in self.declared.iter().enumerate() {
            let from = redirect.from();
            let beneath = redirect
                .below()
                .then(|| from.clone().join([ANY.to_owned()]));
            for request in std::iter::once(from.clone()).chain(beneath) {
                match self.follow(request) {
                    Followed::Ended => continue,
                    Followed::Round(around) => {
                        let mut members = around.clone();
                        members.sort_unstable();
                        if loops.insert(members) {
                            errors.push(RedirectError::Loop(around));
                        }
                    }
                    Followed::Further => errors.push(RedirectError::TooLong(place)),
                }
                break;
            }
        }
        errors
    }

    /// Follows `request` through the redirects.
    fn follow(&self, request: Address) -> Followed {
        let mut passed: Vec<(AddressKey, usize)> = Vec::new();
        let mut at = request;
        loop {
            let key = at.key();
            if let Some(start) = passed.iter().position(|(before, _)| *before == key) {
                let around = passed.iter().skip(start).map(|(_, place)| *place);
                return Followed::Round(around.collect());
            }
            let Some((place, redirect)) = self.covering_place(&key) else {
                return Followed::Ended;
            };
            if passed.len() == MAX_CHAIN {
                return Followed::Further;
            }
            passed.push((key, place));
            match redirect.destination(&at, true) {
                Destination::Site { address, .. } => at = address,
                Destination::Elsewhere(_) => return Followed::Ended,
            }
        }
    }
}

/// A segment no redirect names: it ends in a control character, which no address holds. What lies
/// below a redirect's address and is not redirected on its own behaves as it does.
const ANY: &str = "any\u{0}";

/// What following one request gave.
enum Followed {
    /// It ended.
    Ended,
    /// It came back to an address, through the redirects at these places.
    Round(Vec<usize>),
    /// It went on after [`MAX_CHAIN`] redirects.
    Further,
}
