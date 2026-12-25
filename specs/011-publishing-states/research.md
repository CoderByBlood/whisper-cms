# Research: Publishing States and Scheduling

Decisions for [plan.md](plan.md). Each records what was chosen, why, and what else was weighed.

## R1. Visibility is a "visible from" moment, worked out when the index is built

**Decision**: When the index is rebuilt, `application` works out each item's `VisibleFrom` with the
domain rule: `Never`, `Always`, or `From(instant)`. It is stored with the item. Whether visitors see
an item at a moment is then only `visible_from.at(moment)`: `Never` is false, `Always` is true, and
`From(t)` is `t <= moment`.

- A post: draft or private → `Never`; published or scheduled → `From(date)`, since both need a date.
- A page: draft or private → `Never`; scheduled → `From(date)`; published → `From(date)` when it has
  a date, `Always` when it has none. Then the page's value is the later of its own and its parent's:
  `Never` wins over everything, and `From(a)` and `From(b)` give `From(max(a, b))`, so a page
  becomes visible only when it and every page above it are.

**Rationale**:
- The rule depends on an item's status, its date, and its ancestors, which are fixed for a commit,
  and on the moment, which is not. Splitting it there makes every query a comparison, which any
  engine can do in its ordered tables, and keeps the rule itself in `domain`, written once
  (Principle I).
- Ancestors are resolved once per rebuild instead of on every lookup.
- The value is a pure function of the commit and the time zone, so the equivalence gate of feature
  10 covers it with no new machinery (FR-006).
- "The next moment visibility changes" (FR-010) is exact: the least `From(t)` with `t > moment`.
  Because a page's value already includes its ancestors' dates, no change is reported for a page
  that stays hidden under a draft parent.

**Alternatives considered**:
- *Evaluate the rule on every query from status and date.* Every lookup of a page would read its
  ancestors, and the post listing would scan past drafts and future posts record by record, with no
  bound on how many (a site with 1,000 scheduled posts scans 1,000 records before the first
  visible one). Rejected for SC-003.
- *Store only published-and-past items.* The index would depend on the time it was built, breaking
  FR-003 and FR-006, and scheduled items would need a rebuild to appear.

## R2. The moment is always given; only the binary reads the clock

**Decision**: Every visibility query takes a `jiff::Timestamp` from its caller. `domain` and
`application` never read the system clock. `whisper content list` reads `Timestamp::now()` once, in
the binary, when `--at` is not given; the server (feature 18) will do the same once per request.

**Rationale**: Principle XI.3 requires every request path to be reproducible from versioned content
and configuration; with the moment as an argument it is reproducible from the commit and the
moment, and tests pass fixed moments (FR-005). The project already reads the clock only at the edge
(`whisper/src/secret.rs`).

**Alternatives considered**: A `Clock` port with a system and a fixed implementation. It adds a
trait, a fake, and a conformance suite for one call, and it would still let a deep function read
"now" twice and see two different moments during one request. Rejected.

## R3. New `ContentIndex` queries

**Decision**: Two methods on the port, both rule-free comparisons:

- `visible_posts(moment, which: Sticky, offset, limit)`: the identities of posts whose `VisibleFrom`
  is at or before `moment`, newest first (by date, then identity), filtered by `Sticky::Any`,
  `Sticky::Only`, or `Sticky::Not`.
- `next_change(after)`: the least `From(t)` over all items with `t > after`, or `None`.

Everything else is application code over these and the existing lookups (R5).

**Rationale**: `Sticky::Only` and `Sticky::Not` give the latest-posts listing exact paging without
scanning (R5); `Sticky::Any` is the plain date order that archives and feeds will use (FR-008).
Post order is newest first by date, which for a post is its `From` instant.

**Alternatives considered**: One method returning the sticky-first listing. It would put a
presentation rule (sticky first, and only in one listing) into every engine. Rejected.

## R4. Tables in `adapter-index`

**The layout changed on 2026-12-24**: lists of sorted keys in place of tables, read from the key of the moment on
(specs/030-site-search/data-model.md, AD-118). The order and the cost of a first page are as decided here.

**Decision**: Two new tables replace `posts_by_date` for visitors, and one is added for schedules:

| Table | Key | Value | Holds |
|-------|-----|-------|-------|
| `sticky_posts` | descending instant (16 bytes) ‖ post path | — | sticky posts with `From(t)` |
| `plain_posts` | descending instant ‖ post path | — | other posts with `From(t)` |
| `schedule` | ascending instant ‖ kind ‖ path | — | every item with `From(t)` |

`posts_by_date` stays for administration (`posts_newest_first`, which lists every post). A listing
at a moment starts its range at the key of `moment`, so posts not yet visible are skipped by the
range itself: the cost is one seek plus `offset + limit` entries. `Sticky::Any` merges the two
ordered ranges. `next_change` is one range from just after `after`.

Instants are encoded as the signed nanosecond count from the Unix epoch, as a big-endian `i128`
with its sign bit flipped, so byte order is time order; the descending key inverts every bit.

**Rationale**: SC-003 needs the first 20 visible posts of 10,000 in under 10 ms whatever the share
of hidden ones; seeking past future posts and never storing drafts or private posts does that.
`Always` never occurs for posts, and pages are never listed by date, so neither table needs it.

**Alternatives considered**: One table with the sticky flag in the value, filtered while scanning.
`Sticky::Only` would scan every post; two tables cost one more `open_table` per rebuild.

## R5. The visitor queries live in `application::visibility`

**Decision**: A `Visitors<'a, I: ContentIndex>` view holds an index snapshot and a moment and
offers the queries later features use (FR-007):

- `latest_posts(offset, limit)`: the visible sticky posts newest first, then the other visible
  posts newest first. It reads `visible_posts(moment, Only, 0, ∞)` (the count of sticky posts,
  typically a handful), then serves positions past it from `visible_posts(moment, Not, …)`, so
  paging is exact (FR-009).
- `posts(offset, limit)`: `visible_posts(moment, Any, …)`, plain date order.
- `post_by_slug`, `page_by_slug`, `children`: the existing lookups, keeping only items whose
  `visible_from.at(moment)`; a hidden item gives `None` or is left out, exactly as a missing one
  (FR-007, SC-004).
- `next_change()`: `next_change(moment)`.

**Rationale**: The sticky-first rule and the "hidden equals missing" rule are business rules, so
they belong in `application`, once, for every engine (Principle I). Generic over the port, so no
`dyn` (Principle II).

## R6. Statuses and validation

**Decision**: `ContentStatus` gains `Scheduled` and `Private`; `parse` accepts the four names and
refuses others with the allowed values. `InvalidValue::Status { later }` loses `later`, since no
status is left for a later release. `Post::new` requires a date for published, scheduled, and
private posts; `Page::new` requires one for scheduled pages. The error becomes
`InvalidValue::StatusNeedsDate { status }`, reported as `missing-setting` with a message naming the
status ("a scheduled post needs `date`, the moment it is published"). Validity never looks at a
clock (FR-003). `From<ContentStatus> for policy::Status` maps all four (FR-014).

## R7. Index schema version 2

**Decision**: `INDEX_SCHEMA_VERSION` becomes 2: `IndexedItem` gains `visible_from`, the item codec
writes it (a tag byte and, for `From`, the 16-byte instant) and checks on decode that it agrees with
the item's status and date (`Never` for a draft or private item, and so on), and the three tables of
R4 are added. An index of version 1 is reported stale and rebuilt, as feature 10 provides (IV.6).

**Rationale**: Checking `visible_from` against the item on decode keeps a damaged record from
showing a draft; a page's ancestors cannot be checked there, but the record is only ever written by
`rebuild_index`, and the equivalence gate compares it with a fresh rebuild.

## R8. `whisper content list`

**Decision**: A new subcommand group `content` with one command, `list`, so later content commands
(feature 45) have a home. It opens the index, checks that it was built from the commit checked out
and with the site's current time zone (otherwise refuses with "run `whisper rebuild-index`"), and
prints every post (newest first, as `posts_newest_first` lists them) and every page (depth first,
by slug), each with its kind, path, status, date, sticky flag, and `visible`, then the next change.
`--at` takes a date in the front-matter forms (docs/guide/content.md, Dates) and reads it as front matter
does, in the site's time zone when it has no offset. Exit statuses follow `whisper rebuild-index`.

**Alternatives considered**: `whisper status` (too easily read as Git's status), and an option on
`whisper validate` (validation must not depend on a moment, FR-003).

## R9. Telemetry

**Decision**: The use case `list_content` runs in a span `whisper.content.list` with the fields
`commit`, `moment`, `posts`, and `pages`. No metrics: the visitor queries will be measured by the
server's request metrics (feature 18), and spans on every lookup would cost more than the lookup.

## R10. Tests

- **Domain** (`crates/domain/tests/`): the rule over every status, date, and ancestor combination,
  including the exact instant and one nanosecond before it (SC-001); property tests that
  `VisibleFrom::later` is associative, commutative, and has `Always` as identity and `Never` as
  absorbing element; validation of the new statuses and dates.
- **Port conformance** (`testkit::conformance::index_store`, extended): for generated item sets and
  moments, `visible_posts` and `next_change` equal a reference computed from `get` over every item
  (SC-002, SC-005); run against `FakeIndexStore` and the index.
- **Application** (`crates/application/tests/visibility.rs`): `Visitors` over the fake: sticky-first
  order, exact paging across the sticky boundary, hidden equals missing (SC-004), pages under hidden
  pages, next change; the codec round-trips `visible_from` and refuses disagreeing records.
- **Equivalence gate**: the snapshot of feature 10 gains `visible_posts` (each filter) and
  `next_change` at every item's `From` instant and one nanosecond before it, so the gate covers the
  new tables.
- **CLI** (`crates/whisper/tests/it/content_list.rs`): every status at fixed moments, human and JSON
  output, `--at` forms, each refusal (SC-006).
- **Timing** (`index_timing`): 10,000 posts, a third drafts or scheduled, first 20 of
  `latest_posts` under 10 ms in release (ten times that in debug), SC-003.
