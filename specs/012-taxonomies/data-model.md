# Data Model: Taxonomies

Every type is in the crate named, with its rules enforced by its constructor; [research](research.md)
gives the reasons.

## `domain::content`

### `TaxonomySlug`

A taxonomy's slug: a content `Slug` of at most 32 characters. `categories` and `tags` are the
built-ins' slugs. `Invalid: InvalidValue::TooLong` and the `Slug` errors.

### `Taxonomy`

| Field | Type | Rule |
|-------|------|------|
| `slug` | `TaxonomySlug` | Unique among the site's taxonomies. |
| `name` | `TermName` | As a title: 1–200 characters on one line. |
| `hierarchical` | `bool` | Built-in: `categories` true, `tags` false. Declared: default false. |
| `kinds` | `BTreeSet<ContentKind>` | Not empty. Built-ins: posts. |

`Taxonomy::categories()` and `Taxonomy::tags()` give the built-ins.

### `Taxonomies`

The site's taxonomies: the two built-ins, then up to `Taxonomies::MAX_DECLARED` (32) declared ones,
and the default category.

- `Taxonomies::new(declared: Vec<Taxonomy>, default_category: Option<TermPath>)`:
  `InvalidValue::ReservedTaxonomy { slug }` when a declared slug is `categories`, `tags`, or another
  front-matter field name (`RESERVED_FIELDS`); `InvalidValue::TooMany { max }` beyond 32.
  Two declarations cannot share a slug: they are keys of one TOML table, so a repeat is a syntax
  error.
- `get(slug)`, `iter()` (built-ins first, then by slug), `for_kind(kind)`, `default_category()`.
- `Taxonomies::default()`: the built-ins only, no default category; what a site without
  declarations has.

### `TermPath`

1–10 slugs separated by `/`, each a content `Slug`; stored in Unicode composed form. `parent()`
is the path without its last slug; `last()` is its last slug; `depth()` is its number of slugs.
`InvalidValue::TooDeep { max: 10 }` and the `Slug` errors, with the slug's position in the path.

### `TermId`

`(TaxonomySlug, TermPath)`, ordered by taxonomy then path. Displayed `categories:guides/rust`.

### `TermName`, `TermDescription`

As `ContentTitle` (1–200 characters on one line) and `Excerpt` (1–1,000 characters, line feeds
allowed, no other control characters, no surrounding whitespace).

### `Term`

| Field | Type | Rule |
|-------|------|------|
| `id` | `TermId` | |
| `name` | `TermName` | An undefined flat term's name is its last slug. |
| `description` | `Option<TermDescription>` | |
| `defined` | `bool` | Whether a definition file lists it. |

### `Details.terms`

`Assignments`: `BTreeMap<TaxonomySlug, Vec<TermPath>>`, the references as written (a one-slug
path may stand for a deeper term, R3), without empty lists. At most 100
references a taxonomy (`InvalidValue::TooMany`), none repeated (`InvalidValue::Duplicate`).
`Post::new` and `Page::new` do not check it against the site's taxonomies: that is the file check's
rule (R3).

### `TermSet` and `TermConflict`

`TermSet::check(taxonomies, definitions: Vec<(TaxonomySlug, Vec<Term>)>, items: &ContentSet)`
returns `(TermSet, Vec<TermConflict>)`, the same whatever the order of its input. Each
`TermConflict { place, reason }` has a `TermPlace` — `Definition { taxonomy, path, index }`,
`Reference { item, taxonomy, reference }`, or `DefaultCategory { path }` — and a `TermReason`:

| Reason | Of | When |
|--------|----|------|
| `DuplicateTerm { other }` | a definition | An earlier definition of the file has the same path. |
| `MissingParent { parent }` | a definition | Its parent path is not defined in the same file. |
| `NestedFlatTerm` | a definition or a reference | A path deeper than one slug in a flat taxonomy. |
| `UndefinedTerm` | a reference, or the default category | A hierarchical reference, or `site.default_category`, that names no defined term. |
| `AmbiguousTerm { paths }` | a reference | A slug that is the last slug of several terms. |
| `DuplicateAssignment { term }` | a reference | An earlier reference of the item resolves to the same term. |

The "did you mean" help of an undefined term is computed by `application` from the set's terms,
with the closeness measure it uses for settings, so `domain` needs no string-distance dependency.

The set answers `terms(taxonomy)` (path order, defined and used-but-undefined flat terms),
`item_terms(id)` (sorted, unique, default category applied), and `holding(term)` (the items under
the term or a descendant, counted once).

## `domain::configuration`

`SiteConfiguration` gains `taxonomies: Taxonomies`. Its fingerprint includes the declarations and
the default category only when present, so existing sites keep their fingerprint.

New `InvalidValue` variants: `ReservedTaxonomy { slug }`, `UnknownKind`, `TooDeep { max }`,
`Duplicate`. Each has its problem code and help text in `application::configuration`.

## `application`

### Schemas

- `SITE_SCHEMA` gains `site.default_category` (string, optional) and `taxonomies` (table, optional),
  with `taxonomies.<slug>.name`, `.hierarchical`, `.kinds`.
- `POST_SCHEMA` gains `categories` and `tags` (array of strings, optional). A declared taxonomy adds
  its field to the kinds it classifies; `docs/guide/content.md` lists the built-ins and describes the rest.
- `TERMS_SCHEMA`: `terms` (array of tables), `terms.path`, `terms.name`, `terms.description`.
- New problem codes, one for each rule:

  | Code | For |
  |------|-----|
  | `unknown-term` | `TermReason::UndefinedTerm` (for the default category, at `site.toml`'s `site.default_category`) |
  | `ambiguous-term` | `TermReason::AmbiguousTerm` |
  | `missing-parent` | `TermReason::MissingParent` |
  | `duplicate-term` | `TermReason::DuplicateTerm`, and `DuplicateAssignment` |
  | `wrong-kind` | a taxonomy field on a kind it does not classify, or a nested path in a flat taxonomy (`NestedFlatTerm`) |
  | `reserved-name` | `InvalidValue::ReservedTaxonomy` |

  The other problems (syntax, unknown settings, invalid values, too many) use the existing codes.

### Index

| Value | Change |
|-------|--------|
| `INDEX_SCHEMA_VERSION` | 3. |
| `IndexedItem` | `terms: Vec<TermId>` (sorted, unique). |
| `IndexedTerm` | New: `term: Term`, `posts: u64`, `pages: u64` (items holding it or a descendant, any status). |
| `IndexBuild` | `taxonomies: Taxonomies`. |
| `IndexRebuild::put_term` | New. |
| `ContentIndex` | `terms`, `term`, `term_items`, `filtered_posts` (contracts/library-api.md). |

### `application::visibility`

`Visitors` gains `term`, `archive`, `filtered`, `item_terms`. `taxonomy::list_terms` gives a
`TermListing { commit, moment, taxonomies: Vec<ListedTaxonomy> }`, with each
`ListedTaxonomy { taxonomy, terms: Vec<ListedTerm> }` and each
`ListedTerm { term, posts, pages, visible_posts, visible_pages }`. `ListError` gains
`OtherTaxonomies`.

## Index tables (`adapter-index`)

Until 2026-12-24. Since then these are records and lists of the index, whose fields and keys are in
specs/030-site-search/data-model.md (AD-118); what is found is the same.

| Table | Key | Value |
|-------|-----|-------|
| `TERMS` | taxonomy, path | encoded `IndexedTerm` |
| `TERM_NUMBERS` | taxonomy, path | the term's position among all terms, given at the commit |
| `ARCHIVE` | term number, kind, descending `visible_from` (posts only), path | the instant the item becomes visible, and its expanded term numbers |

The existing tables are unchanged apart from the item records' format (`RECORD_VERSION` 3).
