//! What a feed was made from, which says what plugins can add to it (specs/031-feeds research R12 and R13).

use std::collections::BTreeMap;

use domain::configuration::BaseAddress;
use domain::feed::{FeedFormat, Identity};
use domain::template::Value;
use domain::theme::PageKind;

use super::check::give_texts;
use super::{FeedPlaces, Given, Handed};

/// What a feed was made from.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedSource {
    handed: Handed,
    /// The identities of the entries, in their order.
    entries: Vec<Identity>,
    /// The values that WhisperCMS gave, that of the feed first.
    values: Vec<Value>,
    /// Where something can be added, and what the feed was compared with, if it was checked.
    checked: Option<(FeedPlaces, Given)>,
}

/// The page that a feed or an entry belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItsPage {
    /// Its kind, if it has one.
    pub kind: Option<PageKind>,
    /// Its whole address, such as `https://example.com/2026/12/first/`.
    pub address: String,
}

impl FeedSource {
    /// The source of a feed with `entries`, for which `handed` and `values` were given, that of the feed first.
    pub(crate) const fn new(handed: Handed, entries: Vec<Identity>, values: Vec<Value>) -> Self {
        Self {
            handed,
            entries,
            values,
            checked: None,
        }
    }

    /// The same with the `places` of the feed, which was compared with what was `given`.
    pub(crate) fn with_checked(self, places: FeedPlaces, given: Given) -> Self {
        Self {
            checked: Some((places, given.only(&self.entries))),
            ..self
        }
    }

    /// Where something can be added, if it is known.
    pub(crate) fn places(&self) -> Option<&FeedPlaces> {
        self.checked.as_ref().map(|(places, _)| places)
    }

    /// The format of the feed.
    pub(crate) const fn format(&self) -> FeedFormat {
        self.handed.format
    }

    /// What the feed is compared with.
    pub(crate) fn given(&self) -> Given {
        if let Some((_, given)) = &self.checked {
            return given.clone();
        }
        let mut given = Given::new(self.handed.identity.clone());
        for entry in &self.entries {
            given.give_entry(entry.clone());
        }
        for value in &self.values {
            give_texts(value, &mut given);
        }
        given
    }

    /// The page that the feed belongs to: at an address of the theme's own, the feed itself.
    pub(crate) fn page(&self) -> ItsPage {
        let found = self.values.first();
        let part = |name| found.and_then(|found| text(found.part(name)));
        let address = part("address").or_else(|| part("self"));
        ItsPage {
            kind: self.handed.page.clone(),
            address: address.unwrap_or_default().to_owned(),
        }
    }

    /// The pages of the entries, by their identities.
    pub(crate) fn pages(&self) -> BTreeMap<String, ItsPage> {
        let mut known = BTreeMap::new();
        self.values.iter().for_each(|value| note(value, &mut known));
        let entries = self.entries.iter();
        entries
            .filter_map(|entry| known.get_key_value(entry.as_str()))
            .map(|(entry, page)| ((*entry).to_owned(), page.clone()))
            .collect()
    }

    /// The addresses of the pages of the entries on the site at `base`, in their order, without what is
    /// the same for the whole site, such as `/2026/12/first/`.
    pub(crate) fn addresses(&self, base: &BaseAddress) -> Vec<String> {
        let (pages, origin) = (self.pages(), base.origin());
        let pages = { self.entries.iter() }.filter_map(|entry| pages.get(entry.as_str()));
        pages
            .filter_map(|page| page.address.strip_prefix(origin.as_str()))
            .map(str::to_owned)
            .collect()
    }
}

/// The text that `value` is.
fn text(value: Option<&Value>) -> Option<&str> {
    match value {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    }
}

/// Notes the page of each item in `value` by its identity.
fn note<'a>(value: &'a Value, known: &mut BTreeMap<&'a str, ItsPage>) {
    match value {
        Value::List(items) => items.iter().for_each(|one| note(one, known)),
        Value::Fields(fields) => {
            let part = |name| text(value.part(name));
            if let (Some(identity), Some(address)) = (part("identity"), part("address")) {
                let kind = part("kind").zip(part("type"));
                let kind = kind.and_then(|(kind, of)| {
                    PageKind::parse(kind).or_else(|| PageKind::parse(&format!("{kind}:{of}")))
                });
                let address = address.to_owned();
                known.insert(identity, ItsPage { kind, address });
            }
            fields.values().for_each(|one| note(one, known));
        }
        _ => {}
    }
}
