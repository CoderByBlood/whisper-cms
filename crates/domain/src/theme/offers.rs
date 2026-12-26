//! The templates that a theme offers to the authors of content (specs/032-default-theme
//! contracts/configuration.md).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::configuration::InvalidValue;
use crate::content::{ContentKind, TypeSlug};
use crate::extension::ShownText;
use crate::template::TemplateName;

/// What a template is offered for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OfferedFor {
    /// Posts.
    Post,
    /// Pages.
    Page,
    /// The items of every declared type.
    Items,
    /// The items of one declared type.
    Item(TypeSlug),
}

impl OfferedFor {
    /// Reads what a manifest writes: `post`, `page`, `item`, or `item:<type>`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        let declared = |slug: &str| TypeSlug::new(slug).ok().filter(|slug| !slug.is_reserved());
        match text {
            "post" => Some(Self::Post),
            "page" => Some(Self::Page),
            "item" => Some(Self::Items),
            other => other
                .strip_prefix("item:")
                .and_then(declared)
                .map(Self::Item),
        }
        .ok_or(InvalidValue::Malformed {
            reason: "must be `post`, `page`, `item`, or `item:` and a type, such as `item:recipes`",
        })
    }

    /// Whether the items of `kind` are among it.
    fn has(self, kind: ContentKind) -> bool {
        match kind {
            ContentKind::Post => self == Self::Post,
            ContentKind::Page => self == Self::Page,
            ContentKind::Custom(slug) => self == Self::Items || self == Self::Item(slug),
        }
    }
}

impl fmt::Display for OfferedFor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Post => f.write_str("post"),
            Self::Page => f.write_str("page"),
            Self::Items => f.write_str("item"),
            Self::Item(slug) => write!(f, "item:{slug}"),
        }
    }
}

/// A template that authors can choose for an item, in its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    name: ShownText,
    kinds: BTreeSet<OfferedFor>,
}

impl Offer {
    /// An offer with the `name` that people see, for `kinds`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`] without a kind.
    pub fn new(
        name: ShownText,
        kinds: impl IntoIterator<Item = OfferedFor>,
    ) -> Result<Self, InvalidValue> {
        let kinds: BTreeSet<_> = kinds.into_iter().collect();
        if kinds.is_empty() {
            Err(InvalidValue::TooFew { min: 1 })
        } else {
            Ok(Self { name, kinds })
        }
    }

    /// The name that people see.
    #[must_use]
    pub const fn name(&self) -> &ShownText {
        &self.name
    }

    /// What it is for, in a fixed order.
    pub fn kinds(&self) -> impl Iterator<Item = OfferedFor> {
        self.kinds.iter().copied()
    }

    /// Whether it is for items of `kind`.
    #[must_use]
    pub fn is_for(&self, kind: ContentKind) -> bool {
        self.kinds.iter().any(|one| one.has(kind))
    }
}

/// The templates that a theme offers, by their names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offers(BTreeMap<TemplateName, Offer>);

impl Offers {
    /// The most templates that a theme can offer.
    pub const MAX: usize = 50;

    /// The offers `all`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`].
    pub fn new(all: BTreeMap<TemplateName, Offer>) -> Result<Self, InvalidValue> {
        if all.len() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else {
            Ok(Self(all))
        }
    }

    /// These offers of a child theme, and those of its `parent` for templates that it does not offer itself.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`].
    pub fn over(&self, parent: &Self) -> Result<Self, InvalidValue> {
        let all = parent.0.iter().chain(&self.0);
        Self::new(
            all.map(|(name, offer)| (name.clone(), offer.clone()))
                .collect(),
        )
    }

    /// Every offer, by the names of the templates.
    #[must_use]
    pub const fn all(&self) -> &BTreeMap<TemplateName, Offer> {
        &self.0
    }

    /// The templates that are offered for items of `kind`.
    pub fn for_kind(&self, kind: ContentKind) -> impl Iterator<Item = &TemplateName> {
        let all = self.0.iter();
        all.filter(move |(_, offer)| offer.is_for(kind))
            .map(|(name, _)| name)
    }

    /// Whether `template` is offered for items of `kind`.
    #[must_use]
    pub fn has(&self, template: &TemplateName, kind: ContentKind) -> bool {
        self.0.get(template).is_some_and(|offer| offer.is_for(kind))
    }
}
