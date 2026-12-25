# Research: Permalinks and URL Resolution

Decisions for [plan.md](plan.md). Each records what was chosen, why, and what else was weighed.

## R1. Permalinks are configured in `[permalinks]`, `[types.<slug>]`, and `[taxonomies.<slug>]`

**Decision**: `site.toml` gains optional settings; a file without them means WordPress's defaults:

```toml
[permalinks]
posts = "/{year}/{month}/{day}/{slug}/"   # the default
category_base = "category"                 # the default
tag_base = "tag"                           # the default
author_base = "author"                     # the default
date_base = ""                             # the default: date archives at /2026/12/
page_base = "page"                         # the default: numbered pages at …/page/2/
per_page = 10                              # the default

[types.recipes]
name = "Recipes"
base = "recipes"                           # the default: the type's slug
permalink = "/recipes/{year}/{slug}/"      # dated types only; default "/<base>/{slug}/"

[types.docs]
name = "Documentation"
hierarchical = true
base = "handbook"                          # items at /handbook/install/linux/

[taxonomies.audience]
name = "Audience"
base = "for"                               # the default: the taxonomy's slug
```

- A **structure** is 1–255 characters: `/`, then segments each followed by `/`. A segment is a
  token or a literal. Tokens: `{year}`, `{month}`, `{day}`, `{slug}`, `{author}`, and, for posts
  only, `{category}` (categories classify posts only, specs/012-taxonomies). `{slug}` is required
  and must be the last token; a token appears at most once; `{month}` needs `{year}` before it and
  `{day}` needs `{month}`. A literal is 1–100 ASCII lowercase letters, digits, and `-`, and not
  four digits only, which is the shape of a year (R3, R7).
- A **base** (`category_base`, `tag_base`, `author_base`, `page_base`, a type's or taxonomy's
  `base`) is one literal segment; `date_base` may also be empty. Two bases may not be equal, and no
  base may be four digits (a year).
- `per_page`: 1–100.
- `site.toml` stays at schema version 1: every setting is optional (as specs/013 R1).

**Rationale**: WordPress keeps the structure, the category and tag bases, and pagination in its
permalink and reading settings; one table holds the site-wide ones, and each type and taxonomy
keeps its own beside its declaration. Changing them changes every address, so they are
configuration (Principle X).

**Alternatives considered**: WordPress's `%postname%` syntax (rejected: braces are already this
project's placeholder syntax, and `%` is percent-encoding's); a `permalinks.types.<slug>` table
(rejected: a type's addresses belong with its declaration, and so does its removal).

## R2. Addresses are computed in `domain` by pure functions

**Decision**: A new module `domain::address` holds `Permalinks` (the settings), `Structure`,
`Token`, `Segment`, `Address`, `AddressKey`, `Target`, and `RequestPath`. `Permalinks::item(&item,
&context)` gives an item's canonical `Address` from its kind's structure or hierarchy, given the
slugs of its ancestors (hierarchical kinds) and its first category's path (posts), which the
caller supplies. Archives, listings, and numbered pages have their own constructors.

**Rationale**: Addresses are rules of the content model, with no I/O (Principles I, XV); one
function serves validation, the index, the admin client, and tests' reference model.

## R3. An address is a list of segments in composed form, written percent-encoded

**Decision**: `Address` holds its segments, each a non-empty string in Unicode composed form
(NFC) with no `/` and no control character. Written form: the base address's path, then each
segment percent-encoded (every byte outside `A-Z a-z 0-9 - . _ ~` as `%XX`, upper-case hex),
each followed by `/`; the home address has no segment. Its `AddressKey` is the segments lowercased
and composed, joined by `/`: the key two addresses collide on (FR-005) and the index looks up.

**Rationale**: Slugs may be in any script (specs/010); browsers send them percent-encoded or raw,
in either case. One canonical written form gives one address per item (FR-003), and a request
that decodes to the same key but is written otherwise is answered with a redirect (FR-006).

## R4. Every fixed address is stored in one `addresses` table, keyed by `AddressKey`

**The layout changed on 2026-12-24** (specs/030-site-search/data-model.md, AD-118): each address is a record that is found by
its key. The decision, to store every fixed address and no other, stays.

**Decision**: The rebuild computes the address of every item, every term archive, and every
listing (posts at the home address, each custom type at `/<base>/`) and stores
`AddressKey → Target` in a new `addresses` table, plus the canonical `Address` in each item and
term record. Items without an address (a draft without a date under a structure with a date
token) have none. Date and author archives and numbered pages are not stored: they are
recognized by their shape (R5) and checked against the items with one range scan (R6).

**Rationale**: Items, terms, and listings are bounded by the content; their lookup is one point
read (SC-001). Date archives, author archives, and numbered pages are as many as the dates,
authors, and pages, which change with the moment, so they are answered by query instead.

**Alternatives considered**: matching a request against each structure at request time (rejected:
`{category}` and hierarchies need the items' slugs and terms, so it would read several records per
request, and two structures could both match); storing date archives (rejected: they would still
need a visibility check at the moment, which is the query itself).

## R5. Resolution: exact lookup first, then the shapes of archives and numbered pages

**Decision**: The caller parses the request with the site's base address, which the index does
not record, and `Visitors::resolve(&RequestPath)` answers it; `resolve_address` does both:

1. `RequestPath::parse(request, base address)` drops a query and fragment, refuses a path outside the
   base path, longer than 2,048 bytes, with invalid percent-encoding or UTF-8, an encoded `/`, a
   control character, an empty segment, or a `.` or `..` segment (FR-010): **not found**, with no
   index read.
2. A trailing `<page_base>/<n>/` is split off: `n` must be 2–999,999 without leading zeros;
   `page/1/` resolves as the address without it, redirected there (FR-009c).
3. The remaining key is looked up in `addresses`. An item is found when visitors see it at the
   moment (FR-008); a term archive while its term exists; a listing when it has a visible item.
4. Otherwise the key is matched against the shapes of a date archive under a listing
   (`[<listing>/][<date_base>/]<yyyy>/[<mm>/[<dd>/]]`, a valid date) and an author archive
   (`<author_base>/<name>/`).
5. A numbered page is found when its listing or archive has a visible item at position
   `(n − 1) × per_page` (FR-009d).
6. A found target whose canonical written form differs from the request (case, encoding, composed
   form, trailing `/`, `page/1/`) is answered **redirect** with the canonical address; otherwise
   **found**.

**Rationale**: Validation refuses every item address that has the shape of an archive or numbered
page (R7), so on a valid site at most one step can match, and the order only makes the cheap
check first. Every step reads at most one point and one range (SC-001).

## R6. The index answers date and author archives with range scans

**The layout changed on 2026-12-24** (specs/030-site-search/data-model.md, AD-118): the items of an author are a sorted list
in place of a table. The queries stay.

**Decision**: `ContentIndex` gains:

- `by_address(&AddressKey) -> Option<Target>`: one point read.
- `between(moment, kind, from, until, offset, limit)`: the items of a dated kind visible at the
  moment whose date falls in `[from, until)`, newest first, read from the existing visible-by-date
  order.
- `by_author(moment, kind, &IdentityName, offset, limit)`: the items of a dated kind by one
  author visible at the moment, newest first, from a new `author_items` table keyed by kind,
  author, then the visible order.

Date archives and author archives hold the posts only, as on WordPress; a dated custom type has
date archives under its own listing (FR-009a). A page of a listing, a term archive, or a filter
uses the existing `visible` and `term_items`.

**Rationale**: Each is one bounded range scan; offsets are skipped inside the table, as in the
existing paging, within SC-001 for 10,000 items.

## R7. Collisions and reserved shapes are content problems found by `check_content`

**Decision**: After the items and terms are checked, `check_content` computes every address and
reports:

- `address-collision`: two items, an item and a term archive, or an item and a listing whose
  `AddressKey`s are equal (FR-005), at both files, naming the address.
- `reserved-address`: an item whose address has the shape of a date archive, an author archive,
  or a numbered page, or lies under a taxonomy's, the author, or the page base, even when no such
  archive exists yet, so a site never breaks when a post or author is added (US3 scenario 5).
- `no-address`: a post published, scheduled, or private whose structure uses `{category}` while it
  has no category and the site no default category.

`whisper rebuild-index` refuses a site with any of them, as with every content problem.

**Rationale**: Collisions are found before publishing, at the file that causes them (US3); a
check by shape keeps the answer independent of what other items exist.

## R8. The index records the permalinks; schema version 5

**Decision**: `IndexBuild` gains `permalinks: Permalinks` (with types' and taxonomies' bases, which
`types` and `taxonomies` already carry). `IndexedItem` and `IndexedTerm` gain `address`. A listing
or resolution compares the build's permalinks with the checked-out configuration's and refuses
with `ListError::OtherConfiguration` when they differ (FR-011). `INDEX_SCHEMA_VERSION` becomes 5:
an older index is stale and rebuilt.

## R9. `whisper address resolve` and addresses in `content list`

**Decision**: `whisper address resolve <ADDRESS> [--at MOMENT] [--format human|json]` prints the
target (item, term archive, date archive, author archive, or listing), its page, its canonical
address, and the outcome `found`, `redirect`, or `not_found`; JSON follows
`docs/schemas/address-resolution.schema.json`. Exit 0 for all three outcomes; the refusals of
`content list` (no index, other commit or configuration, in use) keep their codes. `content list`
gains each item's address (human column, JSON key `address`, `null` when none).

**Rationale**: Operators check addresses before the server exists (US5); the command shares
`content list`'s options and refusals.

## R10. Observability

**Decision**: Span `whisper.address.resolve` with `outcome` (`found`, `redirect`, `not_found`,
`malformed`) and `target` (`item`, `term`, `date`, `author`, `listing`), never the address, slugs,
or names (Principle XIII). The rebuild span gains `addresses`, the count stored.

## R11. Performance

**Decision**: The timing test of feature 10 gains a resolution test on 10,000 items over posts,
pages, and two custom types with 500 terms: every kind of address, canonical, redirected, and not
found, each under 10 ms (SC-001); and a rebuild with and without addresses compared, at most 10 %
longer (SC-004). The equivalence gate's snapshot includes the `addresses` and `author_items`
tables.
