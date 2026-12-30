# Implementation Plan: Repairs to Pages and Feeds

**Branch**: `089-page-feed-repairs` | **Date**: 2026-12-30 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/089-page-feed-repairs/spec.md`

## Summary

The guard of templates reads names, scripts, drawings, and addresses as browsers do, and refuses a value where browsers could read a place in two ways. The first look at HTML knows every end of a comment and of a raw element. The index names the program that built it. Feeds read only the texts that they show, and the two slowest checks get a margin.

- **Names, `super()`, scripts, addresses, refreshes, HTMX**: more states in the guard (research R2 to R4, R6, R7).
- **Drawings, formulas, choices**: only what is the same in both readings of a browser is accepted (R5). This also closes six gaps that the review did not name (R1).
- **Cleaning**: `scan` hides nothing from the limit of attributes (R8).
- **Index**: the program's version is part of its record; schema version 20 (R9).
- **Feeds**: dates first, then the texts of the entries shown (R10).
- **Speed**: measures in order of their share, each kept only if it saves time (R11, R12). CI shows the times of passing tests (R13).

The host interface stays 0.3.16.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: none new. `testkit`, which only tests use, also uses `html5ever`, which `adapter-markup` and the tests of `adapter-templates` use already.

**Storage**: the content index (derived), with one more field in its record and shorter keys for archives.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the known deviation (Complexity Tracking).

| What | How |
| ---- | --- |
| Every case, and what stays possible (FR-001 to FR-007, SC-001) | `adapter-templates`: a table of R1 and of [the contract](contracts/templates.md), with line, column, and advice |
| What nobody thought of (FR-008, SC-002) | `adapter-templates`: 10,000 rough random templates against the tree builder of `html5ever`; 100,000 in the release build. The present million of orderly ones stays |
| HTMX (FR-009 to FR-011, FR-013) | `domain`: the table of names, with and without `data-`. `adapter-templates`: each in a template, in small letters and capitals. `adapter-config`: `[html]` refuses them |
| Messages (FR-012) | The tables above; the guide's examples are tested as today |
| Same pages (SC-003) | `whisper`: the present tests of the default theme and the examples; a comparison of all their pages with those of the commit before, once by hand |
| Comments, raw elements (FR-014, FR-015, FR-017) | `adapter-markup`: tables; `scan` against the tokenizer for random HTML; the three attacks in `complexity_timing` |
| Insertions (FR-016) | `adapter-markup`, and `whisper`: the page is the same as without it |
| Index of another version (FR-018, SC-004) | `application`: `same_site`, and a start with an index of another program, of another schema, and of the same. `adapter-index`: the record. `whisper`: the report, the second start, commands |
| Feeds (FR-019, SC-005) | `application`: the fake counts full texts; random sites give the same entries as a plain comparison. `whisper`: `feeds_timing` with 10,000 pages with parents |
| Speeds (FR-020, FR-021, SC-006) | `feeds_timing` and `index_timing`, unchanged but for printing their times; the tests that compare feeds and indexes byte for byte |
| Checking a theme (SC-007) | `templates_timing`, where a hundred templates are compiled: its limit stays, and its time is compared with the commit before |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, `adapter-index`, `adapter-markup`, and `adapter-templates` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-templates`, `adapter-markup`, `adapter-index`, `testkit`, `whisper`, `xtask` (one test goes).

**Performance Goals**: SC-005 to SC-007. Measured today on the developer's Mac: a feed that a plugin adds to 3.8 ms; categories add 9.3 %. On CI, the runs that failed had 51.5 and 58 ms, and 20.2 %.

**Constraints**: model-free request path; no limit, amount, or number of readers or rounds of a present test changes; CI does not take longer: the random templates of the ordinary tests take a few seconds.

**Scale/Scope**: 10,000 posts or pages.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **Safety**: values cannot become code, and nothing hides from the first look at HTML. **Performance**: feeds and the index get faster, without a check less. **DX**: some templates that were accepted are refused, with a line and advice. |
| 2 | Evidence that new abstractions are zero-cost | VIII | No new abstraction on the path of a request. The guard runs when a theme is checked, not for a page; the benchmarks of pages and feeds keep their tolerance. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Names of HTMX in `domain`; the program's version, the feed's order, and the start in `application`; guard, cleaning, and index in their adapters. No new edge between crates of the product. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None new; see the register for `testkit`. |
| 6 | Data stores | IV | See the register: the index stays derived and is built again by itself. |
| 7 | The server creates only operational data | V | Yes: it writes only its own index. |
| 8 | No model on the request path | VI | Yes. |
| 9 | Trust boundaries and capabilities | IX | Themes, plugins, and content stay untrusted. The guard and cleaning get stricter; no capability changes. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: `[html]` refuses more names. |
| 11 | Deterministic, no global mutable state | XI | Yes: an index is used only if the same program made it from the same commit. |
| 12 | Administration local-first | XII | Yes: checks work without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: `ListError::OtherProgram`, `IndexUse::Renewed`; refusals name file, line, and column. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: the guard's states are values, and its steps are functions of them. |
| 16 | Contracts and their tests | XVI | Below. No new port. The suites of `TemplateEngine` and `InsertionMarkup` get the new cases. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The known deviation covers the SDK and the starters. |
| 18 | Platforms | XVIII | All, with the same code; CI runs the tests on the three of the server and builds for mobile. |
| 19 | Within core scope | Scope | Yes: it repairs primitives of the core. |
| 20 | Quality targets | Targets | Request latency of feeds: `feeds_timing`. Startup: only the first start after an update builds the index. |
| 21 | Merge gates | Gates | All present gates apply. The check that names the former engine goes, as agreed (FR-022); no rule of the constitution depended on it. New in `timing`: the rough random templates and the feed of content with parents. |
| 22 | arc42 | Docs | 05, 06, 08, 09, 11. No diagram changes. |

## Contracts

Details: [library API](contracts/library-api.md), [what theme authors see](contracts/templates.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `html::{HtmxUse, htmx_use}` | domain | public fn, new | What an attribute of HTMX holds |
| `html::AttributeName::parse` | domain | public fn, changed | Refuses attributes that HTMX runs |
| `index::IndexBuild::program`, `PROGRAM`, schema 20 | application | stored record, changed | Which version built the index |
| `visibility::ListError::OtherProgram` | application | error, new | Another version built it |
| `serving::IndexUse::Renewed` | application | public type, changed | Built because of an update |
| `Visitors::entries` | application | use case, same result | Reads only the texts that it gives |
| `TemplateEngine` | application | port trait, stricter | Refuses more templates |
| `InsertionMarkup::snippet` | application | port trait, stricter | Refuses a comment without an end |
| Report of a start, messages of commands | whisper | CLI | [What authors see](contracts/templates.md) |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
| ----- | ------- | ------- | -------------- |
| `html5ever` (in the workspace already) | `testkit` | The tree that a browser makes of a page, for the tests of two crates | Already used and checked; its reader is independent of the guard |

## Data Store Register

| Store | Class | Engine, and why | Owner | Backup or rebuild |
| ----- | ----- | --------------- | ----- | ----------------- |
| Content index (changed: one more field; shorter keys of archives, if they save time) | Derived | `tantivy`, as before | `adapter-index` | The next start, or `whisper rebuild-index` |

## New decisions, risks, and debt (arc42 09 and 11)

- **AD-188**: Where browsers can read a place in two ways, the guard accepts only what is the same in both. Extends AD-085.
- **AD-189**: An index belongs to the version of the program that built it.
- **R-28** (*A value escapes its place*) names the rough random templates and the new states.
- **New debt**: values in `hx-vals` as JSON are refused, although an escaper of their own could permit them. Paid when somebody needs it.

## Project Structure

### Documentation (this feature)

```text
specs/089-page-feed-repairs/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/library-api.md, contracts/templates.md
└── tasks.md             # by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/html/                  # names of HTMX
├── application/src/
│   ├── index/                        # program in the record; names of terms once
│   ├── visibility.rs, visibility/list.rs   # entries; OtherProgram
│   ├── serving/start.rs              # Renewed
│   └── feeds/                        # what is checked again
├── adapter-templates/src/            # html.rs, analyse.rs, escape.rs
├── adapter-markup/src/               # tags.rs, insertion.rs, feed/
├── adapter-index/src/                # record, keys of archives
├── testkit/src/                      # tree, rough random templates, counting fake
├── whisper/                          # report, timing tests, examples
└── xtask/tests/it/                   # doc_engine.rs goes
.config/nextest.toml                  # times of passing timing tests
docs/guide/                           # templates, themes, usage; docs/changelog.md
docs/arc42/                           # 05, 06, 08, 09, 11
```

**Structure Decision**: no new crate and no new edge between crates of the product. Two adapters both follow a script's states (R4, R8), about twenty lines each: one reads a template character by character, the other looks for places in a text, and adapters do not use each other (I).

## Complexity Tracking

| Departure | Why it is needed | Simpler alternative, and why not |
|-----------|------------------|----------------------------------|
| XVII.4: platform-specific code covered on its own platform | The starters' and the SDK's code runs inside WebAssembly, which `llvm-cov` cannot measure (TD-51, as in features 24 to 40) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |

## After Phase 1 Design

Checked again on 2026-12-30: every row is answered. VII and IX have no departure.

**Measured or tried**: every case of R1, the three attacks of R8, both speeds here, and where their time goes.

**Not known yet**: how close CI usually is to the two limits, as it does not show the times of passing tests, and how much the measures of R11 and R12 save. The first tasks print the times and try the measures. If 40 ms or 16 % cannot be reached, the user decides; the limits stay in any case.
