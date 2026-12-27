//! The entries of a sitemap (specs/038-sitemaps-discovery data-model.md).

use jiff::Timestamp;

use crate::configuration::InvalidValue;
use crate::content::{ContentKind, TaxonomySlug};

/// The most characters that an address in a sitemap has: the protocol wants fewer than 2,048.
pub const MAX_ENTRY_ADDRESS: usize = 2_047;

/// What an entry of a sitemap leads to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKind {
    /// The front page.
    Front,
    /// An item of a kind.
    Item(ContentKind),
    /// The listing of a kind.
    Listing(ContentKind),
    /// The archive of a term of a taxonomy.
    Term(TaxonomySlug),
    /// The archive of an author.
    Author,
    /// What an extension added.
    Added,
}

impl EntryKind {
    /// Its name for extensions.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Item(_) => "item",
            Self::Listing(_) => "listing",
            Self::Term(_) => "term",
            Self::Author => "author",
            Self::Added => "added",
        }
    }

    /// The name of the type of the items, or that of the taxonomy, if it has one.
    #[must_use]
    pub fn of(&self) -> Option<&str> {
        match self {
            Self::Item(kind) | Self::Listing(kind) => Some(kind.name()),
            Self::Term(taxonomy) => Some(taxonomy.as_str()),
            Self::Front | Self::Author | Self::Added => None,
        }
    }

    /// Whether it leads to a list of items, so that an entry can say how many there are.
    #[must_use]
    pub const fn lists(&self) -> bool {
        matches!(self, Self::Listing(_) | Self::Term(_) | Self::Author)
    }
}

/// An entry of a sitemap.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Entry {
    kind: EntryKind,
    address: String,
    changed: Option<Timestamp>,
    items: Option<u64>,
}

impl Entry {
    /// The entry of the full `address`, which leads to something of `kind` that was changed last at
    /// `changed`.
    ///
    /// ```
    /// # use domain::discovery::{Entry, EntryKind};
    /// let entry = Entry::new(EntryKind::Author, "https://example.com/author/ana/".to_owned(), None)?;
    /// assert_eq!(entry.with_items(3).items(), Some(3));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] beyond [`MAX_ENTRY_ADDRESS`] characters.
    pub fn new(
        kind: EntryKind,
        address: String,
        changed: Option<Timestamp>,
    ) -> Result<Self, InvalidValue> {
        let found = address.chars().count();
        if found > MAX_ENTRY_ADDRESS {
            Err(InvalidValue::TooLong {
                max: MAX_ENTRY_ADDRESS,
                found,
            })
        } else {
            Ok(Self {
                kind,
                address,
                changed,
                items: None,
            })
        }
    }

    /// The same entry, whose list has `items` items; unchanged when it does not lead to a list.
    #[must_use]
    pub fn with_items(self, items: u64) -> Self {
        let items = self.kind.lists().then_some(items);
        Self { items, ..self }
    }

    /// What it leads to.
    #[must_use]
    pub const fn kind(&self) -> &EntryKind {
        &self.kind
    }

    /// The full address.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    /// When what it leads to was changed last, if that is known.
    #[must_use]
    pub const fn changed(&self) -> Option<Timestamp> {
        self.changed
    }

    /// How many items its list has, if it leads to one.
    #[must_use]
    pub const fn items(&self) -> Option<u64> {
        self.items
    }
}
