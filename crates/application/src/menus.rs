//! The site's menus, as visitors see them (specs/034-navigation-menus).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use domain::address::AddressKey;
use domain::configuration::BaseAddress;
use domain::menu::{LeadsTo, LocationName, ShownEntry};
use domain::template::Value;

use crate::serving::Validity;

mod left_out;
mod page;
mod prepare;
mod review;

pub use left_out::{ListedEntry, ListedMenu, MenuError, WhyLeftOut, list_menus, missing_targets};
pub use page::{Here, PageMenu, PageMenus, for_page};
pub(crate) use prepare::Finding;
pub use prepare::prepare;
pub use review::review_menus;
pub(crate) use review::{Looking, Says};

/// The menus of every assigned location, ready for templates but for the marks of the page that they are
/// on. They hold only what visitors see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreparedMenus(BTreeMap<LocationName, Arc<PreparedMenu>>);

impl PreparedMenus {
    /// The menu of each location.
    #[must_use]
    pub const fn new(menus: BTreeMap<LocationName, Arc<PreparedMenu>>) -> Self {
        Self(menus)
    }

    /// The menu that the site assigned to `location`.
    #[must_use]
    pub fn at(&self, location: &LocationName) -> Option<&PreparedMenu> {
        self.0.get(location).map(Arc::as_ref)
    }
}

/// One menu, ready for templates.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedMenu {
    /// Its entries, none marked.
    entries: Value,
    /// Where the entries are that lead to each page of the site, with the query that a request must have,
    /// so that a page need not look at the others.
    places: HashMap<AddressKey, Vec<(LeadsTo, Vec<usize>)>>,
}

impl PreparedMenu {
    /// The menu `entries` of the site at `base`.
    #[must_use]
    pub fn new(entries: &[ShownEntry], base: &BaseAddress) -> Self {
        let mut places = HashMap::new();
        find(entries, base, &[], &mut places);
        Self {
            entries: values(entries),
            places,
        }
    }

    /// Its entries, none marked.
    #[must_use]
    pub const fn entries(&self) -> &Value {
        &self.entries
    }
}

/// Adds to `places` where those of `entries` are, and of those below them, that lead to a page of the site
/// at `base`. The entries themselves are at `above`.
fn find(
    entries: &[ShownEntry],
    base: &BaseAddress,
    above: &[usize],
    places: &mut HashMap<AddressKey, Vec<(LeadsTo, Vec<usize>)>>,
) {
    for (index, entry) in entries.iter().enumerate() {
        let place = [above, &[index]].concat();
        let address = entry.address.as_deref();
        if let Some(leads) = address.and_then(|address| LeadsTo::of(address, base)) {
            let found = places.entry(leads.page.clone()).or_default();
            found.push((leads, place.clone()));
        }
        find(&entry.below, base, &place, places);
    }
}

/// What templates get of `entries`, none marked (contracts/host-interface.md).
fn values(entries: &[ShownEntry]) -> Value {
    Value::list(entries.iter().map(|entry| {
        let address = entry.address.as_deref();
        let address = address.map(|address| ("address", Value::text(address)));
        let fields = [
            ("label", Value::text(&entry.label)),
            ("current", Value::Bool(false)),
            ("above_current", Value::Bool(false)),
            ("below", values(&entry.below)),
        ];
        Value::fields(fields.into_iter().chain(address))
    }))
}

/// Menus that are kept for reuse, and when they may be used again.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptMenus {
    /// The menus.
    pub menus: PreparedMenus,
    /// The moments whose menus they are.
    pub validity: Validity,
}
