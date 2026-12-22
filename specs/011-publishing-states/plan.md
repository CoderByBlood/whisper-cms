# Implementation Plan: Publishing States and Scheduling

**Branch**: `011-publishing-states` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/011-publishing-states/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Accept the statuses `scheduled` and `private`, and decide what visitors see with one rule in
`domain`. When the index is rebuilt, `application` works out each item's `VisibleFrom` (`Never`,
`Always`, or `From(instant)`, a page's including its ancestors') and stores it with the item, so
whether visitors see an item at a moment is a comparison with a moment the caller supplies; nothing
below the binary reads the clock. `ContentIndex` gains two rule-free queries (`visible_posts` and
`next_change`) that `adapter-index` answers from new ordered tables, and a new
`application::visibility::Visitors` view gives later features the visitor queries: the
latest-posts listing with sticky posts first, plain listings, and lookups in which a hidden item is
answered as a missing one. `whisper content list` shows every item's status and visibility at a
moment. The index schema goes to version 2 and is rebuilt.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe
Rust only (Principle XIV), functional style (Principle XV); tooling per
`docs/contributing/engineering-standards.md`

**Primary Dependencies**: no new ones. `jiff` (already in `domain`, `application`, and `whisper`)
for instants; `redb` in `adapter-index`; `clap`, `serde_json`, `tracing`, `thiserror`.

**Storage**: the content index (derived, feature 10) gains `visible_from` in each record and three
tables; schema version 2 (research R4, R7). No new store.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: the rule over every status, date, ancestor, and moment, including the exact instant and
  one nanosecond before (SC-001); property tests of `VisibleFrom::later`.
- `index_store` conformance suite extended: `visible_posts` and `next_change` against a reference
  computed from every item, on `FakeIndexStore` and `RedbIndex` (SC-002, SC-005).
- `application`: `Visitors` over the fake (sticky order, paging, hidden equals missing, SC-004); the
  codec with `visible_from`.
- The equivalence gate's snapshot extended with the new queries at every scheduled instant.
- `whisper content list`: every status, both formats, each refusal (SC-006).
- The timing test extended for SC-003.

**Target Platform**: Both. Nothing platform-specific is added; the `mobile` guardrail builds the
changed crates for Android and iOS.

**Project Type**: `domain` (statuses, visibility rule), `application` (port methods, visibility
view, rebuild and codec changes, `list_content`), `adapter-index` (tables, queries),
`adapter-config` (front-matter problems for the new statuses), `testkit` (fake, conformance,
samples), binary `whisper` (`content list`).

**Performance Goals**: SC-003: the first 20 visible posts of 10,000, a third hidden, in < 10 ms.

**Constraints**: no clock read below the binary (FR-005); validity never depends on a moment
(FR-003); hidden items indistinguishable from missing ones (FR-007).

**Scale/Scope**: 10,000 items per site.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: drafts, private items, and items not yet due are never shown to visitors, and are answered exactly as missing ones; a damaged record cannot make a draft visible (R7). Performance: visibility is a comparison on ordered tables (SC-003). No higher priority is traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `Visitors` is generic over `ContentIndex`; `VisibleFrom` and `Sticky` are `Copy` enums. The timing test measures SC-003. |
| 3 | Crates added or changed, circle of each, edges inward | I | No new crate. Changed: `domain`, `application`, `adapter-index`, `adapter-config`, `testkit`, `whisper`. No new edges. The rule is in `domain`, the sticky and hidden-equals-missing rules in `application`, and the ordered tables in the adapter. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. |
| 6 | Data stores | IV | No new store. The content index (derived) changes layout: schema version 2, applied by rebuilding (IV.6); the tables stay owned by `adapter-index`. |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Yes: no model code; the visitor queries are what the request path will call. |
| 9 | Trust boundaries and capabilities | IX | Statuses and dates are read only from verified commits through feature 09's checks. `visible_from` is decoded and checked against the item's status and date, so a damaged record is refused, never trusted. Extensions get no access. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: statuses change only by commits; the front-matter schema gains the two statuses and their date rules. |
| 11 | Deterministic, no global mutable state | XI | Yes: every answer is a function of the commit and a moment supplied by the caller; only the binary reads the clock (R2). Property tests and the equivalence gate check it (SC-002). |
| 12 | Administration local-first | XII | Yes: everything works offline. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.content.list` (R9); typed `ListError`, `InvalidValue::StatusNeedsDate`. No metrics (R9). |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `VisibleFrom` and its working-out are pure functions; `Visitors` composes port calls. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. Two `ContentIndex` methods, added to `FakeIndexStore` and the `index_store` conformance suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: every new path is reached through the conformance suite, the `Visitors` tests, the CLI tests, or validation of sample files; refusals of the command are caused through the file system and the repository. |
| 18 | Platforms and how each is built and tested | XVIII | macOS, Windows, and Linux in CI; mobile builds by the `mobile` guardrail. The Linux container gate and Windows clippy run before the push. |
| 19 | Within core scope | Scope | Yes: publishing states are part of the content model every delivery feature depends on. |
| 20 | Quality targets affected | Targets | Request latency (SC-003); deterministic delivery (SC-002); index rebuild equivalence, extended. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** none new. **Extended:** index rebuild equivalence covers the new queries and tables. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (17), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`application::visibility`, the `ContentIndex` additions); 06 (visibility decided at query time from a supplied moment); 08 (new concept: time is an input, read once at the edge; publishing states); 09 (new AD-052 "Visibility is stored as a visible-from moment and compared with a moment the caller supplies"); 11 (TD-24: live updates (39) must recompute the `visible_from` of a changed page's descendants); 12 (glossary: publishing status, visible from, moment, sticky post, next change). No C4 change, so no diagram is regenerated; `cargo make check-diagrams` confirms. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `ContentStatus` (four statuses), `Post::new`, `Page::new` (fallible), `InvalidValue::StatusNeedsDate` | domain | types, constructors | data-model.md |
| `VisibleFrom`, `Sticky` | domain | types | contracts/library-api.md |
| `ContentIndex::visible_posts`, `ContentIndex::next_change` | application | port methods | contracts/library-api.md; `index_store` suite |
| `IndexedItem::visible_from`, `INDEX_SCHEMA_VERSION` = 2, `rebuild_index`, `encode_item`, `decode_item`, `snapshot` (changed) | application | fns, types | contracts/library-api.md, data-model.md |
| `Visitors`, `list_content`, `ContentListing`, `ListedItem`, `ListError` | application | view, use case, types | contracts/library-api.md, data-model.md |
| `RedbIndex` (new tables and queries) | adapter-index | adapter | the port's contract |
| `FakeIndexStore`, `conformance::index_store`, `content::sample_indexed_items` | testkit | fake, conformance, samples | contracts/library-api.md |
| `whisper content list` | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

No new dependencies.

## Data Store Register

| Store | Classification | Engine and why | Owner | Rebuild or backup |
|-------|----------------|----------------|-------|-------------------|
| Content index (changed) | **Derived** | `redb` 5, as in feature 10; three new ordered tables (research R4) | `adapter-index` | Schema version 2: an index of version 1 is reported stale and rebuilt by `whisper rebuild-index` (IV.6). Never backed up. |

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/011-publishing-states/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── library-api.md
│   └── whisper-cli.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/
│   ├── src/content/item.rs (statuses, date rules), src/content/visibility.rs (new),
│   │   src/configuration/invalid.rs (StatusNeedsDate)
│   └── tests/it/visibility.rs (new), content tests (extended)
├── application/
│   ├── src/index/{ports,codec,rebuild,snapshot}.rs (changed), src/visibility.rs (new),
│   │   src/visibility/list.rs (new)
│   └── tests/it/visibility.rs, content_list.rs (new); index_codec, index_queries (extended)
├── adapter-config/
│   ├── src/content.rs (problems for the new statuses)
│   └── tests/it/content_items.rs (extended)
├── adapter-index/
│   ├── src/{tables,rebuild,reader}.rs (changed)
│   └── tests/it/conformance.rs, files.rs (version 1 index is stale)
├── testkit/
│   ├── src/fakes/index_store.rs, src/conformance/index_store.rs, src/content.rs (extended)
│   └── tests/it/index_conformance.rs (extended)
└── whisper/
    ├── src/content_list.rs (new), src/cli.rs, src/main.rs (changed)
    └── tests/it/content_list.rs (new); index_equivalence.rs, index_timing.rs (extended)
docs/
├── content.md, usage.md, observability.md, changelog.md, README.md
└── arc42/05, 06, 08, 09, 11, 12
```

**Structure Decision**: No new crate. The rule is part of the content model, so it is in `domain`;
the listings that compose it are business rules, so `application`; the ordered tables that make
them fast are the adapter's (Principle I).

## Complexity Tracking

No deviations.
