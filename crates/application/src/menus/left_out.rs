//! What visitors do not see of a menu, and why, for the owner of the site (research R11, R13). Visitors never
//! learn of it.

use std::collections::HashMap;
use std::fmt;

use domain::component::Components;
use domain::configuration::SiteConfiguration;
use domain::content::{ContentStatus, Details, VisibleFrom};
use domain::menu::{Entry, EntryPlace, LocationName, Menu, MenuName, MenuTarget, Seen};
use domain::repository::CommitId;
use jiff::Timestamp;

use super::prepare::Finding;
use crate::configuration::walk::suggestion;
use crate::content::SiteRules;
use crate::index::{ContentIndex, IndexError, IndexStore};
use crate::visibility::{ListError, Visitors, same_site};

/// Why visitors do not see an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyLeftOut {
    /// What it leads to is not there.
    Missing,
    /// It leads to a draft.
    Draft,
    /// It leads to an item that is private.
    Private,
    /// It leads to an item that visitors see from this moment on.
    Scheduled(Timestamp),
    /// It leads to an item below a hidden one, which visitors see from this moment on if there is one.
    ParentHidden(Option<Timestamp>),
    /// It leads to a list without anything that visitors see, or to that of the posts without a page for it.
    Unlisted,
    /// It is below an entry that is left out.
    BelowLeftOut,
    /// It leads nowhere, and nothing below it is shown.
    EmptyHeading,
}

impl WhyLeftOut {
    /// Why visitors do not see an item with `details` that they would see from `whole` on, by what is above it
    /// too.
    pub(super) fn of(details: &Details, whole: VisibleFrom) -> Self {
        match (VisibleFrom::of(details), whole) {
            (VisibleFrom::Never, _) if details.status == ContentStatus::Private => Self::Private,
            (VisibleFrom::Never, _) => Self::Draft,
            (own, VisibleFrom::From(moment)) if own == whole => Self::Scheduled(moment),
            (_, VisibleFrom::From(moment)) => Self::ParentHidden(Some(moment)),
            _ => Self::ParentHidden(None),
        }
    }

    /// The stable name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Draft => "draft",
            Self::Private => "private",
            Self::Scheduled(_) => "scheduled",
            Self::ParentHidden(_) => "parent-hidden",
            Self::Unlisted => "unlisted",
            Self::BelowLeftOut => "below-left-out",
            Self::EmptyHeading => "empty-heading",
        }
    }

    /// The moment from which visitors see it, if that is known.
    #[must_use]
    pub const fn from(self) -> Option<Timestamp> {
        match self {
            Self::Scheduled(moment) | Self::ParentHidden(Some(moment)) => Some(moment),
            _ => None,
        }
    }
}

impl fmt::Display for WhyLeftOut {
    /// The reason, as the end of a sentence about the entry.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Missing => "it is not there",
            Self::Draft => "it is a draft",
            Self::Private => "it is private",
            Self::Scheduled(_) => "its date has not come",
            Self::ParentHidden(_) => "what is above it is hidden",
            Self::Unlisted => "there is nothing to list yet",
            Self::BelowLeftOut => "the entry above it in the menu is left out",
            Self::EmptyHeading => "it leads nowhere, and nothing below it is shown",
        })
    }
}

/// The entries of `menu` that visitors do not see, where `hidden` says why they do not see what an entry leads
/// to. Those of an address are always seen.
pub(super) fn left_out(
    menu: &Menu,
    hidden: impl Fn(&MenuTarget) -> Option<WhyLeftOut>,
) -> HashMap<EntryPlace, WhyLeftOut> {
    let mut found = HashMap::new();
    look(
        menu.entries(),
        &EntryPlace::default(),
        false,
        &hidden,
        &mut found,
    );
    found
}

/// Adds those of `entries`, which are at `place`, to `found`; all are `gone` with the entry above them. Gives
/// whether any is shown.
fn look(
    entries: &[Entry],
    place: &EntryPlace,
    gone: bool,
    hidden: &impl Fn(&MenuTarget) -> Option<WhyLeftOut>,
    found: &mut HashMap<EntryPlace, WhyLeftOut>,
) -> bool {
    let mut any = false;
    for (index, entry) in entries.iter().enumerate() {
        let place = place.then(index);
        let own = entry.target().and_then(hidden);
        let why = own.or_else(|| gone.then_some(WhyLeftOut::BelowLeftOut));
        let below = look(entry.below(), &place, why.is_some(), hidden, found);
        let empty = entry.target().is_none() && !below;
        let why = why.or_else(|| empty.then_some(WhyLeftOut::EmptyHeading));
        any = any || why.is_none();
        found.extend(why.map(|why| (place, why)));
    }
    any
}

/// One entry, as its owner is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedEntry {
    /// Where it is in its menu.
    pub place: EntryPlace,
    /// Its label as visitors read it, or would. `None` for one without its own that leads to what is missing.
    pub label: Option<String>,
    /// Where it leads: the address, or what is written if that is not seen. `None` for a heading.
    pub leads_to: Option<String>,
    /// Why visitors do not see it.
    pub left_out: Option<WhyLeftOut>,
}

/// One menu, as its owner is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedMenu {
    /// Its name.
    pub name: MenuName,
    /// The locations that it is assigned to.
    pub locations: Vec<LocationName>,
    /// The regions with a widget that shows it.
    pub regions: Vec<LocationName>,
    /// Its entries, each before those below it.
    pub entries: Vec<ListedEntry>,
}

/// Why the menus cannot be listed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MenuError {
    /// The site has no menu of this name.
    #[error("the site has no menu `{name}`{}", .close.as_ref().map_or_else(String::new, |close| format!("; did you mean `{close}`?")))]
    Unknown {
        /// The name.
        name: String,
        /// The name of the menu that is most like it.
        close: Option<MenuName>,
    },
    /// The index is not there, or not that of the site.
    #[error(transparent)]
    List(#[from] ListError),
}

/// The menus of `site`, or only the one called `only`, with what visitors see of them at `moment` and what they
/// do not, by the index of `store`, which must be that of the commit `checked_out`.
///
/// # Errors
///
/// [`MenuError`].
pub fn list_menus<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    (site, components): (&SiteConfiguration, &Components),
    moment: Timestamp,
    only: Option<&str>,
) -> Result<Vec<ListedMenu>, MenuError> {
    let menus = site.menus().all();
    let is = |name: &str| menus.keys().find(|menu| menu.as_str() == name);
    if let Some(name) = only.filter(|name| is(name).is_none()) {
        let close = suggestion(name, menus.keys().map(MenuName::as_str)).and_then(is);
        return Err(MenuError::Unknown {
            name: name.to_owned(),
            close: close.cloned(),
        });
    }
    let index = store.open().map_err(ListError::from)?;
    same_site(
        index.build(),
        checked_out,
        SiteRules::of(site).with_components(components),
    )?;
    let visitors = Visitors::new(&index, moment);
    let menus = menus
        .iter()
        .filter(|(name, _)| only.is_none_or(|only| name.as_str() == only));
    let menus = menus.map(|(name, menu)| listed(&visitors, site, name, menu));
    menus
        .collect::<Result<_, _>>()
        .map_err(|error| ListError::from(error).into())
}

/// The `menu` called `name`.
fn listed<I: ContentIndex>(
    visitors: &Visitors<'_, I>,
    site: &SiteConfiguration,
    name: &MenuName,
    menu: &Menu,
) -> Result<ListedMenu, IndexError> {
    let mut finding = Finding::new(visitors, site);
    let walked = menu.walk();
    let targets = walked.iter().filter_map(|(_, entry)| entry.target());
    let targets = targets.filter(|target| !matches!(target, MenuTarget::Address(_)));
    let known: HashMap<&MenuTarget, Result<Seen, WhyLeftOut>> = targets
        .map(|target| finding.explained(target).map(|seen| (target, seen)))
        .collect::<Result<_, _>>()?;
    let hidden = |target: &MenuTarget| known.get(target)?.as_ref().err().copied();
    let mut left_out = left_out(menu, hidden);
    let mut entries = Vec::new();
    for (place, entry) in &walked {
        let target = entry.target();
        let seen = target.and_then(|target| known.get(target)?.as_ref().ok());
        let label = entry.label().map(|label| label.as_str().to_owned());
        let name = target.map_or(Ok(None), |target| finding.name(target))?;
        entries.push(ListedEntry {
            place: place.clone(),
            label: label.or(name),
            leads_to: seen
                .map(|seen| seen.address.clone())
                .or_else(|| target.map(|target| target.written().1)),
            left_out: left_out.remove(place),
        });
    }
    let assigned = site.menus().assigned().iter();
    let assigned = assigned.filter(|(_, menu)| *menu == name);
    Ok(ListedMenu {
        name: name.clone(),
        locations: assigned.map(|(location, _)| location.clone()).collect(),
        regions: site.regions().showing(name).cloned().collect(),
        entries,
    })
}

/// The entries of the menus of `site` that lead to an item or a term that is not in `index`: where each is, and
/// what it names.
///
/// # Errors
///
/// [`IndexError::Damaged`].
pub fn missing_targets(
    index: &impl ContentIndex,
    site: &SiteConfiguration,
) -> Result<Vec<(String, String)>, IndexError> {
    let menus = site.menus().all().iter();
    let entries = menus.flat_map(|(name, menu)| {
        let walked = menu.walk().into_iter();
        walked.filter_map(move |(place, entry)| Some((name, place, entry.target()?)))
    });
    let mut missing = Vec::new();
    for (name, place, target) in entries {
        if !is_there(index, target)? {
            let (key, written) = target.written();
            missing.push((format!("menus.{name}{place}.{key}"), written));
        }
    }
    Ok(missing)
}

/// Whether what `target` names is in `index`, seen by visitors or not.
pub(super) fn is_there(index: &impl ContentIndex, target: &MenuTarget) -> Result<bool, IndexError> {
    match target {
        MenuTarget::Item(id) => index.get(id).map(|item| item.is_some()),
        MenuTarget::Term(id) => index.term(id).map(|term| term.is_some()),
        MenuTarget::FrontPage | MenuTarget::Listing(_) | MenuTarget::Address(_) => Ok(true),
    }
}
