# Data Model: Custom Content Types and Fields

Types this feature adds or changes, by crate. Rules are enforced by the constructors named; every
type holds only valid values. Decisions are in [research.md](research.md).

## `domain::content`

### `TypeSlug` (new)

A declared type's slug: 1–32 ASCII lowercase letters and digits, single hyphens between them
(R2). `Copy`, `Ord`, `Hash`; held inline.

- `TypeSlug::new(&str) -> Result<Self, InvalidValue>`: `TooLong { max: 32, .. }`, `Empty`,
  `NotAscii`, or the hyphen errors of `Slug::new`.
- `TypeSlug::is_reserved(&self) -> bool`: `posts`, `pages`, `taxonomies`.
- `as_str(&self) -> &str`.

### `ContentKind` (changed)

`Post | Page | Custom(TypeSlug)`; still `Copy`, ordered posts, pages, then custom by slug.

- `folder(&self) -> &str`, `name(&self) -> &str` (no longer `const`, no longer `'static`).
- `ContentKind::ALL` is removed: the kinds of a site are `ContentTypes::kinds()`.
- `from_folder(&str) -> Option<Self>` is removed: `ContentTypes::kind_of(&str)`.
- `From<ContentKind> for ItemKind` is removed: `ContentItem::item_kind()` (R12).

### `ContentType` (new)

| Field | Type | Rule |
| ----- | ---- | ---- |
| `kind` | `ContentKind` | Built-in or declared. |
| `name` | `TermName` | 1–200 characters on one line; `Posts` and `Pages` for the built-ins. |
| `hierarchical` | `bool` | `false` for posts, `true` for pages. |
| `fields` | `Vec<FieldDeclaration>` | At most 64, names unique, at most 8 queryable. |

- `ContentType::new(kind, name, hierarchical, fields) -> Result<Self, InvalidValue>`:
  `TooMany { max: 64 }`, `TooManyQueryable { max: 8 }`, `Duplicate` (field name).
- `field(&self, &FieldName) -> Option<&FieldDeclaration>`; `queryable(&self)` in declaration order,
  with their numbers (0–7).
- `check_fields(&self, &Fields) -> Result<(), Vec<(FieldName, FieldProblem)>>`: every value against
  its declaration, unknown names (`FieldProblem::Unknown`), missing required fields
  (`FieldProblem::Missing`).
- `complete(&self, &Fields) -> Fields`: the values with each missing field's default added.

### `ContentTypes` (new)

The site's kinds: posts, pages, and up to 32 declared types.

- `ContentTypes::new(declared: Vec<ContentType>, posts: Vec<FieldDeclaration>,
  pages: Vec<FieldDeclaration>) -> Result<Self, InvalidValue>`: `TooMany { max: 32 }`, `Reserved`
  (a reserved slug).
- `Default`: posts and pages without fields.
- `get(&self, ContentKind) -> Option<&ContentType>`, `kind_of(&self, folder: &str) ->
  Option<ContentKind>`, `kinds(&self) -> impl Iterator<Item = ContentKind>` (posts, pages, then by
  slug), `is_hierarchical(&self, ContentKind) -> Option<bool>`.
- Checked against `Taxonomies` by `SiteConfiguration`: a type slug may not equal a taxonomy slug
  (`InvalidValue::Reserved`), and a taxonomy's `kinds` may name only declared kinds.

### `FieldName` (new)

1–64 ASCII lowercase letters, digits, and `_`, starting with a letter. `InvalidValue::FieldName`.

### `FieldType` (new)

`Text | LongText | Integer | Decimal | Boolean | Date | Choice | Address | Media | Reference`, with
`as_str` (`text`, `long_text`, …) and `parse`.

### `FieldRules` (new)

| Rule | Setting | Types | Bounds |
| ---- | ------- | ----- | ------ |
| `min_length`, `max_length` | `min_length`, `max_length` | text, long text | 1–10,000; default max 10,000 |
| `min`, `max` | `min`, `max` | integer, decimal, date | of the field's type |
| `values` | `values` | choice (required) | 1–100 unique strings, each 1–200 characters on one line |
| `kinds` | `kinds` | reference (required) | a non-empty list of declared kinds |
| `min_count`, `max_count` | `min_count`, `max_count` | any field with `list = true` | 1–1,000; default max 1,000 |

### `FieldDeclaration` (new)

| Field | Setting | Type | Default |
| ----- | ------- | ---- | ------- |
| `name` | the key | `FieldName` | — |
| `field_type` | `type` | `FieldType` | required |
| `list` | `list` | `bool` | `false` |
| `required` | `required` | `bool` | `false` |
| `default` | `default` | `Option<FieldValue>` | none; not with `required` |
| `rules` | see `FieldRules` | `FieldRules` | — |
| `queryable` | `queryable` | `bool` | `false`; not for `long_text`, `address`, `media` |
| `label` | `label` | `Option<TermName>` | the key; the label editors show |

- `FieldDeclaration::new(..) -> Result<Self, InvalidValue>`: `RuleNotAllowed { rule, field_type }`,
  `MinAboveMax`, `TooFew`/`TooMany`/`Duplicate` (choice values), `DefaultRefused`,
  `RequiredWithDefault`, `NotQueryable { field_type }`.
- `check(&self, &FieldValue) -> Result<(), FieldProblem>`: `WrongType { expected }`,
  `TooShort`/`TooLong`, `BelowMin`/`AboveMax`, `NotAChoice { values }`, `TooFewEntries`/
  `TooManyEntries`, `Duplicate` (in a list), `ReferenceKind { allowed }`, or the errors of the
  value's own constructor.

### `FieldValue` (new)

`Text(FieldText) | LongText(FieldText) | Integer(i64) | Decimal(Decimal) | Boolean(bool) |
Date(ContentDate) | Choice(String) | Address(HttpsAddress) | Media(FeaturedImage) |
Reference(ContentId) | List(Vec<FieldValue>)`. `Decimal` is a finite `f64` with a total order.
`FieldText` is 1–10,000 characters, without control characters other than line breaks.

### `Fields` (new)

`BTreeMap<FieldName, FieldValue>`, as written (no defaults). `Details.fields: Fields`.

### `Post`, `Page`, `ContentItem` (changed)

- `Post::new(kind, path, details, sticky)`, `Page::new(kind, path, details, parent)`:
  `InvalidValue::WrongShape` when `kind` is `Page` for a post, `Post` for a page; for custom kinds
  the shape is checked by the caller against `ContentTypes` (R4).
- `ContentItem::kind()` returns the held kind; `item_kind() -> ItemKind` (R12);
  `with_fields(Fields) -> Self`.

### `ContentSet` (changed)

Slugs, parents, cycles, and depth per kind. New conflicts: `UnknownReference { field, target }`,
`ReferenceKind { field, target, allowed }`.

## `domain::configuration`

- `SiteConfiguration::content_types() -> &ContentTypes`, `with_content_types(ContentTypes)`; the
  fingerprint covers them; a site without `[types]` and `[fields]` fingerprints as before.
- New `InvalidValue` variants: `NotAscii`, `FieldName`, `WrongShape`, `TooManyQueryable`,
  `RuleNotAllowed`, `MinAboveMax`, `DefaultRefused`, `RequiredWithDefault`, `NotQueryable`,
  `UnknownKind`.

## `application`

### Schemas

- `SITE_SCHEMA` gains `types` and `fields`; `TYPE_SCHEMA` and `FIELD_SCHEMA` (as data, documented
  in docs/guide/configuration.md, checked by a docs test).
- `POST_SCHEMA` and `PAGE_SCHEMA` gain `fields` (table). A custom type's schema is its shape's.
- New problem codes: `unknown-reference`; `reserved-name` covers type slugs; field values use
  `wrong-type`, `invalid-value`, `missing-setting`, `unknown-setting`.

### Index (schema version 4)

- `IndexBuild` gains `types: ContentTypes` and `custom: BTreeMap<TypeSlug, u64>` (items per custom
  type).
- `IndexedTerm` gains `custom: BTreeMap<TypeSlug, u64>`.
- `FieldQuery { conditions: Vec<Condition>, sort: Option<(FieldName, Direction)> }`;
  `Condition { field: FieldName, test: Test }`; `Test = Equals(FieldValue) | Contains(FieldValue) |
  Between { from: Option<FieldValue>, to: Option<FieldValue> }` (inclusive); `Direction =
  Ascending | Descending`.
- `QueryError`: `TooManyConditions { max: 8 }`, `UnknownField`, `NotQueryable`, `WrongValue {
  expected }`, `NotAList`, `IsAList`, `NoRange { field_type }`, `UnknownKind`.

### Visibility

- `ListedItem` gains `kind`; `ContentListing` lists custom kinds after pages.
- `TypeListing { types: Vec<ListedType> }`, `ListedType { content_type, items }`; `list_types`.
- `ListError::OtherTaxonomies` becomes `OtherConfiguration`.

## `adapter-index` tables

Until 2026-12-24. Since then these are records and lists of the index, whose fields and keys are in
specs/030-site-search/data-model.md (AD-118); what is found is the same.

| Table | Key | Value |
| ----- | --- | ----- |
| `items` (changed) | kind folder, NUL, path | record (version 4) |
| `slugs` (replaces `post_slugs`, `page_slugs`) | kind, NUL, parent path, NUL, slug | path |
| `by_date` (replaces `posts_by_date`) | kind, NUL, date key | path |
| `sticky`, `kind_order` (replace `sticky_posts`, `plain_posts`) | kind, NUL, order key | visible instant, queryable values |
| `field_values` (new) | kind, NUL, field number, value, order key | visible instant, queryable values |
| `archive` (changed) | term number, kind, NUL, order key | as before |
| `schedule`, `terms`, `term_numbers`, `build` | as before, item keys by kind name | as before |
