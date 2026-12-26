//! Menus: named lists of entries that lead visitors around the site, and what visitors see of them
//! (specs/034-navigation-menus data-model.md).

mod entry;
mod name;
mod shown;

use std::collections::BTreeMap;

pub use entry::{Entry, EntryPlace, Menu, MenuTarget};
pub use name::{Label, LocationName, MenuAddress, MenuName};
pub use shown::{LeadsTo, Seen, ShownEntry};

use crate::configuration::InvalidValue;

/// The menus of a site, and the locations of its theme that they are assigned to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Menus {
    menus: BTreeMap<MenuName, Menu>,
    assigned: BTreeMap<LocationName, MenuName>,
}

impl Menus {
    /// The most menus that a site can have.
    pub const MAX: usize = 32;

    /// The `menus` by their names, of which each location shows the one that is `assigned` to it.
    /// Whether the theme has the locations is not known here.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`], and [`InvalidValue::UnknownMenu`] for the first location with a menu
    /// that is not among them.
    pub fn new(
        menus: BTreeMap<MenuName, Menu>,
        assigned: BTreeMap<LocationName, MenuName>,
    ) -> Result<Self, InvalidValue> {
        if menus.len() > Self::MAX {
            return Err(InvalidValue::TooMany { max: Self::MAX });
        }
        let unknown = assigned.values().find(|menu| !menus.contains_key(menu));
        match unknown {
            Some(menu) => Err(InvalidValue::UnknownMenu { menu: menu.clone() }),
            None => Ok(Self { menus, assigned }),
        }
    }

    /// Every menu, by name.
    #[must_use]
    pub const fn all(&self) -> &BTreeMap<MenuName, Menu> {
        &self.menus
    }

    /// Which menu each location has, by the location's name.
    #[must_use]
    pub const fn assigned(&self) -> &BTreeMap<LocationName, MenuName> {
        &self.assigned
    }

    /// The menu of `location`, if one is assigned to it.
    #[must_use]
    pub fn at(&self, location: &LocationName) -> Option<&Menu> {
        self.assigned
            .get(location)
            .and_then(|name| self.menus.get(name))
    }

    /// The lines of the configuration's fingerprint; none without a menu.
    pub(crate) fn lines(&self) -> impl Iterator<Item = (String, String)> + '_ {
        let menus = self.menus.iter().flat_map(|(name, menu)| {
            let entries = menu.walk().into_iter();
            let count = (format!("menus.{name}"), menu.entries().len().to_string());
            let lines =
                entries.map(move |(place, entry)| (format!("menus.{name}{place}"), entry.line()));
            std::iter::once(count).chain(lines)
        });
        let assigned = self.assigned.iter();
        let assigned = assigned
            .map(|(location, menu)| (format!("menu_locations.{location}"), menu.to_string()));
        menus.chain(assigned)
    }
}
