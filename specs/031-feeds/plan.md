# Implementation Plan: Feeds

**Branch**: `031-feeds` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/031-feeds/spec.md`

## Summary

The site, each term, each author, and the listing of each declared type get a feed in RSS 2.0 and in Atom 1.0, at the addresses of WordPress. Themes can make feeds, plugins can add to them, and a built-in feed is there whenever a theme has none or fails.

- **Addresses**: a feed's ending is taken off, and the rest is resolved as today. So a feed exists exactly when its page does, and redirects of archives hold for it (research R1).
- **Entries**: the newest visible items with a date (R2). An identity made of the site and the item's file, which nothing else changes (R4).
- **Built-in feed**: two templates in the binary (R5).
- **Themes**: XML templates, a route `feed`, feeds at addresses of their own, and links to feeds on every page (R6, R7, R9).
- **Plugins**: elements of a fixed table, and HTML around texts (R12). The theme's rules decide (R13).
- **Safety**: every feed that a theme made or a plugin added to is read by a strict XML reader and checked before it is sent (R11).
- **Cost**: limits on size (R10), and feeds share the places of searches, so that they cannot slow pages (R15).

The host interface becomes 0.3.8, and the index schema 11, then 12 (AD-055, see `progress.md`).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: `roxmltree` (new).

**Storage**: none new. The content index (derived) has one more setting in its build record. Nothing of a feed is stored.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 30 (Complexity Tracking).

| What | How |
| ---- | --- |
| Endings of addresses, redirects of archives, other spellings | `domain` and `application`: tables of cases; property test: a feed exists exactly when its page does |
| Entries, order, hidden items (SC-004) | `adapter-templates`, release build, as this needs the real engine: 10,000 random sites of `testkit` against a plain comparison, again with hidden items added, each feed read by the independent reader of `testkit`; fewer in the normal run |
| Identities (FR-010) | `domain`: properties and fixed values; `whisper`: after changes of title, slug, date, terms, structure, and theme |
| Whole addresses (FR-006) | `domain`: cases; `adapter-markup`: property test against `html5ever` |
| XML templates | `testkit` suite `templates`: each place of a value, refused places, random values never break the document |
| The check | `testkit` suite `feed_markup`, against the fake and the adapter: one broken feed for each rule |
| Random answers and proposals (SC-009) | `adapter-markup`, release build: 10,000, damaged ones among them; each feed that is sent is read by the independent reader of `testkit` and has only given identities and no script |
| Worst case of size (FR-015) | `adapter-templates`: greatest values everywhere and 100 entries; suite `feed_markup`: with all insertions |
| Failures (SC-010) | `whisper`: a theme that traps, is too slow, answers nonsense, is in quarantine, or is removed; a plugin that does; each time a whole feed with the same identities |
| Themes and plugins in both languages, test files, starter, example of the guide | `whisper`: whole server; the same result in `whisper extension test` |
| Settings, validation, off | `adapter-config`, `application`, `whisper` |
| Speed (SC-001, SC-002) | timing tests `feeds_timing` in `whisper`; a term with 10,000 items of a hierarchical type among them |
| 304 under 1 KB (SC-003) | `whisper` |
| Feeds off (SC-007) | the present benchmarks and timing tests, with their present limits; one new benchmark, `serving/feed` |
| Real readers, a podcast checker, a person with the guide (SC-005, SC-006, SC-008, SC-011) | by hand, [quickstart](quickstart.md) 6 to 8 |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-markup` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-config`, `adapter-index`, `adapter-markup`, `adapter-templates`, `adapter-sandbox`, `adapter-wasm`, `adapter-http`, `sdk`, `sdk-test`, `testkit`, `whisper`.

**Performance Goals**: SC-001 to SC-003, SC-007.

**Constraints**: model-free request path; the same bytes on every platform; an idle server stays under 50 MB. No limit of a present test changes.

**Scale/Scope**: 10,000 posts of 10 KB for all targets.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: visitors follow the site. **Safety**: hidden items change nothing; what extensions make is checked before it is sent; no scripts; no file names or e-mail addresses are shown. **Performance**: feeds have limited places, so pages keep theirs (SC-002). |
| 2 | Evidence that new abstractions are zero-cost | VIII | The port is generic, without `dyn`. Timing tests and benchmarks, above. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules in `domain::feed`, use case in `application::feeds`, XML in `adapter-markup`. `roxmltree` stays inside that adapter. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | `roxmltree` (Dependency Register). |
| 6 | Data stores | IV | N/A: none new, no change of engine. Schema 11 makes the next start build the index again. |
| 7 | Extension write paths | V | N/A: extensions only read, and make response proposals, which change nothing that is stored. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | A theme's feed and a plugin's insertion are untrusted: elements from a fixed table, HTML by the rules of content, and a strict check of the whole. Capabilities are those of pages: `read-content`, `propose-responses`. Identities come only from WhisperCMS. The parser refuses document types, so entities cannot grow. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: `[feeds]` is in the site's files and is validated. |
| 11 | Deterministic, no global mutable state | XI | Yes: a feed depends on content, configuration, extensions, and moment. `CostlyPlaces` belongs to the server. |
| 12 | Administration local-first | XII | Yes: everything works without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: `FeedError`, `FeedFault`; spans and metrics of pages; a theme's failure counts towards quarantine and readers get the built-in feed. |
| 14 | New `unsafe` | XIV | None. `roxmltree` forbids it in itself. |
| 15 | Pure logic, no panics, documented | XV | Yes. A feed that was not checked cannot be sent (`CheckedFeed`), and an identity of another origin cannot be made. |
| 16 | Contracts and their tests | XVI | Below. New port `FeedMarkup` with a fake and the suite `feed_markup`; suite `templates` extended. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two known deviations cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms | XVIII | As above; CI builds and tests as before. |
| 19 | Within core scope | Scope | Yes: the core has visibility, identity, addresses, and a plain feed; presentation belongs to themes and plugins (spec, Constitution Alignment). |
| 20 | Quality targets | Targets | Request latency, determinism, optional features, extension API: tests above. |
| 21 | Merge gates | Gates | All present gates apply. New tests of the `timing` gate: `feeds_timing`, `random_feeds_timing`. New benchmark: `serving/feed`. None is switched on or left out. |
| 22 | arc42 | Docs | 03, 05, 06 (a flow for feeds), 08 (§8.2, §8.3, §8.7, and a new concept, feeds), 09, 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [http](contracts/http.md), [host-interface](contracts/host-interface.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [test-file](contracts/test-file.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `feed::*`, `html::whole` | domain | public types and functions | Feeds, identities, elements, whole addresses; pure |
| `feeds::make` | application | use case | A finished feed; `FeedError` |
| `Visitors::{resolve, entries}` | application | use cases, extended and new | Addresses of feeds, and what is in them |
| `FeedMarkup` | application | **new port trait** | `check`, `insert`; `FeedFault` |
| `TemplateEngine` | application | port trait, extended | XML templates |
| Feeds, `/?feed=` | whisper | HTTP | [http](contracts/http.md) |
| Host interface 0.3.8 | adapter-sandbox, sdk | extension interface | Routes, facts, XML templates, insertions, events |
| `[feeds]`, `[accepts.feeds]` | adapter-config, application | configuration, manifest | Problems |
| `whisper address resolve`, `whisper theme render` | whisper | CLI, extended | Feeds |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `roxmltree` 0.21 | adapter-markup | Reading a finished feed strictly | Widely used (68 million downloads in 90 days); two owners; MIT or Apache-2.0; released 2026-12-11; no advisories; no `unsafe`; adds only itself to the lock file. Refused all 21 documents that must be refused, where the more used `quick-xml` let 17 through (R11) |

## New decisions, risk, and debt (arc42 09 and 11)

- **AD-124** — A feed is found through its page: it has no record of its own in the index.
- **AD-125** — The identity of an entry is made of the site's host and the item's file, and of nothing that authors change often.
- **AD-126** — Feeds have a built-in form, a theme's form, and plugins' additions, as pages have; WhisperCMS checks the finished feed, and falls back to the built-in one.
- **AD-127** — Themes write XML in templates of their own sort, in which every value is escaped.
- **AD-128** — What plugins add to feeds comes from a fixed table of elements.
- **AD-129** — Feeds and searches share the places for costly requests. Extends AD-122.
- **R-39** — *An identity is lost with a file's name or a site's host*: renaming a file or moving to another host makes entries new for readers once. The guides say so.
- **TD-58** — *Changed feed words are not redirected*: after a change of `feeds.base`, only redirects that the owner writes lead from the old addresses.
- **TD-59** — *Hierarchical items have no list by date*: a feed of them reads all of a term or type (R2). The way out is one more list in the index.

## Project Structure

### Documentation (this feature)

```text
specs/031-feeds/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, host-interface, http, library-api, sdk, test-file, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/feed/ (new: format, identity, element, limits), address/, html/whole.rs (new), theme/, template/, proposal/, extension/{version,events}.rs
├── application/src/feeds/ (new: make, facts, ports, built_in), visibility/, themes/, proposals/, serving/, extensions/, configuration/, index/
├── adapter-markup/src/feed/ (new: check, insert); adapter-templates/src/xml.rs (new)
├── adapter-config/src/; adapter-index/src/; adapter-http/src/; adapter-sandbox/src/; adapter-wasm/src/
├── sdk/src/; sdk-test/src/; testkit/src/{fakes,conformance}/
└── whisper/src/, pages/{feed.rss,feed.atom}.xml (new), pages/layout.html, starters/; tests/it/feeds_*.rs (new), tests/benchmarks/serving.rs
sdk/assemblyscript/assembly/
docs/  features.md (31), guide/{configuration,themes,templates,extensions,usage}.md, changelog.md, schemas/, arc42/
Cargo.toml, Cargo.lock
```

**Structure Decision**: No new crate. Reading XML is the same concern as reading HTML, which `adapter-markup` has, and both need the same rules for HTML in content.

## Spec Changes (approved by the user on 2026-12-25)

1. **Items without a date**: FR-002, "MUST have the newest items that this shows", gets "that have a date". Only items of hierarchical types can lack one, and a feed is a sequence in time (R2).
2. **Too many requests at once**: new edge case: "When there is no place for a feed within a second, the reader is told to come back, and when." Readers do that by themselves. Without it, large feeds could slow the pages (R15).
3. **Hundreds of terms**: the edge case "A very long text" gets: "Of an entry with so many terms that they would pass the size for one entry, the first ones are named." An item may have any number of them (R10).
4. **Accepted status at a theme's own feed address and errors**: FR-007 speaks of "every feed that is sent". The short text with an error or a status is no feed and is not sent as one. No wording changes; this is how it is read.

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | New functions of the SDK inside a module; `llvm-cov` cannot measure them (TD-51, as in features 24 to 30) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | New functions of the AssemblyScript SDK are not Rust. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |

## After Phase 1 Design

Checked again on 2026-12-25: every row is answered. No new departure; the two are those of earlier features. VII and IX have none.

**Not measured yet**: the cost of a whole feed under load (SC-001, SC-002), and of a hierarchical type with 10,000 items. The first tasks measure both, before themes and plugins are added. If a target is missed, the code changes, not the target.
