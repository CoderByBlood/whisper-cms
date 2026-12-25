# Research: Custom Content Types and Fields

Decisions for [plan.md](plan.md). Each records what was chosen, why, and what else was weighed.

## R1. Types are declared under `[types.<slug>]`, fields under `[fields.<kind>.<name>]`

**Decision**: `site.toml` gains two optional tables:

```toml
[types.recipes]
name = "Recipes"

[types.docs]
name = "Documentation"
hierarchical = true

[fields.recipes.servings]
type = "integer"
min = 1
max = 50
required = true
queryable = true

[fields.recipes.cuisine]
type = "choice"
values = ["thai", "french", "mexican"]
required = true
queryable = true

[fields.recipes.ingredients]
type = "text"
list = true
max_count = 100
queryable = true

[fields.posts.subtitle]
type = "text"
max_length = 200
```

- `types`: at most 32 entries. Each key is a **type slug**: 1–32 ASCII lowercase letters and
  digits, with single hyphens between them (R2). It may not be `posts`, `pages`, `taxonomies`, nor
  the slug of a taxonomy, built-in or declared. `name` is required (1–200 characters on one line);
  `hierarchical` is optional, default `false`: a type is **dated** (its items behave as posts)
  unless it is hierarchical (they behave as pages), as WordPress's `hierarchical` flag decides.
- `fields`: keyed by a kind, `posts`, `pages`, or a declared type, then by the field's name. At
  most 64 fields a kind and 8 of them queryable. A field name is 1–64 ASCII lowercase letters,
  digits, and `_`, starting with a letter: the names front matter and JSON can carry unquoted. The
  settings of a field are in [data-model.md](data-model.md) (`FieldDeclaration`).
- `site.toml` stays at schema version 1: every new setting is optional, and a file without them
  means what it meant before (as specs/012-taxonomies research R1).

**Rationale**:
- Declaring a type or field changes what front matter means, so it is configuration (Principle X),
  versioned and blue-green swapped (feature 40). Items are content.
- Tables keyed by slug and name make duplicates TOML syntax errors and put each problem at its key.
- One `fields` table for every kind, built-in or custom, gives posts and pages custom fields the
  same way as custom types, and the type declaration stays as small as a taxonomy's.
- Taxonomies already use `hierarchical`; using it for types too gives one word for one idea.

**Alternatives considered**:
- *Fields nested in each type (`[types.recipes.fields.servings]`).* Posts and pages are not
  declared, so they would need a second syntax.
- *A `shape = "dated" | "hierarchical"` setting.* A new word where WordPress and our taxonomies use
  `hierarchical`.
- *Separate files per type (`types/recipes.toml`).* Configuration is one file today; one file per
  type adds a loader, a watcher, and a swap unit for no gain.

## R2. `ContentKind` names a kind: `Post`, `Page`, or `Custom(TypeSlug)`, and stays `Copy`

**Decision**: `domain::content::ContentKind` becomes:

```rust
pub enum ContentKind { Post, Page, Custom(TypeSlug) }
```

`TypeSlug` holds at most 32 ASCII bytes inline (`[u8; 32]` and a length), so it, and the kind,
stay `Copy`, `Ord`, and `Hash`. `ContentKind::folder(&self) -> &str` is `posts`, `pages`, or the
slug; `name(&self)` is `post`, `page`, or the slug. A kind does not know whether it is dated: the
site's `ContentTypes` does (R3), and an item does by its shape (R4).

**Rationale**:
- Every query, key, and identity already carries a `ContentKind` by value (21 source files and 23
  test files). Keeping it `Copy` keeps those call sites as they are; only `match`es gain an arm.
- ASCII slugs are what portable folder names need anyway: they never differ by composed form or
  case-folding on macOS and Windows, so `content/<slug>/` is one folder everywhere.
- A slug of at most 32 bytes makes the inline copy cheap (33 bytes).

**Alternatives considered**:
- *`Custom(String)`.* Loses `Copy`: hundreds of `kind()` call sites gain `.clone()` or borrows.
- *A numbered kind (`Custom(u8)`) looked up in a registry.* Cheap, but a kind would print only
  with the registry at hand, and numbers would change when a type is declared before another.
- *Taxonomy-slug rules (any script).* Up to 128 bytes, and two spellings of one name could be two
  folders.

## R3. `ContentTypes` is the site's registry of kinds and their fields

**Decision**: `domain::content::ContentTypes` holds the built-in kinds and the declared ones, each a
`ContentType` with its kind, name, whether it is hierarchical, and its `FieldDeclaration`s in
declaration order. `SiteConfiguration::content_types()` returns it; it is built from `[types]` and
`[fields]` (R1). It answers a folder's kind, a kind's type, and the kinds of a taxonomy. It is
part of `IndexBuild`, as `Taxonomies` is, so an index built with other declarations is reported as
built from another configuration (`ListError::OtherConfiguration`, which replaces
`OtherTaxonomies`).

**Rationale**: One value answers every question the checks, the codec, the rebuild, and the queries
ask about kinds, and comparing it tells whether an index matches the configuration.

**Alternatives considered**: *Declarations kept as raw tables until use.* Every user would re-check
them.

## R4. `Post` and `Page` are the two shapes; custom items use them with their kind

**Decision**: The `Post` struct becomes the dated shape and `Page` the hierarchical shape; each
gains its `kind` (`Post::new(kind, path, details, sticky)`: `kind` is `Post` or a dated custom
type; `Page::new(kind, …)` is `Page` or a hierarchical one). `ContentItem::{Post, Page}` keep their
names, documented as "dated item" and "hierarchical item"; `ContentItem::kind()` returns the kind
the item holds. `Details` gains `fields: Fields` (R5). Every rule of posts (dates, `sticky`) and
pages (`parent`, hierarchy, visibility below a hidden parent) applies to custom items by shape,
within their own kind: a recipe's slug is unique among recipes, a doc's parent is a doc.

**Rationale**: "Treated exactly like posts and pages" (spec) is then true by construction: the
same constructors, checks, and index paths run for custom items. The shape is fixed per kind by
`ContentTypes`, so a constructor is given a kind of the right shape, checked by
`InvalidValue::WrongShape`.

**Alternatives considered**:
- *Renaming to `Dated` and `Hierarchical`.* Clearer names, but a rename of every use in every
  crate's tests, with no behavior gained; left to a later refactor if wanted.
- *A third `ContentItem::Custom` variant.* Would duplicate every post and page rule.

## R5. Field values are typed by their declaration; front matter writes them under `fields`

**Decision**: An item's custom fields are the table `fields` in its front matter (clarification 1).
`domain::content::Fields` maps each `FieldName` to a `FieldValue`, in name order:

| Field type | `type =` | Written as | `FieldValue` |
| ---------- | -------- | ---------- | ------------ |
| One-line text | `text` | a string, no line breaks or control characters | `Text` |
| Multi-line text | `long_text` | a string; line breaks allowed | `LongText` |
| Integer | `integer` | an integer | `Integer(i64)` |
| Decimal number | `decimal` | a float or an integer; finite | `Decimal(Decimal)` |
| Boolean | `boolean` | `true` or `false` | `Boolean` |
| Date | `date` | a date and time in UTC, as `date` (docs/guide/content.md#dates) | `Date(ContentDate)` |
| Choice | `choice` | one of `values` | `Choice` |
| Address | `address` | an `https://` address without credentials | `Address` |
| Media | `media` | as `featured_image` | `Media(FeaturedImage)` |
| Reference | `reference` | `<kind>/<path>`, such as `recipes/2026/soup` | `Reference(ContentId)` |

With `list = true`, the value is an array of the type, `FieldValue::List`, and an empty array is no
value. The rules a type allows are in data-model.md. `Fields` holds values as written; defaults are
applied when an item is read through its `ContentType` (`ContentType::complete`), so writing an
item back never adds its defaults to the file.

**Rationale**:
- `Decimal` is a finite `f64`: TOML and YAML floats are binary64, so no precision is lost on read,
  and it orders totally once NaN and infinities are refused.
- A reference names its kind first, so it is unambiguous whatever kinds it may point to, and reads
  as the item's file path under `content/` without `.md`.
- Line breaks separate `text` from `long_text`, as `title` and `excerpt` differ today.

**Alternatives considered**:
- *Exact decimals (text kept as written).* Ordering needs parsing anyway, and front matter floats
  are binary64 already.
- *A `url` type allowing `http://`.* `featured_image` already refuses plain HTTP; one rule for both.
- *References by path only.* Ambiguous once a field may point to two kinds.

## R6. Required fields, defaults, and declarations are checked in `domain`

**Decision**: `FieldDeclaration::new` refuses a rule the type does not have, a minimum above its
maximum, a choice list that is empty, longer than 100, or repeats a value, and a default its own
rules refuse (`InvalidValue` variants, data-model.md). `FieldDeclaration::check(&FieldValue)`
applies the type and rules to a value; `ContentType::check_fields(&Fields)` adds unknown and missing
required fields. Whether a reference's target exists, and has an allowed kind, is a rule of the
whole site, checked by `ContentSet` (`Conflict::UnknownReference`, `Conflict::ReferenceKind`).

**Rationale**: The same rules run in the admin clients (feature 47) and the server, from one pure
crate (Principle I, XV).

## R7. Content folders: `content/<type>/`; unknown folders are unexpected

**Decision**: `content/` may hold `posts/`, `pages/`, `taxonomies/`, and one folder per declared
type, named after it. Anything else is `unexpected-file`, whose help names the closest declared
type when there is one ("did you mean `recipes`? declare `[types.events]` in site.toml to add the
type"). A declared type without a folder is valid and empty.

**Rationale**: WordPress custom post types are siblings of posts and pages; folders named after the
type need no mapping. `taxonomies` is reserved as a type slug so the folders never collide.

## R8. Queryable fields are indexed in one table, keyed by value, then in the kind's order

**The layout changed on 2026-12-24** (specs/030-site-search/data-model.md, AD-118): each field has a list upwards and one
downwards. A sort or one condition reads one list; several conditions read every match (TD-57).

**Decision**: The index gains two tables (schema version 4, research R11):

- `FIELD_VALUES`: for each item visible at some moment and each of its queryable fields' values
  (each element of a list, once), the key is the kind, the field's number among its kind's
  queryable fields (one byte), the value in an order-preserving encoding, then the item's
  **order key**: for a dated kind the instant it becomes visible, newest first, then its path; for
  a hierarchical kind its path. Items without a value get one row with a "no value" marker that
  sorts after every value. The value of each row is the instant the item becomes visible and the
  encoded values of all its queryable fields.
- `KIND_ORDER`: for each item visible at some moment, by kind and order key, the same value. This
  generalizes `PLAIN_POSTS` and `STICKY_POSTS` to every dated kind (R9) and gives hierarchical kinds
  their visible order.

Value encodings: integers big-endian with the sign bit flipped; decimals by the IEEE total-order
transform; booleans one byte; dates by instant; text, choices, and references as UTF-8 followed by a
NUL, which no value holds, so text orders by code point.

A query (`FieldQuery`, data-model.md) is answered by one range scan, checking every condition
against the row's value, stopping after `offset + limit` matches:

1. sorted by a field: scan that field's rows in either direction, "no value" rows last either way;
2. else with an equality or contains condition: scan the rows of the first one's value, which are
   already in the kind's order;
3. else: scan `KIND_ORDER` for the kind.

A row's visibility is checked against the moment from its value; hidden items have no rows.

**Rationale**:
- Every answer is one scan with no per-row lookup, so the first 20 matches cost at most one pass
  over a kind's visible items, and usually far less. On 10,000 items in four kinds that is at most
  ~3,300 small rows (SC-002; the timing test measures it).
- Rows of one value are in the kind's order, so equality filters need no sort.
- Only queryable fields have rows, so a site pays for what it queries (spec Assumptions), and at
  most 8 fields bound the row value.

**Alternatives considered**:
- *Counting rows per value to scan the most selective condition first*, as filters of terms do
  (specs/012-taxonomies R7). Adds a table; a later optimization if the timing test needs it.
- *Collecting every match and sorting.* Unbounded work for the first page.
- *A general-purpose embedded query engine.* A new dependency and a second store for one feature
  (Principles III, IV).

## R9. Port methods take the kind; post- and page-only methods become kind-generic

**Decision**: `ContentIndex` methods that answered posts or pages take a `kind`:
`by_slug(kind, parent, slug)` replaces `post_by_slug` and `page_by_slug` (`parent` is `None` for a
dated kind); `newest_first(kind, offset, limit)`, `children(kind, parent)`,
`visible(moment, kind, which, offset, limit)`, and `filtered(moment, kind, terms, offset, limit)`
replace `posts_newest_first`, `children`, `visible_posts`, and `filtered_posts`. A method asked for
a kind of the other shape answers nothing. `query(moment, kind, query, offset, limit)` is new
(R8). `Visitors` keeps its post and page methods as shorthands and gains `items`, `item_by_slug`,
`query`.

**Rationale**: One method per question, whatever the kind, keeps the fake, the conformance suite,
and the adapter from growing a copy per kind, and every caller changes mechanically.

**Alternatives considered**: *Separate methods for custom kinds.* Double the port, double the
conformance suite.

## R10. Queries are checked against declarations before they reach the index

**Decision**: `Visitors::query` checks a `FieldQuery` with the kind's `ContentType`: at most 8
conditions; each on a queryable field; equality values of the field's type; `contains` only on list
fields; ranges only on integer, decimal, date, and one-line text fields and never on lists;
sorting only on a queryable field that is not a list. A refused query is `QueryError` naming the
field (spec US4 scenario 4). The port's `query` assumes a checked query and answers nothing for a
condition it cannot meet.

**Rationale**: Refusing a mistaken query with its reason, instead of answering it with nothing, is
the spec's rule; the check needs the declarations, which are the application's, not the adapter's.

**Spec wording changed by this decision**: a list field can be filtered with "contains" but not
sorted or ranged (FR-009a, US4); the spec named lists as queryable without saying which
conditions apply.

## R11. Index schema version 4; records carry the kind and the fields

**Decision**: `INDEX_SCHEMA_VERSION` becomes 4 and the record version 4: an item record stores its
kind as its folder name (so a custom kind needs no number), then its fields after its terms, each
as its name, a type tag, and the value as written (dates in UTC, as
`date` is). Decoding checks each value against the declaration in the build record; a
value it refuses is damage. Item keys become the kind's folder name, a NUL, then the path, so the
kinds no longer need numbers in any key. An index of version 3 is stale and rebuilt (IV.6).

**Rationale**: Records stay decodable only through the `domain` constructors (feature 10's R8), and
a kind written by name survives types being declared in another order.

## R12. Policy: custom items are governed as the built-in kind of their shape

**Decision**: For policy questions, an item of a dated type is a `post` and an item of a
hierarchical type a `page` (`ContentItem::item_kind()`). Roles keep their `kinds` lists.

**Rationale**: Nothing in this feature changes content through the policy; the admin client
(features 46, 47) will. Per-type permissions, as WordPress's `capability_type`, can extend
`ItemKind` later without changing what is checked today.

**Alternatives considered**: *`ItemKind::Custom(slug)` now.* A policy schema change with nothing to
enforce it yet.

## R13. `whisper type list` lists kinds and fields; `content list` gains `--type`

**Decision**: `whisper type list [--format human|json]` lists posts, pages, then the declared types
by slug, each with its name, shape, item count from the index, and its fields in declaration
order with type, list, required, default, rules, and queryable. JSON follows the JSON Schema in
`docs/schemas/content-types.schema.json`, which a test checks every output against (SC-005).
It refuses as `content list` does (stale index, other configuration). `whisper content list` lists
custom items after pages, a section per type, and `--type <kind>` lists one kind.

**Rationale**: One schema the admin editor (feature 47), extensions, and tests share.
`jsonschema` validation in tests would be a new dev-dependency; the test instead checks the output
against the schema's required keys and types with `serde_json`, and the schema file is linked from
docs/guide/usage.md.

**Alternatives considered**: *Field schemas in `whisper validate --format json`.* Mixes problems and
declarations.

## R14. Observability

**Decision**: span `whisper.type.list` with `outcome` and `types` (a count); the rebuild span gains
`custom_items` and `queryable_fields` counts. No slugs, names, paths, or values are recorded, as for
taxonomies.
