//! A menu's entries, as an owner writes them.

use std::fmt;

use super::{Label, MenuAddress};
use crate::configuration::InvalidValue;
use crate::content::{ContentId, ContentKind, TermId};

/// Where an entry leads. Content and terms are named by what they are and not by their addresses, so
/// an entry stays right when those change.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MenuTarget {
    /// The home address.
    FrontPage,
    /// A post, a page, or an item of a declared type.
    Item(ContentId),
    /// The archive of a term.
    Term(TermId),
    /// The listing of the posts or of a declared type.
    Listing(ContentKind),
    /// An address as it is written.
    Address(MenuAddress),
}

impl MenuTarget {
    /// The key and the text with which `site.toml` names this.
    ///
    /// ```
    /// use domain::content::{ContentId, ContentKind, ContentPath};
    /// use domain::menu::MenuTarget;
    ///
    /// let about = ContentId::new(ContentKind::Page, ContentPath::new("about")?);
    /// let written = MenuTarget::Item(about).written();
    /// assert_eq!(written, ("item", "pages/about".to_owned()));
    /// assert_eq!(MenuTarget::FrontPage.written(), ("front_page", "true".to_owned()));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn written(&self) -> (&'static str, String) {
        match self {
            Self::FrontPage => ("front_page", "true".to_owned()),
            Self::Item(id) => ("item", format!("{}/{}", id.kind().folder(), id.path())),
            Self::Term(id) => ("term", id.to_string()),
            Self::Listing(kind) => ("listing", kind.folder().to_owned()),
            Self::Address(address) => ("address", address.as_str().to_owned()),
        }
    }
}

/// One entry of a menu: a label, a target, or both, and the entries below it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Entry {
    label: Option<Label>,
    target: Option<MenuTarget>,
    below: Vec<Self>,
}

impl Entry {
    /// An entry that leads to `target`, with `below` below it. Without a `label` it has the name of its
    /// target; without a target it is a heading.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] without a label where nothing else gives one, and for a heading with
    /// nothing below it.
    pub fn new(
        label: Option<Label>,
        target: Option<MenuTarget>,
        below: Vec<Self>,
    ) -> Result<Self, InvalidValue> {
        let reason = match (&label, &target) {
            (_, None) if below.is_empty() => "has neither a target nor entries below it",
            (None, None) => "needs a `label`, as it has no target to be named after",
            (None, Some(MenuTarget::Address(_))) => "needs a `label`, as an address has no name",
            _ => {
                return Ok(Self {
                    label,
                    target,
                    below,
                });
            }
        };
        Err(InvalidValue::Malformed { reason })
    }

    /// The label of its own, if it has one.
    #[must_use]
    pub const fn label(&self) -> Option<&Label> {
        self.label.as_ref()
    }

    /// Where it leads; `None` for a heading.
    #[must_use]
    pub const fn target(&self) -> Option<&MenuTarget> {
        self.target.as_ref()
    }

    /// The entries below it, in order.
    #[must_use]
    pub fn below(&self) -> &[Self] {
        &self.below
    }

    /// How many levels it has, itself included.
    #[must_use]
    pub fn levels(&self) -> usize {
        1 + self
            .below
            .iter()
            .map(Self::levels)
            .max()
            .unwrap_or_default()
    }

    /// How many entries it is, with all below it.
    #[must_use]
    pub fn count(&self) -> usize {
        1 + self.below.iter().map(Self::count).sum::<usize>()
    }

    /// Its line in the fingerprint of the configuration, without those below it.
    pub(super) fn line(&self) -> String {
        let target = match &self.target {
            None => String::new(),
            Some(MenuTarget::FrontPage) => "front_page".to_owned(),
            Some(MenuTarget::Item(id)) => format!("item:{id}"),
            Some(MenuTarget::Term(id)) => format!("term:{id}"),
            Some(MenuTarget::Listing(kind)) => format!("listing:{}", kind.folder()),
            Some(MenuTarget::Address(address)) => format!("address:{}", address.as_str()),
        };
        let label = self.label.as_ref().map(Label::as_str);
        // The length tells where the label ends, and `-` that there is none.
        label.map_or_else(
            || format!("-;{target}"),
            |label| format!("{}:{label};{target}", label.len()),
        )
    }
}

/// Where an entry is in its menu, written as `[1].below[0]`: the first entry below the second.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntryPlace(Vec<usize>);

impl EntryPlace {
    /// The place of the entry `index` below the one at this place, or at the top for the empty place.
    #[must_use]
    pub fn then(&self, index: usize) -> Self {
        Self(self.0.iter().copied().chain([index]).collect())
    }

    /// The number of the entry on each level, from the top.
    #[must_use]
    pub fn steps(&self) -> &[usize] {
        &self.0
    }
}

impl fmt::Display for EntryPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let steps: Vec<String> = self.0.iter().map(|step| format!("[{step}]")).collect();
        f.write_str(&steps.join(".below"))
    }
}

/// A list of entries in the order that the owner chose. It may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Menu(Vec<Entry>);

impl Menu {
    /// The most entries of a menu, on all levels together.
    pub const MAX_ENTRIES: usize = 500;
    /// The most levels of a menu.
    pub const MAX_LEVELS: usize = 5;

    /// A menu of `entries`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] and [`InvalidValue::TooDeep`].
    pub fn new(entries: Vec<Entry>) -> Result<Self, InvalidValue> {
        if entries.iter().map(Entry::count).sum::<usize>() > Self::MAX_ENTRIES {
            Err(InvalidValue::TooMany {
                max: Self::MAX_ENTRIES,
            })
        } else if entries
            .iter()
            .any(|entry| entry.levels() > Self::MAX_LEVELS)
        {
            Err(InvalidValue::TooDeep {
                max: Self::MAX_LEVELS,
            })
        } else {
            Ok(Self(entries))
        }
    }

    /// The entries at the top.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// Every entry with its place: each before those below it, in the order of the menu.
    #[must_use]
    pub fn walk(&self) -> Vec<(EntryPlace, &Entry)> {
        let mut found = Vec::new();
        walk(&self.0, &EntryPlace::default(), &mut found);
        found
    }
}

/// Puts `entries`, which are below `place`, and all below them into `found`.
fn walk<'a>(entries: &'a [Entry], place: &EntryPlace, found: &mut Vec<(EntryPlace, &'a Entry)>) {
    for (index, entry) in entries.iter().enumerate() {
        let place = place.then(index);
        found.push((place.clone(), entry));
        walk(&entry.below, &place, found);
    }
}
