# Feature Specification: Taxonomies

**Feature Branch**: `012-taxonomies`

**Created**: 2026-12-18

**Status**: Draft

**Input**: User description: "Feature 12. Taxonomies. Support WordPress-style classification:
hierarchical categories, flat tags, and custom taxonomies declared in site configuration. Term
definitions (names, descriptions, parent terms) and their assignment to content are versioned in
the repository and indexed for archive and filter queries. *(IV, X)*"

## Clarifications

### Session 2026-12-18

- Q: Must every term an item uses be defined first? → A: Only in hierarchical taxonomies: a term
  of a flat taxonomy, such as a tag, may be used without a definition, and its name is then its
  slug; a hierarchical term, such as a category, must be defined.
- Q: Where are term definitions kept? → A: One file per taxonomy in the repository, listing every
  defined term with its slug, name, description, and parent.
- Q: Is a post without any category filed under a default one? → A: Only if the site configuration
  names a default category, as WordPress's "Uncategorized"; with none named, the post has no
  category.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Filing posts under categories and tags (Priority: P1)

An author files each post under one or more categories, such as `news` or `guides/rust`, and
labels it with tags, such as `release` or `performance`, by listing them in the post's front matter.
The site's categories form a hierarchy, each with a name, an optional description, and an optional
parent, defined in the repository beside the content. Everything is versioned in Git with the posts
it classifies.

**Why this priority**: Categories and tags are the classification every WordPress site relies on,
and every later archive, feed, menu, and widget that groups content builds on them.

**Independent Test**: Commit category and tag definitions and posts that use them, run
`whisper validate` and `whisper rebuild-index`, and ask the index which posts each category and tag
holds.

**Acceptance Scenarios**:

1. **Given** categories `news` and `guides`, with `rust` under `guides`, and a post filed under
   `guides/rust` and tagged `release`, **When** the content is checked, **Then** it is valid and the
   post belongs to the category `guides/rust` and the tag `release`.
2. **Given** a post that names a category no definition declares, **When** the content is checked,
   **Then** the problem is reported at the post's field, with the closest known category as the
   fix; **Given** a post tagged `brand-new` with no definition, **Then** it is valid and the tag's
   name is `brand-new`.
3. **Given** a category whose parent is not defined, **When** the content is checked, **Then** the
   problem is reported at the definition. A term is defined by its full path, such as
   `guides/rust`, so its parent is part of its path and two terms cannot be each other's parent.
4. **Given** the same tag listed twice on one post, **When** the content is checked, **Then** it is
   reported as a duplicate.

---

### User Story 2 - Archives of a term (Priority: P1)

A visitor opens a category or tag and sees the posts filed under it, newest first, a page at a
time. A category's archive includes the posts filed under its descendants, as WordPress shows them,
and lists only what visitors may see at that moment (feature 11).

**Why this priority**: Archives are the reason to classify content; the queries must exist before
themes (feature 21) and routing (feature 14) can render them.

**Independent Test**: Index a site with posts in nested categories, of every publishing status, and
ask for each term's archive at fixed moments, in windows of any size.

**Acceptance Scenarios**:

1. **Given** posts in `guides` and in `guides/rust`, **When** the archive of `guides` is asked for,
   **Then** it holds the visible posts of both, newest first, each once.
2. **Given** a draft, a private post, and a post scheduled for later in `news`, **When** the archive
   of `news` is asked for before the scheduled date, **Then** none of them is in it; at the scheduled
   moment, the scheduled post is.
3. **Given** a term with no visible posts, **When** its archive is asked for, **Then** it is empty,
   and the term is still found by its slug: its archive page exists, as WordPress shows an empty
   category.
4. **Given** consecutive windows of any size, **When** they are concatenated, **Then** they hold
   every visible post of the term once, in order.

---

### User Story 3 - Custom taxonomies (Priority: P2)

A site owner declares a taxonomy of their own in the site configuration, such as `series`
(hierarchical, for posts) or `audience` (flat, for posts and pages), with a name and the kinds of
content it classifies. Authors then use it in front matter like categories and tags.

**Why this priority**: WordPress sites rely on custom taxonomies for structured content, and themes
and the migration tool (feature 72) need them, but a site can launch with categories and tags.

**Independent Test**: Declare a custom taxonomy, define terms, assign them to posts and pages, and
check validation and archives as for categories.

**Acceptance Scenarios**:

1. **Given** a declared taxonomy `audience` for posts and pages, **When** a page lists
   `audience = ["beginners"]`, **Then** it is valid and the page is in the term's archive.
2. **Given** a taxonomy declared for posts only, **When** a page uses it, **Then** the problem says
   the taxonomy does not classify pages.
3. **Given** a front matter field naming a taxonomy that is not declared, **When** the content is
   checked, **Then** it is reported as an unknown field, with the closest declared taxonomy as the
   fix.
4. **Given** a declaration that reuses the name `categories` or `tags`, or a name that is not a valid
   slug, **When** the configuration is checked, **Then** it is refused with its place in
   `site.toml`.

---

### User Story 4 - Filtering by several terms (Priority: P2)

A visitor narrows a listing to posts that have every one of several terms, such as the category
`guides` and the tag `release`, as a theme's filter or a later query interface (feature 73) asks.

**Why this priority**: Filtering is named in the feature and needed by search and the read-only
query interface, but single-term archives serve most sites first.

**Independent Test**: Ask for the visible posts having two or three terms at fixed moments and
compare with a reference computed from every post.

**Acceptance Scenarios**:

1. **Given** posts with various categories and tags, **When** the posts having both `guides` and
   `release` are asked for, **Then** exactly the visible posts having both (a category counting its
   descendants) are returned, newest first.
2. **Given** a term that does not exist in the filter, **When** it is asked for, **Then** the answer
   is empty, never an error that reveals which terms exist privately.

---

### User Story 5 - Seeing the terms of a site (Priority: P3)

An administrator lists a site's taxonomies and their terms, as a tree for hierarchical ones, with
how many items each holds and how many of those visitors see at a moment, to check the
classification before publishing.

**Why this priority**: It makes the feature checkable by hand and helps authors, but the admin
client (feature 46) will later show the same in its taxonomy pickers.

**Independent Test**: Run the new listing command on a site with every kind of taxonomy, at fixed
moments, in human and JSON form.

**Acceptance Scenarios**:

1. **Given** an indexed site, **When** the terms are listed, **Then** every taxonomy appears with its
   terms in order, children under their parents, with total and visible counts.
2. **Given** an index built from another commit, **When** the terms are listed, **Then** the command
   refuses and says to rebuild the index, as `whisper content list` does.

---

### Edge Cases

- A term definition that no item uses: valid; it has an empty archive.
- A post filed under both a category and its parent: valid; it appears once in the parent's archive.
- A category hierarchy deeper than the limit (10 levels, as for pages): refused.
- Two terms of one taxonomy with the same slug under one parent, or the same slug in a flat
  taxonomy: refused. The same slug in two taxonomies, or under two parents: allowed.
- A term referenced by its full path (`guides/rust`) or only by its slug (`rust`): the path is the
  identity; a bare slug is accepted when it names exactly one term of the taxonomy, and an
  ambiguous one is a problem that lists the matching paths.
- A term definition removed while posts still use it: a problem at each post that uses it.
- A taxonomy declaration removed from `site.toml` while items use it: each use is an unknown field.
- An empty list (`tags = []`): the same as no field.
- Term names and descriptions with any Unicode text; slugs follow the content slug rules.
- A page filed under categories when categories are for posts only: refused, with the fix.
- A post without any category: it is filed under the default category when the site
  configuration names one, which must then be defined; otherwise it has no category.
- A default category named in the configuration that is not defined: refused, at the setting.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every site has two built-in taxonomies: `categories`, hierarchical, and `tags`, flat,
  both classifying posts.
- **FR-002**: A site MAY declare custom taxonomies in its site configuration, each with a slug, a
  name, whether it is hierarchical, and which kinds of content (posts, pages, or both) it
  classifies. Up to 32 custom taxonomies are allowed.
- **FR-003**: Each term has a slug, a name, an optional description, and, in a hierarchical
  taxonomy, an optional parent term, written as the start of the term's path. Term definitions are
  kept in the site repository, versioned with the content, in one file per taxonomy. A term of a flat taxonomy MAY be used without a
  definition, and its name is then its slug; a term of a hierarchical taxonomy MUST be defined.
- **FR-003a**: The site configuration MAY name a default category; a post that lists no category
  is then filed under it, exactly as if it listed it.
- **FR-004**: A post or page lists the terms of each taxonomy that classifies its kind in its front
  matter, in TOML or YAML alike, as a list of term references.
- **FR-005**: `whisper validate` and `whisper rebuild-index` check every term definition and every
  assignment, and report each problem with its file, line, column, and fix, as content problems are
  reported today: unknown taxonomies and terms, terms of a taxonomy that does not classify the
  item's kind, duplicates, missing parents, hierarchies deeper than 10 levels, and
  invalid slugs, names, or descriptions.
- **FR-006**: The content index holds every taxonomy, term, and assignment of the commit it was
  built from, and nothing else: it is rebuilt from Git, never edited (Principle IV).
- **FR-007**: For any term at a given moment, the index answers the visible items it holds, newest
  first for posts, in windows of any offset and size; a hierarchical term's answer includes its
  descendants' items, each once.
- **FR-008**: For any set of up to 8 terms at a given moment, the index answers the visible posts
  that have all of them, newest first, in windows of any offset and size.
- **FR-009**: The index answers a taxonomy's terms in order (by slug, children after their parent),
  a term by its taxonomy and path, and an item's terms; administration answers include terms that
  hold only hidden items.
- **FR-010**: Hidden items (feature 11) are in no archive or filter answer, and no answer reveals
  that a hidden item has a term.
- **FR-011**: A new command lists the site's taxonomies and terms with total and visible counts at a
  moment, in human and JSON form, with the same refusals and exit statuses as `whisper content
  list`.
- **FR-012**: The answers depend only on the commit and the moment: the same commit and moment
  always give the same answers (Principle XI).
- **FR-013**: `docs/guide/content.md` and `docs/guide/configuration.md` document taxonomies, term definitions,
  assignments, and every problem; `docs/guide/usage.md` documents the new command.

### Key Entities

- **Taxonomy**: A way of classifying content: its slug, name, whether it is hierarchical, and the
  kinds it classifies. Two are built in; others are declared in the site configuration.
- **Term**: One value of a taxonomy: its slug, name, description, and parent term; known by its
  taxonomy and its path of slugs from the top.
- **Assignment**: That an item has a term, listed in the item's front matter.
- **Term Archive**: The visible items of a term and its descendants at a moment, newest first.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every problem in a defect catalogue covering each rule of FR-005 is reported at the
  right file, line, and column, with a fix, and valid sites report none.
- **SC-002**: On a site of 10,000 posts with 500 terms, a third of the posts hidden, the first 20
  posts of any term's archive, or of a filter of up to 3 terms, are answered within 10 ms on the
  2 GHz 4-core baseline, as one lookup is (feature 10's SC-002).
- **SC-003**: Adding taxonomies to that site makes a full index rebuild take at most 20 % longer.
- **SC-004**: Paging through any tested archive or filter returns every visible post exactly once,
  in order, and no hidden post, in 100 % of tested cases.
- **SC-005**: Every rebuild from one commit answers every taxonomy query the same, whatever the
  index held before (the equivalence gate of feature 10).

## Constitution Alignment *(mandatory)*

- **Priority served**: UX: authors classify content as on WordPress. Safety is unaffected: hidden
  items stay hidden in every taxonomy answer (FR-010), and invalid classification is refused before
  it reaches the index. Performance: archives and filters are answered within the lookup target
  (SC-002).
- **Platforms**: Both. Servers on macOS, Windows, and Linux answer archives and filters; admin
  clients on every platform, including Android, iOS, and iPadOS, validate and list terms.
- **Core or extension**: Core primitive: taxonomies are part of the WordPress content model the
  core provides, and routing, themes, feeds, menus, widgets, and the migration tool depend on them.
- **Offline behavior**: Everything works offline: definitions and assignments are files in the
  local repository, and the index is local.
- **Extensions, agents, and models**: N/A in this feature. Extensions will read terms through the
  same queries; proposals that change terms are ordinary content changes. No model is needed.
- **Quality targets affected**: request latency (SC-002), rebuild time (SC-003), and deterministic
  delivery (FR-012).

## Assumptions

- Built-in categories and tags classify posts only, as in WordPress; a site that wants them on
  pages declares a custom taxonomy instead.
- Term definitions are content, not configuration: they change with commits and will be applied
  live (feature 39). Only the declaration of custom taxonomies is configuration, in `site.toml`,
  because adding a taxonomy changes what front matter means.
- Term archives order posts newest first; pages in a custom taxonomy's archive come after posts, by
  path. Sticky posts are not moved first in archives (feature 11's clarification).
- Addresses of archives (feature 14), their rendering (21), feeds per term (31), menus (32), and
  widgets (33) are built later on the queries of FR-007 to FR-009.
- Term order is by slug; an explicit order field, if wanted, is a later addition.
- The index's layout changes; an index of the previous schema version is rebuilt (feature 10).
- Who may create or change terms is enforced when changes are made through the admin client;
  this feature reads them from commits.
