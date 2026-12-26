//! The menus of one page: with the marks of the entries that lead to it (research R4).

use std::collections::BTreeMap;

use domain::address::AddressKey;
use domain::configuration::BaseAddress;
use domain::menu::{LocationName, ShownEntry};
use domain::proposal::{MenuEnd, MenuProposal};
use domain::template::Value;

use super::{PreparedMenu, PreparedMenus};

/// The page that menus are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here<'a> {
    /// The key of its address; on a further page of a listing, of the first one.
    pub page: &'a AddressKey,
    /// The query of the request.
    pub query: Option<&'a str>,
}

/// What one location shows on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct PageMenu {
    /// Whether the site assigned a menu to it.
    pub assigned: bool,
    /// The entries, as templates get them.
    pub entries: Value,
}

/// What each location of a theme shows on a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageMenus(BTreeMap<LocationName, PageMenu>);

impl PageMenus {
    /// These, on the page `here` of the site at `base`, with what plugins `added`: before and after the entries
    /// of the owner, which nothing changes, and at each end in its order.
    #[must_use]
    pub fn with(
        mut self,
        added: &[&MenuProposal],
        base: &BaseAddress,
        here: Option<Here<'_>>,
    ) -> Self {
        for (location, menu) in &mut self.0 {
            let added = added.iter().filter(|one| one.location() == location);
            let (start, end): (Vec<_>, Vec<_>) = added.partition(|one| one.at() == MenuEnd::Start);
            if start.is_empty() && end.is_empty() {
                continue;
            }
            let [start, end] = [start, end].map(|added: Vec<&&MenuProposal>| {
                let entries = added.into_iter().map(|one| one.entry().clone());
                PreparedMenu::new(&entries.collect::<Vec<ShownEntry>>(), base).on(here)
            });
            let all = [&start, &menu.entries, &end].into_iter();
            menu.entries = Value::list(all.flat_map(Value::entries).cloned());
        }
        self
    }

    /// The value `menus` of templates (contracts/host-interface.md).
    #[must_use]
    pub fn value(&self) -> Value {
        Value::fields(self.0.iter().map(|(location, menu)| {
            let fields = [
                ("assigned", Value::Bool(menu.assigned)),
                ("entries", menu.entries.clone()),
            ];
            (location.as_str(), Value::fields(fields))
        }))
    }

    /// What a theme's code is told of them before it asks: whether a menu is assigned, and how many entries are
    /// at the top.
    #[must_use]
    pub fn counts(&self) -> Value {
        Value::fields(self.0.iter().map(|(location, menu)| {
            let entries = i64::try_from(menu.entries.entries().count()).unwrap_or(i64::MAX);
            let fields = [
                ("assigned", Value::Bool(menu.assigned)),
                ("entries", Value::Integer(entries)),
            ];
            (location.as_str(), Value::fields(fields))
        }))
    }

    /// The entries of the location called `name`, if the theme declares it.
    #[must_use]
    pub fn entries(&self, name: &str) -> Option<&Value> {
        let mut all = self.0.iter();
        let found = all.find(|(location, _)| location.as_str() == name);
        found.map(|(_, menu)| &menu.entries)
    }
}

/// What `locations` show on the page `here`, or on one that no entry can lead to. Every entry that is
/// the same on every page is shared, not copied.
#[must_use]
pub fn for_page<'a>(
    prepared: &PreparedMenus,
    locations: impl IntoIterator<Item = &'a LocationName>,
    here: Option<Here<'_>>,
) -> PageMenus {
    let locations = locations.into_iter();
    PageMenus(
        locations
            .map(|location| {
                let menu = prepared.at(location);
                let entries = menu.map(|menu| menu.on(here));
                let menu = PageMenu {
                    assigned: menu.is_some(),
                    entries: entries.unwrap_or_else(|| Value::list([])),
                };
                (location.clone(), menu)
            })
            .collect(),
    )
}

impl PreparedMenu {
    /// Its entries on the page `here`: those that lead to it are marked, and those above them.
    pub(crate) fn on(&self, here: Option<Here<'_>>) -> Value {
        let places = here.and_then(|here| self.places.get(here.page).map(|places| (here, places)));
        let Some((here, places)) = places else {
            return self.entries.clone();
        };
        let places = places.iter();
        let places = places.filter(|(leads, _)| leads.is(here.page, here.query));
        let places: Vec<&[usize]> = places.map(|(_, place)| place.as_slice()).collect();
        marked(&self.entries, &places)
    }
}

/// `entries` with marks for those at `places`, and for those above them.
fn marked(entries: &Value, places: &[&[usize]]) -> Value {
    if places.is_empty() {
        return entries.clone();
    }
    Value::list(entries.entries().enumerate().map(|(index, entry)| {
        let places = places.iter();
        let (current, below): (Vec<&[usize]>, Vec<&[usize]>) = places
            .filter_map(|place| place.strip_prefix(&[index]))
            .partition(|rest| rest.is_empty());
        if current.is_empty() && below.is_empty() {
            return entry.clone();
        }
        let list = entry
            .part("below")
            .map(|list| ("below", marked(list, &below)));
        let marks = [
            ("current", Value::Bool(!current.is_empty())),
            ("above_current", Value::Bool(!below.is_empty())),
        ];
        entry.and(&Value::fields(marks.into_iter().chain(list)))
    }))
}
