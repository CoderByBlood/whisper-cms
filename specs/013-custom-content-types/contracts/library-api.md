# Library Contract: Custom Content Types and Fields

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

The public items this feature adds or changes, and the behavior their tests check. Types are in
[data-model.md](../data-model.md); decisions in [research.md](../research.md).

## `domain::content`

```rust
impl TypeSlug {
    pub const MAX: usize = 32;
    pub fn new(text: &str) -> Result<Self, InvalidValue>;
    pub fn as_str(&self) -> &str;
    pub fn is_reserved(&self) -> bool;                       // posts, pages, taxonomies, patterns
}

pub enum ContentKind { Post, Page, Custom(TypeSlug) }       // Copy, Ord, Hash
impl ContentKind {
    pub fn folder(&self) -> &str;
    pub fn name(&self) -> &str;
}

impl ContentTypes {
    pub const MAX_DECLARED: usize = 32;
    pub fn new(declared: Vec<ContentType>, posts: Vec<FieldDeclaration>,
               pages: Vec<FieldDeclaration>) -> Result<Self, InvalidValue>;
    pub fn get(&self, kind: ContentKind) -> Option<&ContentType>;
    pub fn kind_of(&self, folder: &str) -> Option<ContentKind>;
    pub fn kinds(&self) -> impl Iterator<Item = ContentKind>;   // posts, pages, then by slug
    pub fn is_hierarchical(&self, kind: ContentKind) -> Option<bool>;
}

impl ContentType {
    pub const MAX_FIELDS: usize = 64;
    pub const MAX_QUERYABLE: usize = 8;
    pub fn new(kind: ContentKind, name: TermName, hierarchical: bool,
               fields: Vec<FieldDeclaration>) -> Result<Self, InvalidValue>;
    pub fn field(&self, name: &FieldName) -> Option<&FieldDeclaration>;
    pub fn queryable(&self) -> impl Iterator<Item = (u8, &FieldDeclaration)>;
    pub fn check_fields(&self, fields: &Fields) -> Result<(), Vec<(FieldName, FieldProblem)>>;
    pub fn complete(&self, fields: &Fields) -> Fields;
}

impl FieldDeclaration {
    pub fn new(name: FieldName, field_type: FieldType, list: bool, required: bool,
               default: Option<FieldValue>, rules: FieldRules, queryable: bool,
               label: Option<TermName>) -> Result<Self, InvalidValue>;
    pub fn check(&self, value: &FieldValue) -> Result<(), FieldProblem>;
}

impl Post { pub fn new(kind: ContentKind, path: ContentPath, details: Details, sticky: bool)
    -> Result<Self, InvalidValue>; }
impl Page { pub fn new(kind: ContentKind, path: ContentPath, details: Details,
    parent: Option<ContentPath>) -> Result<Self, InvalidValue>; }
impl ContentItem {
    pub fn item_kind(&self) -> ItemKind;
    pub fn with_fields(self, fields: Fields) -> Self;
}
```

- `ContentKind` orders posts, pages, then custom kinds by slug; `TypeSlug::new` refuses non-ASCII,
  upper case, and more than 32 bytes.
- `FieldDeclaration::new` refuses every inconsistent declaration (R6); `check` accepts exactly the
  values its type and rules allow, and the property test checks that every default it accepts
  passes `check`.
- `ContentType::check_fields` reports every problem, unknown and missing fields included, in name
  order; `complete` never changes a written value.
- `ContentSet::check` reports `UnknownReference` and `ReferenceKind`; slugs and hierarchies are
  checked within each kind, never across kinds.
- Ordering of `FieldValue`s of one declaration is total and is the order the index sorts in (the
  conformance suite compares with it).

## `domain::configuration`

```rust
impl SiteConfiguration {
    pub fn content_types(&self) -> &ContentTypes;
    pub fn with_content_types(self, types: ContentTypes) -> Result<Self, InvalidValue>;
}
```

`with_content_types` refuses a type slug equal to a taxonomy's and a taxonomy whose `kinds` names
an undeclared kind (`UnknownKind`).

## `application`

```rust
pub fn validate_site(..) -> Result<SiteConfiguration, Invalid>;          // reads [types], [fields]
pub fn validate_content_file(id: &ContentId, path: &Path, bytes: &[u8],
    front_matter: &impl FrontMatter, zone: &TimeZoneName, taxonomies: &Taxonomies,
    types: &ContentTypes) -> Result<ContentFile, Invalid>;               // gains `types`
pub fn check_content(..) -> Result<CheckedContent, Invalid>;            // every kind's folder

pub const INDEX_SCHEMA_VERSION: u32 = 4;

pub trait ContentIndex {
    fn build(&self) -> &IndexBuild;
    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError>;
    fn by_slug(&self, kind: ContentKind, parent: Option<&ContentPath>, slug: &Slug)
        -> Result<Option<IndexedItem>, IndexError>;
    fn newest_first(&self, kind: ContentKind, offset: u64, limit: u64)
        -> Result<Vec<ContentId>, IndexError>;
    fn children(&self, kind: ContentKind, parent: Option<&ContentPath>)
        -> Result<Vec<ContentId>, IndexError>;
    fn visible(&self, moment: Timestamp, kind: ContentKind, which: Sticky, offset: u64,
        limit: u64) -> Result<Vec<ContentId>, IndexError>;
    fn next_change(&self, after: Timestamp) -> Result<Option<Timestamp>, IndexError>;
    fn terms(&self, taxonomy: &TaxonomySlug) -> Result<Vec<IndexedTerm>, IndexError>;
    fn term(&self, id: &TermId) -> Result<Option<IndexedTerm>, IndexError>;
    fn term_items(&self, moment: Timestamp, term: &TermId, kind: ContentKind, offset: u64,
        limit: u64) -> Result<Vec<ContentId>, IndexError>;
    fn filtered(&self, moment: Timestamp, kind: ContentKind, terms: &[TermId], offset: u64,
        limit: u64) -> Result<Vec<ContentId>, IndexError>;
    fn query(&self, moment: Timestamp, kind: ContentKind, query: &FieldQuery, offset: u64,
        limit: u64) -> Result<Vec<ContentId>, IndexError>;
}

impl<I: ContentIndex> Visitors<'_, I> {
    pub fn items(&self, kind: ContentKind, offset: u64, limit: u64)
        -> Result<Vec<ContentId>, IndexError>;
    pub fn item_by_slug(&self, kind: ContentKind, parent: Option<&ContentPath>, slug: &Slug)
        -> Result<Option<IndexedItem>, IndexError>;
    pub fn query(&self, kind: ContentKind, query: &FieldQuery, offset: u64, limit: u64)
        -> Result<Vec<ContentId>, QueryError>;
    pub fn fields(&self, id: &ContentId) -> Result<Option<Fields>, IndexError>; // defaults applied
}

pub fn list_types<S: IndexStore>(..) -> Result<TypeListing, ListError>;
pub fn list_content<S: IndexStore>(.., kind: Option<ContentKind>) -> Result<ContentListing, ListError>;
```

- Every `ContentIndex` method answers a kind of the other shape with nothing, and an undeclared
  kind with nothing.
- `query`, on a checked query: exactly the items of `kind` visible at `moment` meeting every
  condition, in the kind's order or by the sort field, ties in the kind's order, items without a
  value last in both directions, each once, paged exactly. The `index_store` conformance suite
  compares every query with a reference computed from the items, on `FakeIndexStore` and
  `SiteIndex`, with a broken fake per rule (SC-004).
- `Visitors::query` refuses a query `QueryError` names (R10) before asking the index.
- `Visitors::fields` returns the item's fields completed with defaults; hidden items are `None`.
- Existing behavior for posts and pages is unchanged: the previous suites run with
  `ContentKind::Post`/`Page` and still pass.

## `testkit`

- `FakeIndexStore` implements the new and renamed methods, with `Failure` cases as before.
- `conformance::index_store` gains custom kinds, fields, and queries; `content::sample_types`,
  `sample_custom_items`.
