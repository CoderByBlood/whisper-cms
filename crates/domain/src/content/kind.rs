//! Content types: the built-in posts and pages, and those a site declares
//! (specs/013-custom-content-types research R1–R4).

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;

use super::{ContentKind, FieldDeclaration, FieldName, FieldProblem, Fields, Slug, TermName};
use crate::address::{Segment, Structure, Token};
use crate::configuration::InvalidValue;

/// A declared content type's slug: 1–32 ASCII lowercase letters and digits with single hyphens
/// between them. It names the type's folder under `content/`, so it has one spelling on every
/// file system. Held inline, so it and [`ContentKind`] are `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeSlug {
    // The slug's bytes, then zeros. No slug holds a zero byte, so comparing the arrays compares
    // the slugs.
    bytes: [u8; TypeSlug::MAX],
    len: u8,
}

impl TypeSlug {
    /// The most characters a type slug may have.
    pub const MAX: usize = 32;

    /// The slugs no declared type may have: the built-in kinds' folders, `taxonomies`, and `patterns`.
    pub const RESERVED: [&'static str; 4] = ["posts", "pages", "taxonomies", "patterns"];

    /// Checks a type slug.
    ///
    /// ```
    /// # use domain::content::TypeSlug;
    /// assert_eq!(TypeSlug::new("recipes").map(|s| s.to_string()), Ok("recipes".to_owned()));
    /// assert!(TypeSlug::new("Recipes").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Slug::new`], [`InvalidValue::NotAscii`] for any other character than ASCII
    /// letters, digits, and hyphens, and [`InvalidValue::TooLong`] beyond 32 characters.
    pub fn new(value: &str) -> Result<Self, InvalidValue> {
        Slug::new(value).and_then(|_| {
            if !value.is_ascii() {
                Err(InvalidValue::NotAscii)
            } else if value.len() > Self::MAX {
                Err(InvalidValue::TooLong {
                    max: Self::MAX,
                    found: value.len(),
                })
            } else {
                let mut bytes = [0; Self::MAX];
                bytes
                    .iter_mut()
                    .zip(value.bytes())
                    .for_each(|(slot, byte)| *slot = byte);
                // At most 32, so it fits.
                let len = u8::try_from(value.len()).unwrap_or(u8::MAX);
                Ok(Self { bytes, len })
            }
        })
    }

    /// The slug.
    #[must_use]
    pub fn as_str(&self) -> &str {
        let bytes = self.bytes.get(..usize::from(self.len)).unwrap_or_default();
        // Built from a `&str` of ASCII characters only.
        std::str::from_utf8(bytes).unwrap_or_default()
    }

    /// Whether a declared type may not have it: one of [`TypeSlug::RESERVED`].
    #[must_use]
    pub fn is_reserved(&self) -> bool {
        Self::RESERVED.contains(&self.as_str())
    }
}

impl fmt::Display for TypeSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for TypeSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TypeSlug").field(&self.as_str()).finish()
    }
}

/// A kind of content: its kind, its name, and whether its items are hierarchical, as pages, or
/// dated, as posts.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContentType {
    kind: ContentKind,
    name: TermName,
    hierarchical: bool,
    fields: Vec<FieldDeclaration>,
    base: Option<Segment>,
    permalink: Option<Structure>,
}

impl ContentType {
    /// The type of `kind`, named `name`; its items are hierarchical, as pages, or dated, as posts.
    #[must_use]
    pub const fn new(kind: ContentKind, name: TermName, hierarchical: bool) -> Self {
        Self {
            kind,
            name,
            hierarchical,
            fields: Vec::new(),
            base: None,
            permalink: None,
        }
    }

    /// The same type with its own listing `base` and, for a dated type, its own `permalink`
    /// structure (specs/014-permalinks-url-resolution research R1).
    ///
    /// # Errors
    ///
    /// [`InvalidValue::WrongShape`] for a structure on a hierarchical type, and
    /// [`InvalidValue::BadStructure`] for a structure with `{category}`, which is for posts only.
    pub fn with_address(
        self,
        base: Option<Segment>,
        permalink: Option<Structure>,
    ) -> Result<Self, InvalidValue> {
        match &permalink {
            Some(_) if self.hierarchical => Err(InvalidValue::WrongShape { shape: "dated" }),
            Some(structure) if structure.has(Token::Category) => Err(InvalidValue::BadStructure {
                reason: format!(
                    "has `{{category}}`, which is only for posts; categories do not classify {}",
                    self.kind.folder()
                ),
            }),
            _ => Ok(Self {
                base,
                permalink,
                ..self
            }),
        }
    }

    /// Its own listing base, if it sets one.
    #[must_use]
    pub const fn base(&self) -> Option<&Segment> {
        self.base.as_ref()
    }

    /// The first segment of its addresses: its own base, or its slug.
    #[must_use]
    pub fn base_name(&self) -> &str {
        self.base
            .as_ref()
            .map_or_else(|| self.kind.folder(), Segment::as_str)
    }

    /// Its own structure, if it sets one.
    #[must_use]
    pub const fn permalink(&self) -> Option<&Structure> {
        self.permalink.as_ref()
    }

    /// The most fields a type may declare.
    pub const MAX_FIELDS: usize = 64;

    /// The most fields of a type that may be queryable.
    pub const MAX_QUERYABLE: usize = 8;

    /// The same type with `fields`, in declaration order, in place of its own.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] beyond [`ContentType::MAX_FIELDS`], [`InvalidValue::Duplicate`]
    /// for a name declared twice, and [`InvalidValue::TooManyQueryable`] beyond
    /// [`ContentType::MAX_QUERYABLE`] queryable fields.
    pub fn with_fields(self, fields: Vec<FieldDeclaration>) -> Result<Self, InvalidValue> {
        let names: BTreeSet<&FieldName> = fields.iter().map(FieldDeclaration::name).collect();
        let queryable = fields.iter().filter(|f| f.options().queryable).count();
        if fields.len() > Self::MAX_FIELDS {
            Err(InvalidValue::TooMany {
                max: Self::MAX_FIELDS,
            })
        } else if names.len() < fields.len() {
            Err(InvalidValue::Duplicate)
        } else if queryable > Self::MAX_QUERYABLE {
            Err(InvalidValue::TooManyQueryable {
                max: Self::MAX_QUERYABLE,
            })
        } else {
            Ok(Self { fields, ..self })
        }
    }

    /// Its fields, in declaration order.
    #[must_use]
    pub fn fields(&self) -> &[FieldDeclaration] {
        &self.fields
    }

    /// Its field `name`.
    #[must_use]
    pub fn field(&self, name: &FieldName) -> Option<&FieldDeclaration> {
        self.fields.iter().find(|field| field.name() == name)
    }

    /// Its queryable fields in declaration order, each with its number, 0–7.
    pub fn queryable(&self) -> impl Iterator<Item = (u8, &FieldDeclaration)> {
        self.fields
            .iter()
            .filter(|field| field.options().queryable)
            .zip(0u8..)
            .map(|(field, number)| (number, field))
    }

    /// Checks `fields` against its declarations: every value against its field, then each name
    /// it does not declare, and each required field without a value.
    ///
    /// # Errors
    ///
    /// Every problem, by field name.
    pub fn check_fields(&self, fields: &Fields) -> Result<(), Vec<(FieldName, FieldProblem)>> {
        let mut problems: Vec<(FieldName, FieldProblem)> = fields
            .iter()
            .filter_map(|(name, value)| {
                self.field(name)
                    .map_or(Some(FieldProblem::Unknown), |field| {
                        field.check(value).err()
                    })
                    .map(|problem| (name.clone(), problem))
            })
            .chain(
                self.fields
                    .iter()
                    .filter(|field| field.options().required && fields.get(field.name()).is_none())
                    .map(|field| (field.name().clone(), FieldProblem::Missing)),
            )
            .collect();
        problems.sort_by(|a, b| a.0.cmp(&b.0));
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }

    /// `fields` with the default of each field it does not give; a value it gives is kept as it
    /// is. They are copied only if a default is missing.
    #[must_use]
    pub fn complete<'a>(&self, fields: &'a Fields) -> Cow<'a, Fields> {
        let missing = self.fields.iter().filter_map(|field| {
            let default = field.options().default.as_ref()?;
            fields
                .get(field.name())
                .is_none()
                .then_some((field.name(), default))
        });
        let mut missing = missing.peekable();
        if missing.peek().is_none() {
            return Cow::Borrowed(fields);
        }
        let all = missing
            .chain(fields.iter())
            .map(|(name, value)| (name.clone(), value.clone()));
        Cow::Owned(all.collect())
    }

    fn built_in(kind: ContentKind, name: &str) -> Self {
        Self::new(kind, TermName::of_slug(name), kind == ContentKind::Page)
    }

    /// Its kind.
    #[must_use]
    pub const fn kind(&self) -> ContentKind {
        self.kind
    }

    /// Its name.
    #[must_use]
    pub const fn name(&self) -> &TermName {
        &self.name
    }

    /// Whether its items may have a parent, as pages; otherwise they are dated, as posts.
    #[must_use]
    pub const fn hierarchical(&self) -> bool {
        self.hierarchical
    }
}

/// A site's content types: posts, pages, then the declared ones by slug.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContentTypes {
    all: Vec<ContentType>,
}

impl Default for ContentTypes {
    /// Posts and pages only: a site that declares nothing.
    fn default() -> Self {
        Self {
            all: vec![
                ContentType::built_in(ContentKind::Post, "Posts"),
                ContentType::built_in(ContentKind::Page, "Pages"),
            ],
        }
    }
}

impl ContentTypes {
    /// The most types a site may declare.
    pub const MAX_DECLARED: usize = 32;

    /// Posts, pages, and `declared`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::ReservedType`] for a declared type of a built-in kind or with a reserved
    /// slug, [`InvalidValue::Duplicate`] for a slug declared twice, and [`InvalidValue::TooMany`]
    /// beyond [`ContentTypes::MAX_DECLARED`].
    pub fn new(mut declared: Vec<ContentType>) -> Result<Self, InvalidValue> {
        declared.sort_by_key(ContentType::kind);
        let slugs: BTreeSet<ContentKind> = declared.iter().map(ContentType::kind).collect();
        if let Some(reserved) = declared.iter().find(|t| match t.kind {
            ContentKind::Custom(slug) => slug.is_reserved(),
            ContentKind::Post | ContentKind::Page => true,
        }) {
            Err(InvalidValue::ReservedType {
                slug: reserved.kind.folder().to_owned(),
            })
        } else if slugs.len() < declared.len() {
            Err(InvalidValue::Duplicate)
        } else if declared.len() > Self::MAX_DECLARED {
            Err(InvalidValue::TooMany {
                max: Self::MAX_DECLARED,
            })
        } else {
            Ok(Self {
                all: Self::default().all.into_iter().chain(declared).collect(),
            })
        }
    }

    /// Every type: posts, pages, then the declared ones by slug.
    pub fn iter(&self) -> impl Iterator<Item = &ContentType> {
        self.all.iter()
    }

    /// The declared types, by slug.
    pub fn declared(&self) -> impl Iterator<Item = &ContentType> {
        self.all.iter().skip(2)
    }

    /// Every kind, in the order of [`ContentTypes::iter`].
    pub fn kinds(&self) -> impl Iterator<Item = ContentKind> {
        self.all.iter().map(ContentType::kind)
    }

    /// The type of `kind`, if the site has it.
    #[must_use]
    pub fn get(&self, kind: ContentKind) -> Option<&ContentType> {
        self.all.iter().find(|t| t.kind == kind)
    }

    /// The kind whose folder under `content/` is `folder`.
    #[must_use]
    pub fn kind_of(&self, folder: &str) -> Option<ContentKind> {
        self.kinds().find(|kind| kind.folder() == folder)
    }

    /// Whether the items of `kind` are hierarchical; `None` for a kind the site does not have.
    #[must_use]
    pub fn is_hierarchical(&self, kind: ContentKind) -> Option<bool> {
        self.get(kind).map(ContentType::hierarchical)
    }

    /// The same types with `fields` declared for `kind`, posts and pages included.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::UnknownKind`] for a kind the site does not have, or a reference field
    /// taking one; and the errors of [`ContentType::with_fields`].
    pub fn with_fields(
        self,
        kind: ContentKind,
        fields: Vec<FieldDeclaration>,
    ) -> Result<Self, InvalidValue> {
        let kinds: BTreeSet<ContentKind> = self.kinds().collect();
        let known = kinds.contains(&kind)
            && fields
                .iter()
                .all(|field| field.options().rules.kinds.is_subset(&kinds));
        if !known {
            return Err(InvalidValue::UnknownKind);
        }
        let mut fields = Some(fields);
        self.all
            .into_iter()
            .map(|declared| match fields.take_if(|_| declared.kind == kind) {
                Some(fields) => declared.with_fields(fields),
                None => Ok(declared),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(|all| Self { all })
    }
}
