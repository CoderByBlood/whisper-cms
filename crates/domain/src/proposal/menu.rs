//! Entries that a plugin adds to a menu of the theme (specs/034-navigation-menus research R9).

use serde_json::{Map, Value as Json};

use super::ProposalRefusal;
use super::insertion::{self, Condition};
use crate::configuration::BaseAddress;
use crate::menu::{Label, LocationName, Menu, MenuAddress, ShownEntry};
use crate::theme::PageKind;

/// At which end of a location a plugin adds its entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MenuEnd {
    /// Before the entries of the owner.
    Start,
    /// After them.
    End,
}

impl MenuEnd {
    /// Its name in proposals.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
        }
    }
}

/// An entry that a plugin adds to a location of the theme, with those below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuProposal {
    location: LocationName,
    at: MenuEnd,
    entry: ShownEntry,
    condition: Condition,
}

impl MenuProposal {
    /// The location that it is for.
    #[must_use]
    pub const fn location(&self) -> &LocationName {
        &self.location
    }

    /// At which end.
    #[must_use]
    pub const fn at(&self) -> MenuEnd {
        self.at
    }

    /// The entry.
    #[must_use]
    pub const fn entry(&self) -> &ShownEntry {
        &self.entry
    }

    /// How many entries it adds, those below others included.
    #[must_use]
    pub fn count(&self) -> usize {
        count(&self.entry)
    }

    /// Whether it is for a page of `kind`, which an address of the theme's own does not have, that was
    /// asked for at `path`.
    #[must_use]
    pub fn applies(&self, kind: Option<&PageKind>, path: &str) -> bool {
        self.condition.meets(kind, path)
    }

    /// The proposal as a module writes it.
    pub(super) fn to_json(&self) -> Json {
        let own = [
            ("menu", Json::from(self.location.as_str())),
            ("at", Json::from(self.at.as_str())),
            ("entry", written(&self.entry)),
        ];
        let when = self.condition.to_json().map(|when| ("when", when));
        insertion::object(own.into_iter().chain(when))
    }
}

fn count(entry: &ShownEntry) -> usize {
    1 + entry.below.iter().map(count).sum::<usize>()
}

/// `entry` as a module writes it.
fn written(entry: &ShownEntry) -> Json {
    let address = entry.address.as_deref();
    let address = address.map(|address| ("address", Json::from(address)));
    let below = (!entry.below.is_empty())
        .then(|| ("below", entry.below.iter().map(written).collect::<Json>()));
    let label = ("label", Json::from(entry.label.as_str()));
    insertion::object([label].into_iter().chain(address).chain(below))
}

/// Reads what a module adds to `location`, with its other `fields`, on the site at `base`.
pub(super) fn parse(
    location: &Json,
    mut fields: Map<String, Json>,
    base: &BaseAddress,
) -> Result<MenuProposal, ProposalRefusal> {
    let condition = insertion::condition(fields.remove("when"), base.path(), false)?;
    let at = match fields.remove("at") {
        Some(Json::String(at)) if at == MenuEnd::Start.as_str() => MenuEnd::Start,
        Some(Json::String(at)) if at == MenuEnd::End.as_str() => MenuEnd::End,
        _ => return Err(ProposalRefusal::Malformed),
    };
    let (Some(location), Some(Json::Object(entry)), true) =
        (location.as_str(), fields.remove("entry"), fields.is_empty())
    else {
        return Err(ProposalRefusal::Malformed);
    };
    Ok(MenuProposal {
        location: LocationName::new(location).map_err(|_| ProposalRefusal::Value)?,
        at,
        entry: read(entry, Menu::MAX_LEVELS)?,
        condition,
    })
}

/// Reads an entry, which may have as many `levels`, itself included.
fn read(mut fields: Map<String, Json>, levels: usize) -> Result<ShownEntry, ProposalRefusal> {
    let label = fields.remove("label");
    let address = fields.remove("address");
    let below = fields
        .remove("below")
        .unwrap_or_else(|| Json::Array(Vec::new()));
    let (Some(Json::String(label)), Json::Array(below), true) = (label, below, fields.is_empty())
    else {
        return Err(ProposalRefusal::Malformed);
    };
    let label = Label::new(&label).map_err(|_| ProposalRefusal::Value)?;
    let address = match address {
        None if below.is_empty() => return Err(ProposalRefusal::Value),
        None => None,
        Some(Json::String(address)) => {
            let address = MenuAddress::new(&address).map_err(|_| ProposalRefusal::Address)?;
            Some(address.as_str().to_owned())
        }
        Some(_) => return Err(ProposalRefusal::Malformed),
    };
    if levels == 1 && !below.is_empty() {
        return Err(ProposalRefusal::Value);
    }
    let below = below.into_iter().map(|entry| match entry {
        Json::Object(fields) => read(fields, levels - 1),
        _ => Err(ProposalRefusal::Malformed),
    });
    Ok(ShownEntry {
        label: label.as_str().to_owned(),
        address,
        below: below.collect::<Result<_, _>>()?,
    })
}
