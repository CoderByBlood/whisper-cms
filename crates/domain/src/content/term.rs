//! Terms: their paths, identities, names, and descriptions (specs/012-taxonomies data-model.md).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use unicode_normalization::UnicodeNormalization;

use super::{ContentTitle, Excerpt, Slug, TaxonomySlug};
use crate::configuration::InvalidValue;

/// A term's path within its taxonomy: 1 to [`TermPath::MAX_DEPTH`] slugs separated by `/`, such
/// as `guides/rust`, in Unicode composed form. The path without its last slug is its parent's.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TermPath(String);

impl TermPath {
    /// The most slugs a path may have.
    pub const MAX_DEPTH: usize = 10;

    /// Checks a path and puts it in composed form.
    ///
    /// ```
    /// # use domain::content::TermPath;
    /// assert_eq!(TermPath::new("guides/rust").map(|p| p.depth()), Ok(2));
    /// assert!(TermPath::new("Guides").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooDeep`], or an error of [`Slug::new`] for the
    /// first slug that is not one ([`InvalidValue::Slug`] for an empty one, as in `a//b`).
    pub fn new(value: &str) -> Result<Self, InvalidValue> {
        // ASCII is always in composed form, and a rebuild checks every path several times.
        let composed: String = if value.is_ascii() {
            value.to_owned()
        } else {
            value.nfc().collect()
        };
        if composed.is_empty() {
            Err(InvalidValue::Empty)
        } else if composed.split('/').count() > Self::MAX_DEPTH {
            Err(InvalidValue::TooDeep {
                max: Self::MAX_DEPTH,
            })
        } else {
            composed
                .split('/')
                // An empty slug between slashes is a badly formed path, not an empty value.
                .try_for_each(|slug| {
                    Slug::check(slug).map_err(|error| match error {
                        InvalidValue::Empty => InvalidValue::Slug { suggestion: None },
                        other => other,
                    })
                })
                .map(|()| Self(composed))
        }
    }

    /// The path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// How many slugs it has: 1 for a top term.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.0.split('/').count()
    }

    /// Its last slug.
    #[must_use]
    pub fn last(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }

    /// The parent term's path; `None` for a top term.
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        self.0
            .rsplit_once('/')
            .map(|(parent, _)| Self(parent.to_owned()))
    }

    /// Its path and those of the terms above it, itself first.
    pub fn with_ancestors(&self) -> impl Iterator<Item = &str> {
        std::iter::successors(Some(self.as_str()), |path| {
            path.rsplit_once('/').map(|(parent, _)| parent)
        })
    }

    /// The path `path`, one [`TermPath::with_ancestors`] gave.
    #[must_use]
    pub fn of_ancestor(path: &str) -> Self {
        Self(path.to_owned())
    }

    /// Whether it is `ancestor` or below it.
    #[must_use]
    pub fn is_within(&self, ancestor: &Self) -> bool {
        self.0
            .strip_prefix(&ancestor.0)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

impl fmt::Display for TermPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A term's identity: its taxonomy and its path. Ordered by taxonomy, then path, so a
/// taxonomy's terms come with every parent before its children.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TermId {
    taxonomy: TaxonomySlug,
    path: TermPath,
}

impl TermId {
    /// The term at `path` in `taxonomy`.
    #[must_use]
    pub const fn new(taxonomy: TaxonomySlug, path: TermPath) -> Self {
        Self { taxonomy, path }
    }

    /// Its taxonomy.
    #[must_use]
    pub const fn taxonomy(&self) -> &TaxonomySlug {
        &self.taxonomy
    }

    /// Its path.
    #[must_use]
    pub const fn path(&self) -> &TermPath {
        &self.path
    }
}

impl fmt::Display for TermId {
    /// `taxonomy:path`, such as `categories:guides/rust`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.taxonomy, self.path)
    }
}

/// The name of a term or a taxonomy: as an item's title, 1–200 characters on one line.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TermName(String);

impl TermName {
    /// Checks a name.
    ///
    /// # Errors
    ///
    /// The errors of [`ContentTitle::new`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        ContentTitle::new(value).map(|title| Self(title.as_str().to_owned()))
    }

    /// The name of a term that has none but its slug. A slug is always a valid name.
    pub(crate) fn of_slug(slug: &str) -> Self {
        Self(slug.to_owned())
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A term's description: as an excerpt, 1–1,000 characters of plain text, line feeds allowed.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TermDescription(String);

impl TermDescription {
    /// Checks a description; surrounding whitespace is removed and Windows line endings become
    /// line feeds.
    ///
    /// # Errors
    ///
    /// The errors of [`Excerpt::new`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        Excerpt::new(value).map(|excerpt| Self(excerpt.as_str().to_owned()))
    }

    /// The description.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One term of a taxonomy: defined in its taxonomy's file, or, in a flat taxonomy, only used by
/// items, and then named by its slug.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Term {
    id: TermId,
    name: TermName,
    description: Option<TermDescription>,
    defined: bool,
}

impl Term {
    /// A term defined in its taxonomy's file.
    #[must_use]
    pub const fn defined(id: TermId, name: TermName, description: Option<TermDescription>) -> Self {
        Self {
            id,
            name,
            description,
            defined: true,
        }
    }

    /// A term no file defines, named by its last slug.
    #[must_use]
    pub fn undefined(id: TermId) -> Self {
        let name = TermName::of_slug(id.path().last());
        Self {
            id,
            name,
            description: None,
            defined: false,
        }
    }

    /// Its identity.
    #[must_use]
    pub const fn id(&self) -> &TermId {
        &self.id
    }

    /// Its name.
    #[must_use]
    pub const fn name(&self) -> &TermName {
        &self.name
    }

    /// Its description, if any.
    #[must_use]
    pub const fn description(&self) -> Option<&TermDescription> {
        self.description.as_ref()
    }

    /// Whether a file defines it.
    #[must_use]
    pub const fn is_defined(&self) -> bool {
        self.defined
    }
}

/// The terms an item lists in its front matter, by taxonomy, as written: a slug may stand for a
/// deeper term (specs/012-taxonomies research R3). Taxonomies with no terms are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Assignments(BTreeMap<TaxonomySlug, Vec<TermPath>>);

impl Assignments {
    /// The most terms an item may list in one taxonomy.
    pub const MAX_TERMS: usize = 100;

    /// The same assignments with `terms` listed in `taxonomy`, replacing any listed before; an
    /// empty list removes the taxonomy.
    ///
    /// ```
    /// # use domain::content::{Assignments, TaxonomySlug, TermPath};
    /// # fn main() -> Result<(), domain::configuration::InvalidValue> {
    /// let terms = Assignments::default().with(TaxonomySlug::tags(), vec![TermPath::new("rust")?])?;
    /// assert_eq!(terms.get(&TaxonomySlug::tags()).len(), 1);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] beyond [`Assignments::MAX_TERMS`], and
    /// [`InvalidValue::Duplicate`] when a path is listed twice.
    pub fn with(
        mut self,
        taxonomy: TaxonomySlug,
        terms: Vec<TermPath>,
    ) -> Result<Self, InvalidValue> {
        let unique: BTreeSet<&TermPath> = terms.iter().collect();
        if terms.len() > Self::MAX_TERMS {
            Err(InvalidValue::TooMany {
                max: Self::MAX_TERMS,
            })
        } else if unique.len() < terms.len() {
            Err(InvalidValue::Duplicate)
        } else {
            if terms.is_empty() {
                self.0.remove(&taxonomy);
            } else {
                self.0.insert(taxonomy, terms);
            }
            Ok(self)
        }
    }

    /// The terms listed in `taxonomy`, in the order written; empty when there are none.
    #[must_use]
    pub fn get(&self, taxonomy: &TaxonomySlug) -> &[TermPath] {
        self.0.get(taxonomy).map_or(&[], Vec::as_slice)
    }

    /// Each taxonomy with terms, by slug, and its terms in the order written.
    pub fn iter(&self) -> impl Iterator<Item = (&TaxonomySlug, &[TermPath])> {
        self.0
            .iter()
            .map(|(taxonomy, terms)| (taxonomy, terms.as_slice()))
    }

    /// Whether no taxonomy has terms.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
