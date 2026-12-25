# Research: Taxonomies

Decisions for [plan.md](plan.md). Each records what was chosen, why, and what else was weighed.

## R1. Custom taxonomies are declared in `site.toml`, under `[taxonomies.<slug>]`

**Decision**: A site declares each custom taxonomy as a table keyed by its slug:

```toml
[taxonomies.series]
name = "Series"
hierarchical = true
kinds = ["posts"]

[taxonomies.audience]
name = "Audience"
kinds = ["posts", "pages"]
```

- `name` is required: 1–200 characters on one line, as a site title.
- `hierarchical` is optional; the default is `false`.
- `kinds` is required: a non-empty list of `posts` and `pages`, without repeats.
- The key is a slug, as a content slug is, at most 32 characters. It may not be `categories` or
  `tags`, nor the name of another front-matter field (`title`, `slug`, `status`, `author`, `date`,
  `updated`, `excerpt`, `featured_image`, `sticky`, `parent`), since it becomes a front-matter
  field.
- At most 32 custom taxonomies.
- The default category is `site.default_category`: the path of a category, such as
  `uncategorized` or `news/general`.

`site.toml` stays at schema version 1: every new setting is optional, and a file without them
means what it meant before.

**Rationale**:
- Adding a taxonomy changes what front matter means, so it is configuration, versioned and
  blue-green swapped (feature 40). Terms are content (R2).
- A table keyed by slug makes a duplicate a TOML syntax error, as `environments` does, and puts
  each problem at its key.
- The default category belongs to the built-in categories, which cannot be redeclared, so it is a
  `site` setting.

**Alternatives considered**:
- *An array of tables with a `slug` field.* Duplicates would need a rule of their own, for no gain.
- *Built-ins declared in the file too.* Every site would have to repeat them, and a site that
  removed them would break every theme. WordPress always has both.
- *A new schema version.* No existing file changes meaning, so a migration would do nothing.

## R2. Terms are defined in `content/taxonomies/<taxonomy>.toml`, each by its path

**Decision**: Each taxonomy's defined terms are in one TOML file under `content/taxonomies/`, named
after the taxonomy (clarification 2):

```toml
# content/taxonomies/categories.toml
[[terms]]
path = "guides"
name = "Guides"
description = "How to do things."

[[terms]]
path = "guides/rust"
name = "Rust"
```

- `path` is required: the term's slugs from the top, separated by `/`, each a content slug, at most
  10 of them (as page levels). In a flat taxonomy it is one slug. The parent is the path without
  its last slug, and it must be defined in the same file.
- `name` is required: 1–200 characters on one line.
- `description` is optional: 1–1,000 characters of plain text; line feeds are allowed, as an
  excerpt.
- No two terms may have the same path, compared in Unicode composed form and case, as content paths
  are.
- At most 10,000 terms in a file. The file is read with the same 1 MiB limit as content files.
- The file of an undeclared taxonomy, or any other file in `content/taxonomies/`, is a problem; so
  is a folder there. A flat taxonomy needs no file (clarification 1); a hierarchical one with no
  file has no defined terms.
- Only TOML: the file is data, not prose with front matter.

**Rationale**:
- Under `content/`, terms are checked, indexed, and watched for uncommitted changes with the
  content, and will be applied live with it (feature 39). `whisper rebuild-index` already reads
  `content/` from the commit (feature 10).
- Naming a term by its full path makes the hierarchy part of the identity, as the spec's Key
  Entities say ("known by its taxonomy and its path of slugs"). A parent that does not exist is
  still caught, but a loop cannot be written at all, so no loop rule, check, or message is needed.
  Two terms with the same slug under different parents are naturally different terms.
- One file per taxonomy gives one diff for a reorganization (clarification 2).

**Alternatives considered**:
- *A `slug` and a `parent` field, as WordPress stores them.* Loops would need detecting, a parent
  named only by slug would be ambiguous when two parents have a child of that slug, and moving a
  term would change two fields instead of one. Spec acceptance scenario 1.3 and the edge case about
  loops are reworded to match (a missing parent is still refused at the term's `path`).
- *Front matter and Markdown per term.* Rejected in clarification 2.
- *TOML or YAML, as front matter.* One format halves the tests for no benefit; `site.toml` and the
  policy files are TOML.

## R3. Items list terms in a front-matter field named after the taxonomy

**Decision**: An item lists its terms of each taxonomy that classifies its kind in a field named
after the taxonomy, as a list of term references: `categories = ["guides/rust", "news"]`,
`tags = ["release"]`, `series = ["intro"]`. In YAML, a block or flow sequence.

- A reference is a full path, or a single slug standing for the one term of the taxonomy whose last
  slug it is (spec edge case). In a flat taxonomy every reference is a slug.
- Checked with the file alone: the field is a declared taxonomy that classifies the kind (else
  `unknown_setting` with the closest field, or `wrong-kind`), the value is a list of strings, each a
  valid path no deeper than 10, at most 100 per field, no repeats as written.
- Checked with the whole site: a reference to a hierarchical taxonomy names a defined term, by path
  or by an unambiguous slug; a flat reference may name an undefined term, whose name is then its
  slug (clarification 1). Two references that resolve to the same term are a duplicate.
- `[]` and a missing field are the same. A post with no category is filed under
  `site.default_category` when it is set (clarification 3).
- The item keeps its references as written, so the admin client can write them back unchanged; the
  resolved terms go into the index (R5).

**Rationale**: It is how WordPress front-matter importers and static site generators (Hugo,
Jekyll, Eleventy) write taxonomies, so authors and the migration tool (feature 72) find it natural.
Bare slugs keep the common case short.

**Alternatives considered**:
- *A single `terms` table of lists.* One more level for every author, for no gain.
- *Resolving references in the file check.* The file check sees one file; definitions are another
  file, so resolution is a rule of the whole site, as parent pages are.

## R4. The rules live in `domain`, beside the content set

**Decision**: `domain::content` gains `Taxonomy`, `Taxonomies` (the built-ins and the declared ones,
with the default category), `TaxonomySlug`, `TermPath`, `TermName`, `TermDescription`, `Term`,
and `TermSet`; a reference written in front matter is a `TermPath`. `TermSet::check(definitions, items)` resolves every item's references and
returns each item's terms and every conflict: duplicate term paths, missing parents, undefined
hierarchical terms, ambiguous slugs, and duplicates after resolution. `SiteConfiguration` gains
`taxonomies()`. `application::content::check_content` and `rebuild_index` take the site's
`Taxonomies` and report the conflicts as problems at their place, as they report page conflicts.

**Rationale**: The rules are the content model's, so they are in the innermost circle, written once
and tested without any adapter (Principle I). Reusing the page-conflict reporting path keeps one
way of placing site-wide problems.

**Alternatives considered**: *Rules in `application`.* They would be beside the code that reads
files, and `domain` would hold an incomplete model.

## R5. The index stores resolved terms, an archive table per kind, and term records

**The layout changed on 2026-12-24** (specs/030-site-search/data-model.md, AD-118): an archive is one sorted list for each
term, with the terms below it, and a filter by several terms meets their sets, which reads every match (TD-57).

**Decision**: Index schema version 3.

- `IndexedItem` gains `terms`: the identities (`TermId` = taxonomy and path) of the terms the item
  has after resolution and the default category, in order. The record format gains them, so
  `RECORD_VERSION` becomes 3; `decode_item` checks they are valid, sorted, and unique (not that each
  taxonomy classifies the item's kind, which the file check enforces and a record alone cannot).
- Term records: `IndexRebuild::put_term(&IndexedTerm)` with the term, whether it is defined, and how
  many posts and pages it holds with its descendants. Every term an item uses is put, defined or
  not.
- `adapter-index` numbers the terms at rebuild and keeps:
  - `TERMS`: (taxonomy, path) → record; ordered, so a taxonomy's terms come in path order, which is
    a parent before its children (FR-009).
  - `ARCHIVE`: (term number, kind, descending `visible_from` for posts, path) → the instant the item
    becomes visible and its expanded term
    numbers. Each item is written under each of its terms and each ancestor of them, once. Items
    `Never` visible are not written; their counts are in the term record.
  - Pages are keyed by identity instead of date: archives list pages by path (spec Assumptions).
- `IndexBuild` gains `taxonomies`, the declarations the index was built with, so a command can
  refuse an index built for other declarations as it refuses another time zone.

**Rationale**:
- A term archive is one range scan starting at the moment, as `visible_posts` is (feature 11 R4),
  so the first 20 come in a few reads (SC-002).
- A filter scans the archive of the first term asked and keeps the entries whose stored term
  numbers include every other one: no lookup per candidate. The values are a few bytes.
- Expanding ancestors at rebuild makes "a category includes its descendants" free at query time and
  each post appear once (FR-007).
- Hidden items are absent from the archive, so no query can reveal them (FR-010).

**Alternatives considered**:
- *Store only direct terms and union the descendants' archives at query time.* Merging up to every
  descendant's range for each page of a big category, and removing duplicates, is slower and harder
  to make page exactly.
- *An inverted index of item sets per term, intersected in memory.* Fast for filters, but reads
  every matching item to page at all; the first 20 would not be bounded.
- *Write `Never` items to the archive.* Every visitor query would skip them; counts come from the
  term record instead.

## R6. Port methods are rule-free; `Visitors` keeps the visitor rules

**Decision**: `ContentIndex` gains:

- `terms(taxonomy) -> Vec<IndexedTerm>`, in path order (FR-009);
- `term(id) -> Option<IndexedTerm>`;
- `term_items(moment, term, kind, offset, limit) -> Vec<ContentId>`: the visible items of a term
  and its descendants, posts newest first, pages by path (FR-007);
- `filtered_posts(moment, terms, offset, limit) -> Vec<ContentId>`: the visible posts having every
  term, each counting its descendants, newest first; an empty list for an unknown term (FR-008).

`IndexedItem::terms` answers an item's terms. `application::visibility::Visitors` gains
`term_by_path`, `archive`, `filtered`, and `item_terms` (only for a visible item). At most 8 terms
in a filter; more is an argument error from the view.

**Rationale**: Same split as feature 11: the adapter answers ordered queries; the view applies what
visitors may see and the limits. A term exists for visitors even with no visible items, as
WordPress shows an empty category; it reveals nothing, because whether a hidden item has it is not
answered.

## R7. `whisper taxonomy list`

**Decision**: `whisper taxonomy list [--at MOMENT] [--format human|json]` prints each taxonomy (the
two built-ins first, then the declared ones by slug), and each of its terms in path order, indented
under its parent, with its name, whether it is defined, how many items it holds, and how many
visitors see at the moment. The moment, refusals, and exit statuses are those of `whisper content
list`, plus a refusal when the index was built with other taxonomy declarations (65,
`other_taxonomies`).

**Rationale**: One command lets an author check the classification by hand (US5) and is the
admin client's future answer.

## R8. Telemetry

**Decision**: Span `whisper.taxonomy.list` with fields `commit`, `moment`, `taxonomies`, `terms`, as
`whisper.content.list`. No term paths or names in telemetry (Principle XIII). No new metric: the
rebuild's duration metric already covers SC-003.

## R9. Performance

**Decision**: The timing test of feature 10 gains 500 terms: 20 categories with 5 levels, 400 tags,
80 terms of a custom flat taxonomy; each post has 1–3 categories and 0–5 tags; a third of the posts
hidden. It times the first 20 of the largest and smallest archives, and of filters of 2 and 3
terms, chosen to match about 1 % of posts (SC-002); and the rebuild with and without the
taxonomies (SC-003).

**Rationale**: The worst filter is one whose first term is large and whose match is rare; choosing
the scanned term by stored count (the smallest first) keeps the scan to that term's posts.
