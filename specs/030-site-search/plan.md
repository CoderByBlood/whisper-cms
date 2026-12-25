# Implementation Plan: Site Search

**Branch**: `030-site-search` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/030-site-search/spec.md`

## Summary

Visitors search the published content at `/search/`, by the rules of the site's language. Themes get a route for the search page and lookups by words.

For this, `tantivy` replaces `redb` as the engine of the content index, for everything that the index does (the user, 2026-12-24). The documents and decisions of earlier features are brought up to date in the same change.

The index also stores the HTML of each item, so that requests read it instead of converting Markdown (the user, 2026-12-24).

- **Engine**: one `tantivy` index for lookups, lists, and words, replaced in one commit. It finds what matches; pure code in `domain` scores it, in whole numbers (research R1, R7, R8, R15).
- **Order of work**: first the new engine with everything as it is, and all present tests, timing tests, and benchmarks passing; then the stored HTML; then search.
- **HTML**: a rebuild stores each item's final HTML and the moment from which it is right. Before that moment the Markdown is rendered as today, so a scheduled post still appears in the links of others on time, and nothing is written while serving (R17).
- **Earlier features**: *Updates to earlier features*, below (R16).
- **Language**: `site.language` chooses the forms of words, own letters, and very common words of 18 languages (R2 to R5, R13).
- **Hidden items** are taken out before anything is counted (R9).
- **Cost**: limits for each search, and at most half of the processors for all (R10).
- **Themes**: page kind `search`, `site.language`, `site.search`, lookups with `words`; both SDKs, test files, and the starter theme (R12).
- **Owner**: `[search]`, `searchable` fields, notices, and the command `whisper search`.

The host interface becomes 0.3.7, and the index schema 10.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: `tantivy` (new, in place of `redb`); `frostem` (new); `icu_locale_core` (in the lock file already, now used directly).

**Storage**: the content index (derived): a `tantivy` index in `index/` in place of one `redb` file.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 29 (Complexity Tracking).

| What | How |
| ---- | --- |
| Words, accents, own letters, scripts without spaces | `domain`: tables of cases; property tests: a word always finds itself, and case, encoding, and accents change nothing |
| Forms (SC-009) | `domain`: at least 20 pairs and 5 unrelated pairs for each language, and the checksum of R2 |
| Reading a search, limits | `domain`: cases; property test with any text: never more than the limits, never a failure |
| Order (SC-006) | `whisper`: the collection of 30 searches in English and two other languages |
| Random sites (SC-007) | `application`, release build: 10,000 against a plain comparison, and again with hidden items added; fewer in the normal run |
| Same text as on the page | `testkit` suite `markup`, and a property test in `adapter-markup` |
| New engine | The present suite `index_store`, archives, equivalence, interruption, timing tests, and benchmarks, with their present limits |
| Index | `testkit` suite `index_store`: searches against a plain comparison, opening during a rebuild, a reader held through rebuilds, several segments, the longest keys, search off |
| Stored HTML (R17) | `application`: on random sites with scheduled, private, and missing targets, at random moments, a page has the same bytes as fresh rendering, also right before, at, and after a target appears; no Markdown is rendered once the moment has come. `domain` and `adapter-markup`: the checksum that asks for a new schema version. `whisper`: timing test, 1,000 different posts, each asked for once |
| Files of the index | `adapter-index`, on every platform: a second process reads during rebuilds, a killed rebuild, damage to each file, a folder for its owner alone, 20 replacements under readers and then no old files left |
| Same order everywhere (FR-014) | `adapter-index`: one checksum over the results and scores of 2,000 searches, on every platform |
| Documents of earlier features | `xtask`: no present document names `redb` (R16) |
| Page, `/?s=`, settings, themes in both languages, command | `whisper`: whole server |
| No search in any output (FR-016) | `whisper`: a marked word is searched for in logs, metrics, traces, and errors |
| Speed (SC-001 to SC-004) | timing tests `search_timing` in `whisper` |
| Search off (SC-005) | the existing benchmarks and timing tests, and one benchmark with search on: `search/words` |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, `adapter-index`, and `adapter-markup` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-config`, `adapter-index`, `adapter-markup`, `adapter-http`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`.

**Performance Goals**: SC-001 to SC-005.

**Constraints**: model-free request path; the same result on every platform; 32 MiB for collecting words in a rebuild; an idle server stays under 50 MB. No limit of a present test changes.

**Scale/Scope**: 10,000 posts of 10 KB for all targets. The cost of a search grows with the site.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: visitors find content. **Safety**: hidden items change nothing; searches are not recorded; what was typed is escaped as every value; cost is limited. **Performance**: searches cannot take the processors that pages need (SC-003); nothing is added when search is off (SC-005). |
| 2 | Evidence that new abstractions are zero-cost | VIII | Ports stay generic. Timing tests and benchmarks, above. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules in `domain::search`, use case in `application::search`, fields and lists in `adapter-index`. |
| 4 | New `dyn` uses | II | One, found by CI on Windows: `dyn FileHandle` in `crates/adapter-index/src/folder.rs`. `tantivy`'s trait `Directory` fixes the signature of `get_file_handle`, and a folder of our own has to implement it, to try again what Windows denies while a reader has a file open (R15). Matches are read with concrete types. |
| 5 | New dependencies | III | `tantivy` meets III.3, and the exception for `redb` ends. `frostem` departs from III.3 (Complexity Tracking). `icu_locale_core`. Our own code is a published formula, because the scores of `tantivy` count hidden items and are not whole numbers (R1). |
| 6 | Data stores | IV | The content index stays derived and stays one store; its engine changes, it also holds HTML, and `whisper rebuild-index` creates it from Git. Nothing is migrated (Data Store Register). |
| 7 | Extension write paths | V | N/A: only reading. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | Stored HTML has been through the sanitizer before it is written; the folder of the index becomes private to its owner on macOS and Linux (R-38). Lookups by words need `read-content`, as others do, and give only what visitors see. The visitor's search is untrusted: limited, never part of a key without being normalized, and escaped by templates. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: new settings are in the site's files and are validated. |
| 11 | Deterministic, no global mutable state | XI | Yes: whole numbers, exact versions of rules. `SearchPlaces` belongs to the server, not to the process. |
| 12 | Administration local-first | XII | Yes: everything works without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: `SearchError`; span, counter, and duration without words. |
| 14 | New `unsafe` | XIV | None in our code. `frostem` has none. `tantivy` uses `unsafe` inside, among others to map files into memory, as `redb` did for locks and pages; what that means is R-37. |
| 15 | Pure logic, no panics, documented | XV | Yes. Damaged files made `tantivy` panic, so checksums are checked at each opening; then none did (R15). A `Word` that is not normalized cannot be made. |
| 16 | Contracts and their tests | XVI | Below. No new port; suites `index_store` and `markup` are extended. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two known deviations cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms | XVIII | As above; CI builds and tests as before. |
| 19 | Within core scope | Scope | Yes. Localization stays out; the site's language is a primitive (spec, Constitution Alignment). Recommendation stays with extensions. |
| 20 | Quality targets | Targets | Request latency, index rebuild, memory, determinism, optional features: tests above. |
| 21 | Merge gates | Gates | All present gates apply. New tests of the `timing` gate: `search_timing`, `random_searches_timing`. None is switched on or left out. |
| 22 | arc42 | Docs | 03 (§6 scope wording), 05, 06, 07, 08 (§8.13 and a new concept, search), 09 (six decisions, and those in *Updates to earlier features*), 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [http](contracts/http.md), [host-interface](contracts/host-interface.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `search::*` | domain | public types and functions | Words, forms, reading, order; pure |
| `search::search` | application | use case | One page of results; `SearchError` |
| `ContentIndex`, `IndexRebuild` | application | port traits, extended | `search`, and the words of an item |
| `ContentIndex::content`, `IndexRebuild::put_content` | application | port traits, extended | The stored HTML of an item |
| `IndexStore` | application | port trait, contract changed | Opening works beside other processes; `InUse` only for a second rebuild |
| `SiteIndex` | adapter-index | adapter, replaces `RedbIndex` | The three ports |
| `ContentMarkup::inspect` | application | port trait, extended | Also the text of a body |
| `/search/`, `/?s=` | whisper | HTTP | The search page |
| Host interface 0.3.7 | adapter-sandbox, sdk | extension interface | Kind `search`, lookups with `words`, two facts about the site |
| `[search]`, `site.language`, `searchable` | adapter-config | configuration | Problems and notices |
| `whisper search` | whisper | CLI | Text and JSON |
| Commands that read the index | whisper | CLI, changed | No exit 75 while a server runs |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `tantivy` 0.27, only the features `mmap` and `lz4-compression` | adapter-index | Engine of the content index: records, sorted lists, words, phrases | Widely used; two maintainers; MIT; released 2026-10-17; no advisories; no C; compiles for iOS and Android (checked). Already on the list of crates banned from the core |
| `frostem` `=3.20261223.0`, 18 features | domain | Forms of words | Generated from the present rules of the Snowball project; BSD-3-Clause; no `unsafe`, no dependencies, no I/O; used by `tantivy`; released 2026-12-23. **One publisher: approved by the user on 2026-12-24** (R2) |
| `icu_locale_core` 2.4 | domain | Checking the code of a language | Unicode Consortium; Unicode-3.0; already in the lock file through `url` |

**Leaves**: `redb`, with its exception to III.3 (TD-23).

**The lock file** gets 41 crates and loses `redb`. In a copy of the workspace, `cargo deny` passes for advisories, licences, and sources. For versions it needs two reviewed entries: `itertools` 0.14 (`cedar-policy` has 0.15) and `windows-sys` 0.59 (from `fs4`, the locks of `tantivy`; others have 0.61 and 0.101). Both were approved with this plan.

Not a dependency: 13 lists of very common words of the Snowball project (BSD-3-Clause), copied with their licence (R5).

## Data Store Register

| Store | Classification | Engine and rationale | Owner crate | Backup / rebuild procedure |
|-------|----------------|----------------------|-------------|----------------------------|
| Content index, schema 10 | derived | `tantivy` 0.27: lookups, sorted lists, HTML, and words in one store and one commit (R1) | adapter-index | `whisper rebuild-index`; a start builds a missing, old, or damaged one again. |

## New decisions, risk, and debt (arc42 09 and 11)

- **AD-118** — The content index is a `tantivy` index, for lookups and lists as well as for search. Supersedes the choice of the engine in AD-051, whose rules of rebuilding stay.
- **AD-119** — Search counts only what visitors see, and scores in whole numbers of our own.
- **AD-120** — A site has one language, and its words follow that language's published rules.
- **AD-121** — A word is found with and without its accents, by the forms of both.
- **AD-122** — Searches have places of their own, at most half of the processors and at most eight.
- **AD-123** — The index stores the final HTML of each item with the moment from which it is right. Changes AD-066, which keeps the memory cache and its intervals.
- **R-36** — *Searches are personal*: the words are in the address, so browsers, proxies in front, and plugins that may read requests can see them.
- **R-37** — *Files of the index are mapped into memory*: if another program cuts one short while a server runs, or the disk fails, the operating system may end the server. WhisperCMS never changes a file of the index after writing it, checks all of them when it opens the index, and can always build it again.
- **R-38** — *Whoever can write to `index/` can change pages*: stored HTML is shown as it is. A rebuild makes the folder for its owner alone on macOS and Linux, and on Windows it has the rights of the site directory; the content security policy still applies.
- **TD-55** — *One publisher of the rules of words*: `frostem`; the way out is to generate the same code from Snowball.
- **TD-56** — *Words that search does not understand*: parts of compound words (`Dampfschiff` is not found by `Schiff`), mistyped words, and words of Chinese, Japanese, and Thai as such.
- **TD-57** — *Several conditions read every match*: filters by several terms or fields grow with the site (1.6 ms for 100,000 items). The way out is to walk the shortest list and stop when the page is full.
- **Closed**: TD-23 (`redb` has one principal maintainer) and R-25 (one process per content index). As with earlier ones, the entries go and the numbers are not used again.

## Updates to earlier features

Part of this feature, done with the change of the engine and before search (research R16). `plan.md` and `tasks.md` of finished features stay as they are: they record what was approved and built.

**Decisions and architecture**

| Where | Change |
| ----- | ------ |
| AD-051 | New title: "The Content Index Is Rebuilt Atomically From the Checked-Out Commit". The engine and its rejected alternatives move to AD-118, with why the judgement of `tantivy` changed: "heavy for lookups" was never measured. One writer, any number of readers and processes. Consequences without TD-23 and R-25 |
| AD-053, AD-055 | Lists in place of rows and range scans; a field has a list upwards and one downwards; several conditions read their matches. AD-055 also names search as feature 30, not 41 |
| AD-066 | The HTML comes from the index; the memory cache is in front of it and for the time before the moment. "Keeping results in the index" is no longer rejected, with the reason why (AD-123) |
| AD-056, AD-058, AD-093, AD-114 | Read for statements about the engine; "one range scan" is still true, as part of a list |
| arc42 05, 07 | Content Index: engine, folder instead of one file, any process may read |
| arc42 06 | Ingestion and field queries: lists instead of rows; the rebuild makes the HTML, and a request reads it |
| arc42 08 | *Reuse of Rendered Content*: where HTML comes from. Memory of the index: no fixed cache any more, but files mapped by the system |
| arc42 10 | P-08 to P-10 hold with their present limits |
| arc42 11 | R-25 and TD-23 go; TD-24 and TD-25 speak of a commit instead of a transaction; TD-50 no longer points to TD-23 |
| `engineering-standards.md` | The paragraph *Content index*, and the two new entries of duplicate versions |
| `workspace.dsl`, flows | Read; they name no engine, so nothing is expected to change |

**Specifications**

| Feature | Files | Change |
| ------- | ----- | ------ |
| 001 | `research.md` | One mention of the engine |
| 010 | `spec.md` | FR-001: the HTML is stored too (spec change 6). The edge case "Readers during a rebuild" and the amendment of 2026-12-17: another process reads the last whole index (spec change 4) |
| 010 | `research.md` R1, R2, R3, R7 | Engine, processes, commit, layout: the present decision, the date, and AD-118 |
| 010 | `data-model.md`, `contracts/library-api.md`, `contracts/whisper-cli.md`, `quickstart.md` | `SiteIndex`, `InUse`, exit 75 |
| 011 | `research.md` R4, `contracts/library-api.md`, `contracts/whisper-cli.md` | Lists; commands that read do not exit 75 |
| 012 | `data-model.md`, `research.md` R5, `quickstart.md` | Archive lists |
| 013 | `data-model.md`, `research.md` R8, `contracts/library-api.md`, `contracts/whisper-cli.md`, `quickstart.md` | Lists of fields, exit 75 |
| 014 | `data-model.md`, `research.md` R4 and R6, `contracts/library-api.md` | Addresses are records; lists of authors |
| 015 | `data-model.md`, `research.md` R7 | Redirects are records in order |
| 016 | `research.md`, `contracts/library-api.md` | Where rendering happens: at a rebuild, and at a request only before the moment |
| 018 | `spec.md` (edge case of `rebuild-index` beside a server), `research.md` R6 and R12, `contracts/library-api.md`, `contracts/whisper-cli.md` | Memory of the index; exit 75 only for a rebuild |
| 023 | `research.md` | The comparison with the exception for `redb` |
| 025 | `research.md` R20 | The 4 MiB cache of the index is gone; an item over 512 KiB is read, not rendered, for each request |
| all of these | `progress.md` | One dated line that points to feature 30 and AD-118 |

**Guides**: `usage.md`: commands that read the index work while a server runs; exit 75 is left only for `rebuild-index`, a start that has to build, and extension installs. `changelog.md`: the new engine, that the index is built again at the next start, and that an old `content.redb` can be deleted.

**Code that names the engine**: `Cargo.toml`, `deny.toml`, and the uses of `RedbIndex` and `content.redb` in `whisper`, its tests, and its benchmarks.

## Project Structure

### Documentation (this feature)

```text
specs/030-site-search/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, host-interface, http, library-api, sdk, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/search/ (new: language, word, stem, terms, rank, common/*.txt), address/, theme/, content/field.rs
├── application/src/search.rs (new), index/, content/links.rs, configuration/, serving/, themes/, visibility/
├── adapter-index/src/ rewritten: store, layout, rebuild, reader, search
├── adapter-markup/src/; adapter-config/src/; adapter-http/src/respond.rs
├── sdk/src/theme/{site,found,section}.rs; sdk-test/src/
├── testkit/src/{fakes,conformance}/; xtask/src/ (check of documents)
└── whisper/src/{search (new),serve,validate,cli}.rs, ../pages/search.html (new), ../starters/; tests/it/search_*.rs (new), tests/benchmarks/
sdk/assemblyscript/assembly/theme.ts
docs/  features.md (30), guide/{configuration,themes,extensions,usage}.md, contributing/engineering-standards.md, changelog.md, schemas/search.schema.json, arc42/
specs/ 001, 010 to 016, 018, 023, 025: see Updates to earlier features
Cargo.toml, Cargo.lock, deny.toml
```

**Structure Decision**: No new crate: there is no new external concern. The rules are pure, and the data belongs to the index.

## Spec Changes (approved by the user on 2026-12-24)

1. **Too many searches at once**: the spec says that costly searches do not slow readers, but not what happens to the searches. New edge case: "When there is no place for a search within a second, the search page answers that it is busy and when to try again, and a theme's lookup says so." (R10)
2. **FR-007**, "MUST NOT be able to cost more than a fixed limit", becomes "and its cost MUST be limited by the size of the site (SC-002)". A search has to look at every item that has its words, so no limit is the same for every site. (R10)
3. **FR-004** gets: "A word typed without its accents MUST find the same forms." Without this sentence, leaving out accents would lose 20 % of the forms in French. (R3)
4. **Feature 10, edge case "Readers during a rebuild"**: "another process is told the index is in use" becomes "so does another process". Commands that read the index then work while a server runs. A second rebuild is still refused (FR-006 of feature 10). (R15)
5. **SC-005**, "no page, start, or build of the index costs more than before this feature", gets: "Making the HTML of the items is not a cost of searching and does not count here; a build of the index with it stays under the 60 seconds of SC-004." The new engine alone costs no more: 0.42 s against 0.46 s with `redb`. The HTML adds about 2.5 s for 10,000 posts of 10 KB. (R17)
6. **Feature 10, FR-001**: the index also stores the HTML of each item, and the moment from which it is right. (R17)

**A benchmark that will rise**: `ingestion/rebuild-index` and `ingestion/rebuild-index-full` convert every body, so they will take over 5 % more instructions. The engine comes first and must pass without that. The rise from the HTML is then measured by itself and goes, with its numbers, to the user before an entry in `benchmark-explanations.toml` is made. No tolerance or time limit changes.

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| III.3: more than one maintainer or an organisation (`frostem`) | FR-004 and FR-009 need rules for 18 languages | No crate with these rules meets III.3 (R2). Writing the rules ourselves is against III.2. The rules themselves are maintained by the Snowball project, the version is exact, and the crate is used in one private module |
| XVII.4: platform-specific code covered on its own platform | Lookups by words are built by the SDK inside a module; `llvm-cov` cannot measure it (TD-51, as in features 24 to 29) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | New functions of the AssemblyScript SDK are not Rust. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |

## After Phase 1 Design

Checked again on 2026-12-24, after the change of the engine: every row is answered. Three departures, one of them new (`frostem`); the one for `redb` ends. VII and IX have none.
