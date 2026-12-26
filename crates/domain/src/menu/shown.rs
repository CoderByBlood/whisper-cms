//! What visitors see of a menu (data-model.md, *Rules of showing*).

use super::{Entry, Menu, MenuTarget};
use crate::address::{AddressKey, RequestPath};
use crate::configuration::BaseAddress;

/// What visitors see of a target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// Its address.
    pub address: String,
    /// What it is called: a title or a name.
    pub name: String,
}

/// An entry as visitors see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownEntry {
    /// What they read.
    pub label: String,
    /// Where it leads; `None` for a heading.
    pub address: Option<String>,
    /// The entries below it, in order.
    pub below: Vec<Self>,
}

impl Menu {
    /// What visitors see of this menu when `seen` tells what they see of each target; it is not asked
    /// for addresses as written, which are always there. An entry with a target that they do not see is
    /// left out with everything below it, and then each heading that has nothing left below it. So the
    /// result is the one of a menu in which none of these was ever written.
    #[must_use]
    pub fn shown(&self, seen: impl Fn(&MenuTarget) -> Option<Seen>) -> Vec<ShownEntry> {
        shown(self.entries(), &seen)
    }
}

/// What visitors see of `entries`.
fn shown(entries: &[Entry], seen: &impl Fn(&MenuTarget) -> Option<Seen>) -> Vec<ShownEntry> {
    entries
        .iter()
        .filter_map(|entry| one(entry, seen))
        .collect()
}

/// What visitors see of `entry`, if anything.
fn one(entry: &Entry, seen: &impl Fn(&MenuTarget) -> Option<Seen>) -> Option<ShownEntry> {
    let label = entry.label().map(|label| label.as_str().to_owned());
    let (label, address) = match entry.target() {
        None => (label, None),
        Some(MenuTarget::Address(address)) => (label, Some(address.as_str().to_owned())),
        Some(target) => {
            let seen = seen(target)?;
            (label.or(Some(seen.name)), Some(seen.address))
        }
    };
    let below = shown(entry.below(), seen);
    (address.is_some() || !below.is_empty()).then(|| ShownEntry {
        label: label.unwrap_or_default(),
        address,
        below,
    })
}

/// The page that an address leads to, for telling which entries lead to the page that a visitor is on
/// (research R4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LeadsTo {
    /// The key of the page's address.
    pub page: AddressKey,
    /// The query, without its `?`.
    pub query: Option<String>,
}

impl LeadsTo {
    /// The page of the site at `base` that `address` leads to. `None` for an address elsewhere, for one
    /// that no page has, and for one with a section, which leads to a part of a page.
    ///
    /// ```
    /// # use domain::configuration::{BaseAddress, InvalidValue};
    /// # use domain::menu::LeadsTo;
    /// let base = BaseAddress::parse("https://example.com/")?;
    /// assert_eq!(LeadsTo::of("/about", &base), LeadsTo::of("https://example.com/about/", &base));
    /// assert_eq!(LeadsTo::of("/about/#team", &base), None);
    /// # Ok::<(), InvalidValue>(())
    /// ```
    #[must_use]
    pub fn of(address: &str, base: &BaseAddress) -> Option<Self> {
        let request = RequestPath::parse(address, base).ok()?;
        let query = address.split_once('?').map(|(_, query)| query.to_owned());
        (!address.contains('#')).then(|| Self {
            page: request.key(),
            query,
        })
    }

    /// Whether an entry that leads there is that of the page `here`, on a request with `query`: an entry
    /// with a query only when the request has the same.
    #[must_use]
    pub fn is(&self, here: &AddressKey, query: Option<&str>) -> bool {
        self.page == *here && self.query.as_deref().is_none_or(|own| Some(own) == query)
    }
}
