# Feature Specification: Custom Content Types and Fields

**Feature Branch**: `013-custom-content-types`

**Created**: 2026-12-18

**Status**: Draft

**Input**: User description: "Feature 13. Custom content types and fields. Let site configuration
declare additional content types and typed custom fields with validation rules. This covers
WordPress custom post types and custom meta fields. Ingestion, indexing, and validation treat
custom types exactly like posts and pages."

## Clarifications

### Session 2026-12-18

- Q: Are custom fields top-level front-matter fields or grouped under one table? → A: Grouped under
  one table, `fields` (`[fields]` in TOML, `fields:` in YAML), so a custom field's name can never
  clash with a built-in field or a taxonomy, now or when later features add fields.
- Q: Must visitors' answers filter or sort a type's items by a custom field's value? → A: Yes, both:
  equality and range filters, and sorting by a field, as WordPress's meta queries do.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Declaring a custom content type (Priority: P1)

A site owner declares a content type of their own in the site configuration, such as `recipes`
(dated, like posts) or `docs` (a hierarchy, like pages), with a name. Authors then write its items
as Markdown files with front matter in the type's own folder under `content/`, exactly as they
write posts and pages, and `whisper validate` checks them with the same rules.

**Why this priority**: Custom post types are how WordPress sites model anything that is not a blog
post or a page (products, events, recipes, documentation), and every later feature that lists,
routes, or renders content must know about them.

**Independent Test**: Declare a dated and a hierarchical custom type, commit items of each, and run
`whisper validate`, `whisper rebuild-index`, and `whisper content list`.

**Acceptance Scenarios**:

1. **Given** a declared dated type `recipes` and the file `content/recipes/2026/soup.md` with a
   title, author, status, and date, **When** the content is checked, **Then** it is valid and is
   the `recipes` item `2026/soup`.
2. **Given** a declared hierarchical type `docs` with items `docs/install` and `docs/install/linux`
   whose `parent` is `install`, **When** the content is checked, **Then** both are valid and the
   second is below the first, with the same hierarchy rules as pages.
3. **Given** a folder `content/events/` when no type `events` is declared, **When** the content is
   checked, **Then** it is reported as an unexpected folder, with the closest declared type as the
   fix.
4. **Given** a declaration whose slug is `posts`, `pages`, `taxonomies`, `patterns`, or not a valid slug,
   **When** the configuration is checked, **Then** it is refused with its place in `site.toml`.
5. **Given** a `sticky` field on an item of a hierarchical type, or `parent` on an item of a dated
   type, **When** the content is checked, **Then** the problem says which kind of type has the
   field, as for posts and pages.

---

### User Story 2 - Typed custom fields with validation rules (Priority: P1)

A site owner declares typed custom fields for posts, pages, or any custom type, such as a
`servings` integer from 1 to 50 and a required `cuisine` choice for recipes. Authors fill them in
front matter; `whisper validate` refuses a missing required field, a value of the wrong type, or a
value its rules refuse, with the file, line, column, and fix.

**Why this priority**: Typed fields are what make a custom type more than a folder, and they are
WordPress's custom meta fields; the admin editor (feature 47) generates its forms from them.

**Independent Test**: Declare fields of every field type with every rule, and check a catalogue of
valid and invalid front matter in TOML and YAML.

**Acceptance Scenarios**:

1. **Given** `servings`, an integer from 1 to 50, **When** a recipe gives `servings = 4`, **Then**
   it is valid; **When** it gives `servings = 0` or `servings = "four"`, **Then** the problem names
   the field, the rule, and the allowed range or type.
2. **Given** a required field `cuisine`, **When** a recipe leaves it out, **Then** the problem is a
   missing field at the front matter; **Given** a field with a default, **When** an item leaves it
   out, **Then** the item has the default.
3. **Given** a choice field with the values `starter`, `main`, and `dessert`, **When** an item gives
   `course = "snack"`, **Then** the problem lists the allowed values.
4. **Given** a field declared for recipes only, **When** a post uses it, **Then** it is reported as
   an unknown field, with the closest field the post does have.
5. **Given** a field declaration with an unknown field type, a minimum above its maximum, or a
   default its own rules refuse, **When** the configuration is checked, **Then** it is refused with
   its place in `site.toml`. A field may share its name with a built-in field or a taxonomy, since
   custom fields are written under `fields` (clarification 1).
6. **Given** custom fields written in TOML and the same values in YAML, **When** both are checked,
   **Then** they give the same values and the same problems.
7. **Given** custom fields written under `fields` (`[fields]` with `servings = 4` in TOML,
   `fields:` with `servings: 4` in YAML), **When** the content is checked, **Then** they are the
   item's custom fields; **Given** `servings = 4` at the top level, **Then** it is an unknown field,
   with the fix to move it under `fields`.

---

### User Story 3 - Custom types in the index and in visitors' answers (Priority: P1)

The index holds the items of every custom type with their fields, and answers for them what it
answers for posts and pages: an item by its type and path, a dated type's visible items newest
first, a hierarchical type's items by path, each term's archive (feature 12), and the visibility
rules of feature 11.

**Why this priority**: "Treated exactly like posts and pages" is the feature's promise; routing
(feature 14), rendering, feeds, and search all read the index.

**Independent Test**: Index a site with items of several custom types in every publishing status,
and ask for each listing and item at fixed moments, comparing with a reference computed from the
files.

**Acceptance Scenarios**:

1. **Given** recipes with dates and statuses of every kind, **When** the visible recipes are asked
   for at a moment, **Then** exactly the visible ones are returned, newest first, in windows of any
   size, and no post or item of another type is among them.
2. **Given** a recipe with custom fields, **When** it is looked up, **Then** its fields are returned
   with their declared types and values, defaults included.
3. **Given** a custom taxonomy declared for `recipes`, **When** a recipe lists its terms, **Then**
   the recipe is in each term's archive, after posts, as pages are.
4. **Given** an index built before custom types existed, **When** it is opened, **Then** it is
   reported as stale and rebuilt, as for every schema change.

---

### User Story 4 - Filtering and sorting by custom fields (Priority: P2)

A visitor narrows a type's listing by its fields' values, such as recipes whose `cuisine` is
`thai` and whose `minutes` are at most 30, and sorts it by a field, such as by `minutes`, fewest
first, as a theme's filter or WordPress's meta queries ask.

**Why this priority**: Field queries are what custom fields are most used for on WordPress sites
(event dates, product prices, ratings), but listings and lookups serve most sites first.

**Independent Test**: Ask for a type's visible items under combinations of equality and range
conditions, sorted by each queryable field both ways, at fixed moments, and compare with a
reference computed from every item.

**Acceptance Scenarios**:

1. **Given** recipes with `cuisine` and `minutes` declared queryable, **When** the visible recipes
   whose `cuisine` is `thai` and whose `minutes` are from 10 to 30 are asked for, **Then** exactly
   those are returned, in the type's usual order, in windows of any size.
2. **Given** the same recipes, **When** they are asked for sorted by `minutes`, ascending or
   descending, **Then** they come in that order, ties in the type's usual order, and items without
   a value last either way.
3. **Given** a list field such as `ingredients`, **When** the items whose list contains `rice` are
   asked for, **Then** each item holding it is returned once.
4. **Given** a field not declared queryable, or a condition whose value does not fit the field's
   type, **When** it is used in a query, **Then** the query is refused with a message naming the
   field, never an empty answer that hides the mistake.
5. **Given** hidden recipes that match, **When** any filter is asked for, **Then** they are in no
   answer and no count.

---

### User Story 5 - Seeing a site's types and their schemas (Priority: P3)

An administrator lists the site's content types, built-in and custom, with their fields, each
field's type and rules, and how many items each type has, in human form or as JSON that the admin
client (feature 47) and extensions can use to build forms.

**Why this priority**: It makes declarations checkable by hand and gives later features one
published schema, but a site works without it.

**Independent Test**: Run the new listing command on a site with every field type and rule, in
human and JSON form, and check the JSON against its published schema.

**Acceptance Scenarios**:

1. **Given** a valid configuration, **When** the types are listed, **Then** posts, pages, and every
   custom type appear with their fields in declaration order, each with its type, rules, and
   default.
2. **Given** a configuration with problems, **When** the types are listed, **Then** the command
   refuses with the problems, as `whisper validate` reports them.

---

### Edge Cases

- A declared custom type with no folder or no items: valid; its listings are empty.
- A custom type removed from `site.toml` while its folder still holds items: the folder is
  unexpected, with the fix.
- A custom field removed while items still use it: each use is an unknown field.
- A required field added while existing items lack it: a missing field at each item, unless it has
  a default.
- Two items of one dated type with the same slug, or two items of one hierarchical type with the
  same parent and slug: refused, as for posts and pages. The same slug in two types: allowed.
- Paths that differ only in capitals or composed form, across all of a type's folder: refused.
- An empty list for a list field (`ingredients = []`): the same as no value, so a required list
  field needs at least one entry.
- A text field with any Unicode text; control characters other than line breaks in a one-line
  field: refused.
- A date field: written and interpreted as `date` is (docs/guide/content.md#dates).
- A reference field naming an item that does not exist or has the wrong type: refused at the field.
- A choice field's values that are not unique, or more than the limit: refused at the declaration.
- A custom type's items under a taxonomy declared for other kinds only: refused, as for pages.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A site MAY declare up to 32 custom content types in its site configuration, each with
  a slug, a name, and whether it is **dated** (its items behave as posts: a date, `sticky`, listed
  newest first) or **hierarchical** (its items behave as pages: a `parent`, listed by path). A
  type's slug may not be `posts`, `pages`, `taxonomies`, `patterns` (since 2026-12-26, feature 36,
  AD-148), or a taxonomy's slug, and is 1–32 ASCII
  lowercase letters and digits with single hyphens between them, so its folder has one spelling on
  every file system.
- **FR-002**: A custom type's items are Markdown files with front matter in `content/<slug>/`, in
  folders as deep as allowed for posts and pages; an item is known by its type and its path in that
  folder. Every rule of docs/guide/content.md for files, front matter, identity, status, dates, slugs,
  and hierarchy applies to custom types exactly as to the built-in kind they behave like.
- **FR-003**: A site MAY declare custom fields for posts, pages, and each custom type: up to 64 per
  kind, each with a name, a field type, whether it is required, an optional default, and the rules
  its type allows.
- **FR-004**: The field types are: one-line text, multi-line text, integer, decimal number,
  boolean, date, choice (one of up to 100 declared values), address (`https://`), media (a path
  inside `media/`, an `https://` address, or a medium of a library, and for a picture a text or
  `decorative`, as `featured_image`; changed on 2026-12-26 by feature 37, AD-149 and AD-151), and reference (the path of an
  item of a named kind). Any field MAY be a list of its type. An item writes its custom fields
  under one front-matter table, `fields`; a custom field anywhere else is an unknown field.
- **FR-005**: The rules are: minimum and maximum length for text (at most 10,000 characters),
  minimum and maximum value for numbers and dates, minimum and maximum count for lists (at most
  1,000 entries), and the allowed kinds for references. A rule a field type does not have, a
  minimum above its maximum, or a default the field's own rules refuse is a configuration problem.
- **FR-006**: `whisper validate` and `whisper rebuild-index` check every custom-type item and every
  custom field, and report each problem with its file, line, column, field, and fix, as content
  problems are reported today, including unknown fields, missing required fields, wrong types,
  refused values, and references to missing items.
- **FR-007**: Custom taxonomies (feature 12) MAY classify custom types: a taxonomy's `kinds` may name
  any declared custom type, and a custom type's items list terms as posts and pages do.
- **FR-008**: The content index holds every item of every custom type with its custom fields, and
  the custom fields of posts and pages, from the commit it was built from and nothing else
  (Principle IV); a rebuild from one commit answers every query the same whatever the index held
  before.
- **FR-009**: The index answers, for each custom type, an item by its path; for a dated type, its
  visible items at a moment newest first, sticky first in the main listing, in windows of any
  offset and size; for a hierarchical type, its items by path and parent; and each item's custom
  fields with their declared types, defaults applied.
- **FR-009a**: A field MAY be declared **queryable**, up to 8 per kind; lists, one-line text,
  integers, decimals, booleans, dates, choices, and references may be, multi-line text, addresses,
  and media may not. For any kind at a moment, the index answers its visible items that meet up to
  8 conditions together, each on a queryable field: equal to a value, contains a value (for a
  list), or within a range (for integers, decimals, dates, and one-line text by code point; never
  for a list), in the kind's usual order or sorted by one queryable field that is not a list,
  ascending or descending, with ties in the usual order and items
  without a value last, in windows of any offset and size. A condition on a field that is not
  queryable, or a value that does not fit the field's type, is refused with the field named.
- **FR-010**: Hidden items of custom types (feature 11) are in no visitor answer, exactly as hidden
  posts and pages.
- **FR-011**: `whisper content list` lists the items of every custom type with their status and
  visibility, and accepts a filter by type.
- **FR-012**: A new command lists the site's content types and their field schemas, in human form
  and as JSON with a published schema, with the same refusals and exit statuses as the other
  listing commands.
- **FR-013**: `docs/guide/content.md` and `docs/guide/configuration.md` document custom types, field
  declarations, field types and rules, and every new problem; `docs/guide/usage.md` documents the new and
  changed commands.

### Key Entities

- **Content Type**: A kind of content: its slug, name, whether it is dated or hierarchical, and its
  fields. Posts and pages are the built-in types; others are declared in the site configuration.
- **Field Declaration**: A custom field of a content type: its name, field type, whether it is a
  list, whether it is required, its default, and its rules.
- **Field Value**: An item's value for a field, typed by its declaration, or the default.
- **Custom Item**: An item of a custom type, known by its type and its path in the type's folder.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every problem in a defect catalogue covering each rule of FR-001 to FR-006, in TOML
  and YAML, is reported at the right file, line, and column with a fix, and valid sites report none.
- **SC-002**: On a site of 10,000 items spread over posts and three custom types, each with 10
  custom fields, the first 20 visible items of any type, or one item with its fields, are answered
  within 10 ms on the 2 GHz 4-core baseline, as one lookup is (feature 10's SC-002); so are the
  first 20 visible items of a type under any filter of up to 3 conditions, or sorted by any
  queryable field.
- **SC-003**: Declaring custom fields on that site, 4 of them queryable per kind, makes a full index
  rebuild take at most 25 % longer than the same items without custom fields.
- **SC-004**: For every tested site, each custom type's answers, and every filter and sort, equal
  those computed from its files by a reference, in 100 % of tested cases, and paging through any of
  them returns every visible item exactly once, in order, and no hidden item.
- **SC-005**: The JSON listing of types validates against its published schema for every tested
  configuration.

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: site owners model their content as on WordPress, and authors get
  precise, early errors. Safety is unaffected: custom items follow the same visibility rules
  (FR-010), and invalid values are refused before they reach the index. Performance: lookups and
  listings stay within the lookup target (SC-002).
- **Platforms**: Both. Servers on macOS, Windows, and Linux answer for custom types; admin clients
  on every platform, including Android, iOS, and iPadOS, validate items and read the schemas.
- **Core or extension**: Core primitive: custom post types and meta fields are part of the
  WordPress content model the core provides; the editor, routing, import, and search depend on
  them.
- **Offline behavior**: Everything works offline: declarations, items, and the index are local.
- **Extensions, agents, and models**: N/A in this feature. Extensions will read types, items, and
  fields through the same queries and schemas; proposals that add items are ordinary content
  changes. No model is needed.
- **Quality targets affected**: request latency (SC-002), rebuild time (SC-003), and deterministic
  delivery (FR-008).

## Assumptions

- Declaring a content type or field is configuration, in `site.toml` (Principle X), because it
  changes what front matter means; items are content.
- Custom types use the same statuses, author, dates, slugs, title, excerpt, and featured image as
  the built-in kind they behave like; a type cannot remove a built-in field.
- Built-in categories and tags stay for posts only, as in feature 12; a custom type is classified
  by declaring a custom taxonomy for it.
- Only fields declared queryable can be filtered or sorted on, so a site pays the index cost only
  for the fields it queries; a field can be made queryable later by changing `site.toml` and
  rebuilding.
- Field values are not used as patterns: there is no regular-expression rule, so no value can make
  checking slow.
- Addresses of custom items (feature 14), their rendering and theme templates (features 21 and 32),
  feeds (31), and editor forms (47) are built later on the queries and schemas of FR-009 and
  FR-012.
- The index's layout changes; an index of the previous schema version is rebuilt (feature 10).
- Who may create or change items of a type is enforced when changes are made through the admin
  client; this feature reads them from commits.
