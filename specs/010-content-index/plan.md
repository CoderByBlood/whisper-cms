# Implementation Plan: Content Ingestion and Index

**Branch**: `010-content-index` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/010-content-index/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Add the derived content index. A new port family in `application::index` (`IndexStore`,
`IndexRebuild`, `ContentIndex`) is implemented by a new crate, `adapter-index`, with one `redb`
database per site at `<site directory>/index/content.redb`. `rebuild_index` reads content from
the Git tree of the verified, checked-out commit through a `ContentFiles` view of the commit,
checks it with feature 09's `check_content`, and writes every item and its body in one write
transaction, so a failure at any point leaves the previous index as it was. `whisper rebuild-index`
runs it after the checks of `whisper validate`. The merge gate's equivalence test compares
snapshots of every query across starting states.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe
Rust only (Principle XIV), functional style (Principle XV); tooling per
`docs/contributing/engineering-standards.md`

**Primary Dependencies**:
- `redb` 5.0 in `adapter-index` (research R1), with `libc` on Unix (already in the tree).
- Existing: `gix` (in `adapter-git`, for the new `uncommitted` method), `tracing`, `thiserror`,
  `clap`, `serde_json`.

**Storage**: one new derived store, the content index (Data Store Register below).

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- Conformance suite `index_store` against `FakeIndexStore` and `RedbIndex`; `site_repository`
  suite extended for `uncommitted`, against the fake and `adapter-git`.
- Property tests: `decode_item(encode_item(x)) == x`; arbitrary bytes decode to `Damaged` or a
  valid item, never panic; snapshots are independent of insertion order (SC-005, FR-010).
- The equivalence test `crates/whisper/tests/index_equivalence.rs` (merge gate, research R10) and
  the interruption tests (research R11).
- A timing test for SC-001 and SC-002, with ten times the bounds in debug builds.

**Target Platform**: Both. `adapter-index` and `redb` build for every desktop and mobile target;
the `mobile` guardrail builds it for Android and iOS.

**Project Type**: domain (two small additions), application (ports, use case, codec), new adapter
`adapter-index`, `adapter-git` (one method), testkit (fake, conformance, samples), binary `whisper`.

**Performance Goals**: SC-001: 10,000 posts of 10 KB in < 60 s. SC-002: a lookup in < 10 ms.

**Constraints**: one body in memory at a time while writing (research R6); the index is never
inside the repository; no content in telemetry.

**Scale/Scope**: 10,000 items per site.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: the index is derived and replaced atomically; a refusal or a failure leaves the previous index; only verified, committed content is indexed. Performance: content is read from an index. No higher priority is traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | The ports are generic parameters with associated types; no `dyn`. Timing test for SC-001 and SC-002. |
| 3 | Crates added or changed, circle of each, edges inward | I | **New:** `adapter-index` (adapter → application, domain). Changed: `domain`, `application`, `adapter-git`, `testkit`, `whisper` (binary → adapter-index). No adapter depends on another. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | Dependency Register: `redb` 5. **Approved by the user on 2026-12-17 (III.3, III.4)**: one principal maintainer. The item codec is written here instead of using `serde`; justified in research R8 and Complexity Tracking. |
| 6 | Data stores | IV | **New derived store: the content index** (Data Store Register). Owned by `adapter-index`, reached only through `IndexStore`; `redb` is already banned from the core. Rebuilt by `whisper rebuild-index`; never backed up. |
| 7 | Extension write paths | V | None. Extensions will read through `ContentIndex` later; nothing writes to it but `rebuild_index`. |
| 8 | No model on the request path | VI | Yes: no model code; the index is what the request path will read. |
| 9 | Trust boundaries and capabilities | IX | Content is read only from verified commits, through the bounded readers of features 07 and 09. Index records are decoded through domain constructors; a damaged file is rebuilt, never trusted. Extensions get no access. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: the index is derived from Git and holds nothing else; content is schema-checked by feature 09 before indexing. |
| 11 | Deterministic, no global mutable state | XI | Yes: the index is a function of the commit, the time zone, and the policy; the equivalence test proves it. |
| 12 | Administration local-first | XII | Yes: offline; admin clients build their own index. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.index.rebuild`; `whisper.index.items`, `whisper.index.rebuild.duration` (research R12); typed `IndexError`, `RebuildError`. |
| 14 | New `unsafe` | XIV | None in workspace code. `redb` uses `unsafe` internally (file locking and page handling). |
| 15 | Pure logic, no panics, documented | XV | Yes: the codec, the snapshot, `ancestors`, and the preconditions are pure functions over ports. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. New port family `IndexStore` with `FakeIndexStore` and a conformance suite; `SiteRepository::uncommitted` added to its fake and suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: `redb` errors that tests cannot cause directly (a damaged file, a locked file, an unwritable folder) are caused through the file system in `adapter-index`'s tests. |
| 18 | Platforms and how each is built and tested | XVIII | macOS, Windows, and Linux in CI; mobile builds by the `mobile` guardrail. The Linux container gate and Windows clippy run before the push. |
| 19 | Within core scope | Scope | Yes: Principle IV requires the content index. |
| 20 | Quality targets affected | Targets | Large rebuild (SC-001); index rebuild equivalence (SC-003); request latency later (SC-002). |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** index rebuild equivalence (`index_equivalence.rs`, in `tests` on every platform). **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (17), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`adapter-index`, the `IndexStore` ports, the Content Index store); 06 (startup step: ingestion as built); 07 (the index folder in the site directory); 08 (8.x derived stores: atomic rebuild, schema by rebuild); 09 (new AD-051 "The content index is a `redb` database rebuilt atomically from the checked-out commit"); 11 (TD-23: one principal maintainer of `redb`; R-25: one process opens an index at a time); 12 (glossary: indexed item, index snapshot, index schema version). Diagrams regenerated if the C4 model gains `adapter-index`; `cargo make check-diagrams` confirms. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `SiteDirectory::index`; `UncommittedChange` | domain | method, type | data-model.md |
| `IndexStore`, `IndexRebuild`, `ContentIndex` | application | port traits | contracts/library-api.md; conformance suite in `testkit` |
| `SiteRepository::uncommitted` | application | port method | contracts/library-api.md; `site_repository` suite |
| `rebuild_index`, `ancestors`, `snapshot`, `encode_item`, `decode_item`, `CommitContent`; `IndexedItem`, `IndexBuild`, `IndexSnapshot`, `Rebuilt`, `IndexError`, `RebuildError`, `INDEX_SCHEMA_VERSION`; `INDEX_ITEMS`, `INDEX_REBUILD_DURATION` | application | fns, types, data | contracts/library-api.md, data-model.md |
| `RedbIndex` | adapter-index | adapter | contracts/library-api.md |
| `GixRepository::uncommitted` | adapter-git | adapter method | the port's contract |
| `FakeIndexStore`, `conformance::index_store`, `content::sample_indexed_items` | testkit | fake, conformance, samples | contracts/library-api.md |
| `whisper rebuild-index` | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `redb` 5.0 | adapter-index | The content index's embedded, transactional key-value store | Released 2026 (5.0.1), `MIT OR Apache-2.0`, no advisories, documented, pure Rust, one dependency (`libc`, Unix). Stable file format since 1.0 and a fuzzed, crash-tested storage layer. **III.3 exception approved by the user on 2026-12-17**: one principal maintainer (Christopher Berner) with outside contributors, no organisational backing. Its `unsafe` covers file locking and page buffers. Alternatives in research R1. |

`libc` is already in the tree. No `deny.toml` change is expected.

## Data Store Register

| Store | Classification | Engine and why | Owner | Rebuild or backup |
|-------|----------------|----------------|-------|-------------------|
| Content index | **Derived** | `redb` 5: embedded, atomic transactions, MVCC readers, ordered tables for the queries; every platform (research R1) | `adapter-index` | `whisper rebuild-index` rebuilds it from the checked-out commit; never backed up; may be deleted at any time. A schema change bumps `INDEX_SCHEMA_VERSION` and is applied by rebuilding (IV.6). |

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/010-content-index/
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
│   ├── src/configuration/settings.rs (SiteDirectory::index)
│   ├── src/repository/uncommitted.rs (new)
│   └── tests/ (extended)
├── application/
│   ├── src/index.rs; src/index/{ports,codec,snapshot,commit_content,rebuild}.rs
│   ├── src/repository/ports.rs (uncommitted)
│   ├── src/telemetry/catalogue.rs (INDEX_ITEMS, INDEX_REBUILD_DURATION)
│   └── tests/index_codec.rs, index_queries.rs, index_commit_content.rs, index_rebuild.rs,
│         index_telemetry.rs
├── adapter-index/ (new)
│   ├── Cargo.toml; src/lib.rs, src/{tables,store,reader,rebuild}.rs
│   └── tests/conformance.rs, files.rs (damaged, locked, unwritable, older format)
├── adapter-git/
│   ├── src/working_copy.rs (uncommitted)
│   └── tests/uncommitted.rs
├── testkit/
│   ├── src/fakes/index_store.rs, src/conformance/index_store.rs, src/content.rs (extended);
│   │   fakes/site_repository.rs and conformance/site_repository.rs (uncommitted)
│   └── tests/index_conformance.rs
└── whisper/
    ├── src/rebuild_index.rs (new), src/cli.rs, src/main.rs (changed)
    └── tests/rebuild_index.rs, index_equivalence.rs, index_interrupt.rs, index_timing.rs
docs/
├── usage.md, observability.md, changelog.md, engineering-standards.md (dependency note),
│   README.md
└── arc42/05, 06, 07, 08, 09, 11, 12
Cargo.toml (redb)
```

**Structure Decision**: A new adapter crate, because the index is its own external concern and
Principle IV.4 gives each store one owner crate. `application` owns what must be the same for any
engine: the queries, the encoding of an item, the snapshot, and the order of the rebuild.

## Complexity Tracking

| Item | Why it is needed | Simpler alternative rejected because |
|------|------------------|--------------------------------------|
| A hand-written item codec instead of `serde` (III.1, III.2) | A decoded record must pass the `domain` constructors, so damage is reported, never accepted; it is about a dozen fields and is property-tested. | `serde` would need derives on `domain` types or a parallel set of plain structs plus a format crate, two dependencies to encode twelve fields, with validation still done by hand afterwards. |
| `redb` with one principal maintainer (III.3) | It is the only embedded engine that is pure Rust, transactional with MVCC, and builds on every target (research R1). | SQLite adds C and a mobile C build; LMDB adds C and `unsafe` FFI; `sled` is unmaintained; `tantivy` is a search engine. The store is derived, so a forced engine change costs a new adapter and a rebuild, never data. |
