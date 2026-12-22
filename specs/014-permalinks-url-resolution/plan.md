# Implementation Plan: Permalinks and URL Resolution

**Branch**: `014-permalinks-url-resolution` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/014-permalinks-url-resolution/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Give every item one canonical address and resolve request addresses from the index alone.
`site.toml` gains `[permalinks]` (the posts' structure, the category, tag, author, date, and page
bases, and `per_page`), a `base` and `permalink` for each type, and a `base` for each taxonomy
(research R1). A new pure module, `domain::address`, parses structures, computes addresses of
items, term archives, listings, date and author archives, and numbered pages, writes them
percent-encoded in composed form, and parses requests, refusing malformed ones before any lookup
(R2, R3). `check_content` reports address collisions and items that take an archive's or numbered
page's shape (R7). The rebuild stores every item's, term's, and listing's address in a new
`addresses` table keyed by its case-folded key, plus an `author_items` table (R4, R6; schema
version 5). `Visitors::resolve` looks up the exact key first, then recognizes date archives,
author archives, and numbered pages by shape and checks them with one range scan, answering
found, redirect to the canonical address, or not found, with hidden content answered as missing
(R5). `whisper address resolve` and an address column in `content list` show the results (R9).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe
Rust only (Principle XIV), functional style (Principle XV); tooling per
`docs/contributing/engineering-standards.md`

**Primary Dependencies**: no new ones. Percent-encoding is about 40 lines written here (research
R3); `unicode-normalization` (already in `domain`) composes and folds; `redb` in `adapter-index`;
`jiff`, `clap`, `serde_json`, `tracing`, `thiserror`.

**Storage**: the content index (derived) gains `addresses` and `author_items` tables and an
address in each item and term record; schema version 5 (R4, R6, R8). No new store.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: `Structure::parse` over every refusal of FR-004; `Permalinks::item` for every token and
  each WordPress setting of SC-005; property tests that a written address parses back to its key,
  that writing is canonical, and that a valid item's address is never reserved;
  `RequestPath::parse` over every `Malformed` case, a 2,048-byte boundary, and generated paths.
- `application`: the site schema (permalinks, bases); `check_content` over a collision catalogue
  (SC-003); the codec with addresses; `Visitors::resolve` over the fake for every target, outcome,
  and hidden case; a resolution suite comparing every answer with a reference model computed from
  the files at several moments (SC-002); `resolve_address` refusals.
- `index_store` conformance: `by_address`, `between`, `by_author` against a reference on
  `FakeIndexStore` and `RedbIndex`, with a broken fake per rule.
- The equivalence gate's snapshot gains the new tables.
- `whisper address resolve`, `content list`, `validate`, and `rebuild-index` end to end, JSON
  checked against `docs/schemas/address-resolution.schema.json`; the timing test extended for
  SC-001 and SC-004.

**Target Platform**: Both. Nothing platform-specific is added; the `mobile` guardrail builds the
changed crates for Android and iOS.

**Project Type**: `domain` (address rules), `application` (schema, checks, port, codec, rebuild,
`Visitors::resolve`, `resolve_address`), `adapter-index` (tables, queries), `testkit` (fake,
conformance, samples, reference model), binary `whisper` (`address resolve`, `content list`).

**Performance Goals**: SC-001: any resolution under 10 ms on 10,000 items and 500 terms (one point
read, at most one range scan). SC-004: addresses add at most 10 % to a full rebuild.

**Constraints**: hidden content answered exactly as missing (FR-008); malformed requests refused
before any index read (FR-010); answers a function of commit, configuration, and moment (FR-007);
a site without the new settings gets WordPress's default addresses.

**Scale/Scope**: structures of 255 characters, requests of 2,048 bytes, 100 items per page,
999,999 numbered pages.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | UX: sites keep their WordPress addresses and see collisions before publishing. Safety is kept: hidden items, empty archives, and pages beyond the last are answered exactly as missing addresses (FR-008, R5), and malformed requests are refused before any lookup (FR-010). Performance: one point read and at most one range scan per resolution (SC-001). No higher priority is traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `Visitors` stays generic over `ContentIndex`; addresses are plain values; no allocation beyond the request's segments. The timing test measures SC-001 and SC-004. |
| 3 | Crates added or changed, circle of each, edges inward | I | No new crate. Changed: `domain`, `application`, `adapter-index`, `testkit`, `whisper`. No new edges. Address rules in `domain`, checks and queries in `application`, tables in the adapter. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. Percent-encoding is written here: small, total, and property-tested (R3). |
| 6 | Data stores | IV | No new store. The content index (derived) changes layout: schema version 5, applied by rebuilding (IV.6). Settings are configuration, only in Git. |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Yes: resolution reads only the index; no model code. |
| 9 | Trust boundaries and capabilities | IX | Requests are untrusted input: parsed with a length limit before decoding, every malformed form refused, never used as a file path (R5). Settings and items come only from verified commits through the existing checks; records are decoded through the `domain` constructors, so a damaged address record is refused. Extensions get no access. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: settings in `site.toml` with its schema, which stays at version 1 because every new setting is optional (R1). |
| 11 | Deterministic, no global mutable state | XI | Yes: resolution depends on commit, configuration, and moment only; the equivalence gate covers the new tables. |
| 12 | Administration local-first | XII | Yes: everything works offline. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.address.resolve` with outcome and target type only, never the address (R10); typed `Malformed`, `Resolution`, new `InvalidValue` and `ProblemCode` variants. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: structures, addresses, request parsing, and shapes are pure functions in `domain`; resolution composes port calls. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. `ContentIndex::{by_address, between, by_author}` in `FakeIndexStore` and the `index_store` conformance suite; the resolution suite against a reference model. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: every refusal has a case; resolution paths are reached through `Visitors::resolve` with fixed cases besides generated ones; damaged records through the codec tests. |
| 18 | Platforms and how each is built and tested | XVIII | macOS, Windows, and Linux in CI; mobile builds by the `mobile` guardrail. The Linux container gate and Windows clippy run before the push. |
| 19 | Within core scope | Scope | Yes: addresses identify content for the server, themes, links, redirects, feeds, and sitemaps. Themes still own routing and presentation (Principle IX): they call resolution and decide what to render. |
| 20 | Quality targets affected | Targets | Request latency (SC-001), rebuild time (SC-004), deterministic delivery and index equivalence (FR-007). |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** none new. **Extended:** index rebuild equivalence covers addresses and authors. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (17, which adds a URL-resolution benchmark), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`domain::address`; the port's new queries); 06 (resolving a request; addresses at rebuild); 08 (new concept: Permalinks and addresses); 09 (new AD-056 "Fixed addresses are stored by folded key; archives and numbered pages are recognized by shape", AD-057 "Address collisions and reserved shapes are content problems"); 10 (quality scenario: resolution latency); 11 (TD-28: listings of an empty kind are not found, including the home address, until reading settings, feature 55); 12 (glossary: permalink, structure, canonical address, address key, archive base, listing, numbered page, resolution). No C4 change; `cargo make check-diagrams` confirms. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `Segment`, `Token`, `Structure`, `PerPage`, `Permalinks`, `Address`, `AddressKey`, `Target`, `Paged`, `RequestPath`, `Malformed`, `Resolution`, `AddressContext` | domain | types, pure fns | data-model.md, contracts/library-api.md |
| `SiteConfiguration::{permalinks, with_permalinks}`, `ContentType::{base, permalink}`, `Taxonomy::base`, `InvalidValue::{BadStructure, SameBase}` | domain | types | data-model.md |
| `SITE_SCHEMA` (permalinks, bases); `ProblemCode::{AddressCollision, ReservedAddress, NoAddress, BadStructure, SameBase}` | application | schema | data-model.md; docs tests |
| `check_content` (address problems) | application | fn | contracts/library-api.md |
| `INDEX_SCHEMA_VERSION` = 5, `IndexBuild.permalinks`, `IndexedItem.address`, `IndexedTerm.address`, `ContentIndex::{by_address, between, by_author}`, codec, `rebuild_index`, `snapshot` | application | port, fns, types | contracts/library-api.md; `index_store` suite |
| `Visitors::{resolve, address}`, `resolve_address`, `AddressReport`, `ListedItem.address` | application | view, use case | contracts/library-api.md |
| `RedbIndex` (`addresses`, `author_items`, queries) | adapter-index | adapter | the port's contract |
| `FakeIndexStore`, `conformance::index_store`, `content::sample_permalinks`, the resolution reference model | testkit | fake, conformance, samples | contracts/library-api.md |
| `whisper address resolve`; `content list` addresses; `validate` and `rebuild-index` output | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

No new dependencies.

## Data Store Register

| Store | Classification | Engine and why | Owner | Rebuild or backup |
|-------|----------------|----------------|-------|-------------------|
| Content index (changed) | **Derived** | `redb`, as in feature 10; `addresses` and `author_items` tables added (R4, R6) | `adapter-index` | Schema version 5: an older index is reported stale and rebuilt by `whisper rebuild-index` (IV.6). Never backed up. |

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/014-permalinks-url-resolution/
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
│   ├── src/address.rs (new) and src/address/{structure,address,request,permalinks}.rs (new),
│   │   src/content/{kind,taxonomy}.rs (bases), src/configuration/{site,invalid}.rs
│   └── tests/it/{structure,addresses,request_path}.rs (new); configuration tests
├── application/
│   ├── src/configuration/{schema,validate}.rs (permalinks), src/content/check.rs and
│   │   src/content/addresses.rs (new: collisions), src/index/{ports,codec,rebuild,snapshot}.rs,
│   │   src/visibility.rs, src/visibility/resolve.rs (new), src/visibility/list.rs
│   └── tests/it/{permalink_config,address_check,resolve,address_report}.rs (new); index and
│       visibility tests (extended)
├── adapter-index/
│   ├── src/{tables,rebuild,reader}.rs (addresses, author_items, queries)
│   └── tests/it/conformance.rs, files.rs (version 4 index is stale)
├── testkit/
│   ├── src/fakes/index_store.rs, src/conformance/index_store.rs, src/content.rs,
│   │   src/resolution.rs (new: reference model)
│   └── tests/it/index_conformance.rs (broken fakes)
└── whisper/
    ├── src/address_resolve.rs (new), src/{cli,main,content_list,rebuild_index}.rs
    └── tests/it/address_resolve.rs (new); validate_content, rebuild_index, content_list,
        index_equivalence, index_timing (extended)
docs/
├── configuration.md, content.md, usage.md, observability.md, changelog.md, README.md
├── schemas/address-resolution.schema.json (new)
└── arc42/05, 06, 08, 09, 10, 11, 12
```

**Structure Decision**: No new crate. Addresses are rules of the content model, so `domain`;
collisions, resolution, and the port are `application`'s; the tables that make resolution fast are
the adapter's (Principle I).

## Complexity Tracking

No deviations.

**Spec wording changed by this plan** (research R1, R5, R6, R7): `{category}` is for posts only,
since categories classify only posts (FR-001); a hierarchical type's addresses use its items'
slugs, as pages' do (FR-002); collisions with date archives, author archives, and numbered pages
are found by shape, whether or not that archive exists yet, so a page `2026` is reported (FR-005,
US3 scenario 2, which said the opposite); date and author archives hold posts, or a dated type's
items, only (FR-009a). The spec is updated with these; its approval is to be given again with the
plan's.
