//! Taxonomies: the built-in categories and tags, and those a site declares (specs/012-taxonomies
//! research R1).

use std::collections::BTreeSet;
use std::fmt;

use super::{ContentKind, Slug, TermName, TermPath};
use crate::address::Segment;
use crate::configuration::InvalidValue;

/// The front-matter fields a taxonomy may not be named after, since its slug becomes a field.
pub const RESERVED_FIELDS: [&str; 13] = [
    "title",
    "slug",
    "status",
    "author",
    "date",
    "updated",
    "excerpt",
    "featured_image",
    "gallery",
    "attachments",
    "template",
    "sticky",
    "parent",
];

/// A taxonomy's slug: a content slug of at most [`TaxonomySlug::MAX`] characters. It names the
/// front-matter field that lists an item's terms and the file that defines them.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaxonomySlug(String);

impl TaxonomySlug {
    /// The most characters a taxonomy slug may have.
    pub const MAX: usize = 32;

    /// Checks a taxonomy slug.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] beyond 32 characters, or an error of [`Slug::new`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        Slug::new(value).and_then(|slug| {
            let found = slug.as_str().chars().count();
            if found > Self::MAX {
                Err(InvalidValue::TooLong {
                    max: Self::MAX,
                    found,
                })
            } else {
                Ok(Self(slug.as_str().to_owned()))
            }
        })
    }

    /// `categories`, the built-in hierarchical taxonomy.
    #[must_use]
    pub fn categories() -> Self {
        Self("categories".to_owned())
    }

    /// `tags`, the built-in flat taxonomy.
    #[must_use]
    pub fn tags() -> Self {
        Self("tags".to_owned())
    }

    /// The slug.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether a declared taxonomy may not have it: it is a built-in taxonomy's, or one of
    /// [`RESERVED_FIELDS`].
    #[must_use]
    pub fn is_reserved(&self) -> bool {
        RESERVED_FIELDS.contains(&self.as_str())
            || *self == Self::categories()
            || *self == Self::tags()
    }
}

impl fmt::Display for TaxonomySlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A way of classifying content.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Taxonomy {
    slug: TaxonomySlug,
    name: TermName,
    hierarchical: bool,
    kinds: BTreeSet<ContentKind>,
    base: Option<Segment>,
}

impl Taxonomy {
    /// A taxonomy classifying `kinds`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`] when `kinds` is empty.
    pub fn new(
        slug: TaxonomySlug,
        name: TermName,
        hierarchical: bool,
        kinds: BTreeSet<ContentKind>,
    ) -> Result<Self, InvalidValue> {
        if kinds.is_empty() {
            Err(InvalidValue::TooFew { min: 1 })
        } else {
            Ok(Self {
                slug,
                name,
                hierarchical,
                kinds,
                base: None,
            })
        }
    }

    /// The built-in `categories`: hierarchical, for posts.
    #[must_use]
    pub fn categories() -> Self {
        Self::built_in(TaxonomySlug::categories(), "Categories", true)
    }

    /// The built-in `tags`: flat, for posts.
    #[must_use]
    pub fn tags() -> Self {
        Self::built_in(TaxonomySlug::tags(), "Tags", false)
    }

    fn built_in(slug: TaxonomySlug, name: &str, hierarchical: bool) -> Self {
        Self {
            slug,
            name: TermName::of_slug(name),
            hierarchical,
            kinds: BTreeSet::from([ContentKind::Post]),
            base: None,
        }
    }

    /// The same taxonomy with its own archive `base` (specs/014-permalinks-url-resolution research
    /// R1). The built-ins' bases are `permalinks.category_base` and `permalinks.tag_base`.
    #[must_use]
    pub fn with_base(self, base: Option<Segment>) -> Self {
        Self { base, ..self }
    }

    /// Its own archive base, if it sets one.
    #[must_use]
    pub const fn base(&self) -> Option<&Segment> {
        self.base.as_ref()
    }

    /// The first segment of its term archives, for a declared taxonomy: its own base, or its
    /// slug.
    #[must_use]
    pub fn base_name(&self) -> &str {
        self.base
            .as_ref()
            .map_or_else(|| self.slug.as_str(), Segment::as_str)
    }

    /// Its slug.
    #[must_use]
    pub const fn slug(&self) -> &TaxonomySlug {
        &self.slug
    }

    /// Its name.
    #[must_use]
    pub const fn name(&self) -> &TermName {
        &self.name
    }

    /// Whether its terms may have parents.
    #[must_use]
    pub const fn hierarchical(&self) -> bool {
        self.hierarchical
    }

    /// The kinds of content it classifies.
    #[must_use]
    pub const fn kinds(&self) -> &BTreeSet<ContentKind> {
        &self.kinds
    }

    /// Whether it classifies items of `kind`.
    #[must_use]
    pub fn classifies(&self, kind: ContentKind) -> bool {
        self.kinds.contains(&kind)
    }
}

/// A site's taxonomies: `categories` and `tags`, then the declared ones by slug; and the path of
/// the category a post without any is filed under, if any.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Taxonomies {
    all: Vec<Taxonomy>,
    default_category: Option<TermPath>,
}

impl Default for Taxonomies {
    /// The built-ins only, and no default category: a site that declares nothing.
    fn default() -> Self {
        Self {
            all: vec![Taxonomy::categories(), Taxonomy::tags()],
            default_category: None,
        }
    }
}

impl Taxonomies {
    /// The most taxonomies a site may declare.
    pub const MAX_DECLARED: usize = 32;

    /// The built-ins and `declared`, and the default category.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::ReservedTaxonomy`] for a declared slug that is a built-in's or one of
    /// [`RESERVED_FIELDS`], and [`InvalidValue::TooMany`] beyond [`Taxonomies::MAX_DECLARED`].
    pub fn new(
        mut declared: Vec<Taxonomy>,
        default_category: Option<TermPath>,
    ) -> Result<Self, InvalidValue> {
        let built_in = Self::default().all;
        if let Some(reserved) = declared.iter().find(|taxonomy| taxonomy.slug.is_reserved()) {
            Err(InvalidValue::ReservedTaxonomy {
                slug: reserved.slug.as_str().to_owned(),
            })
        } else if declared.len() > Self::MAX_DECLARED {
            Err(InvalidValue::TooMany {
                max: Self::MAX_DECLARED,
            })
        } else {
            declared.sort();
            Ok(Self {
                all: built_in.into_iter().chain(declared).collect(),
                default_category,
            })
        }
    }

    /// Every taxonomy: `categories`, `tags`, then the declared ones by slug.
    pub fn iter(&self) -> impl Iterator<Item = &Taxonomy> {
        self.all.iter()
    }

    /// The declared taxonomies, by slug.
    pub fn declared(&self) -> impl Iterator<Item = &Taxonomy> {
        self.all.iter().skip(2)
    }

    /// The taxonomies that classify `kind`, in the order of [`Taxonomies::iter`].
    pub fn for_kind(&self, kind: ContentKind) -> impl Iterator<Item = &Taxonomy> {
        self.all
            .iter()
            .filter(move |taxonomy| taxonomy.classifies(kind))
    }

    /// The taxonomy `slug`.
    #[must_use]
    pub fn get(&self, slug: &TaxonomySlug) -> Option<&Taxonomy> {
        self.all.iter().find(|taxonomy| &taxonomy.slug == slug)
    }

    /// The path of the category posts without any are filed under.
    #[must_use]
    pub const fn default_category(&self) -> Option<&TermPath> {
        self.default_category.as_ref()
    }
}
