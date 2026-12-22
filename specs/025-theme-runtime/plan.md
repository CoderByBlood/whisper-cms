# Implementation Plan: Theme Runtime

**Branch**: `025-theme-runtime` | **Date**: 2026-12-21 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/025-theme-runtime/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

The host finds what an address is, chooses the theme's route, and calls the route's handler in the sandbox. The handler answers with a template and a context, or a redirect. The host checks that answer, renders the template,
and sends the page (research R1, R4, R9).

- **HTML never passes through the theme.** A theme's answer refers to the host's own values by name, `{"$value": "found.item.body"}`. This is what keeps FR-014, and it is also fast (R5).
- **Lookups** are host functions that read the index for the request's moment, with the new capability `read-content` (R4, R6, R7).
- **The active theme** is `site.theme`. Only it is prepared, run, and kept (R14).
- **The order of a request** gets the phase *answer*, so that events come before and after the theme (R10).
- **Assets** are read from the served commit, as media is, at `/assets/`, with versioned addresses through `asset("…")` (R12, R13).
- **Built-in pages** show the content whenever the theme gives no answer, or there is none. The host renders them from templates in the program, and no extension runs (R19).
- **The SDKs** get `theme!` and its AssemblyScript equivalent; `extension new`, `build`, and `test` work for themes. Tests run against a folder with a small site, through the server's own code (R15, R16).

The host interface becomes 0.3.1; plugins made for 0.3.0 keep working (R17).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only but for the SDK's reviewed bridge (Principle XIV); functional style (Principle XV); tooling per
`docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: no new crate and no new tool. `tempfile`, already in the workspace, becomes a normal dependency of `whisper`, for the index of `extension test`, and `serde_json` one of `domain`, to read answers (Dependency Register).

**Storage**: none new. The content index is read, and its schema does not change. The theme and its assets come from the served commit.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of feature 24 (Complexity Tracking).

| What | How |
|------|-----|
| Routes, addresses, answers, lookups, headers | `domain`: every rule and refusal; property tests: `parse` of what is written gives the same, and overlap of two patterns equals "some address matches both" |
| Choosing, data, lookups, rendering, failures | `application`: with fakes, for every page kind; SC-005 by comparing all that a theme gets on a site with and without each hidden item |
| The host functions | the conformance suite `sandbox`, on the fake and on `wasmi` |
| Order of phases, HTTP | `adapter-http`: contracts/http.md, row by row |
| Hostile answers (SC-004) | a million random answers through the check and the rendering; no header or markup that the rules do not allow |
| Built-in pages (SC-011) | every page kind, with a theme that fails in each way, is in quarantine, has no place, is not loaded, and is not named; the HTML is checked for WCAG 2.2 AA by rules (language, headings, landmarks, link texts, and contrast of the colours of both modes) |
| Everything together | `whisper`: serve, validate, build, test, and both starters; both SDKs give the same pages; SC-006 by comparing with bytes written in the test |
| Speed | the timing tests `theme_timing`: SC-001, SC-002, SC-008, SC-010, and SC-011 |

**Target Platform**: server and authoring on macOS, Windows, and Linux. The admin clients are not affected; `domain` and `application` still build for mobile.

**Project Type**: changed: `domain`, `application`, `adapter-sandbox`, `adapter-http`, `adapter-git`, `adapter-templates`, `adapter-config`, `adapter-toolchain`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`. No new crate.

**Performance Goals**: 95 % of answers under 50 ms with 50 visitors at a time on 10,000 posts (SC-001); startup under 1 s with a theme (SC-008); no cost at the start without a theme (SC-010).

**Constraints**: model-free request path (VI); one moment for each answer (FR-013); never part of a page (FR-018); the limits of R7.

**Scale/Scope**: one active theme; at most 200 routes, 1,000 templates, and the package limits of feature 20.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | UX and DX: a site can be seen, and themes are typed. **Safety** is protected by design: a theme reaches published content only, cannot write HTML, and every part of its answer is checked. **Performance** is protected by SC-001, SC-002, SC-008, and SC-010 as timing tests. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `Surroundings` and the ports are generic. Without a theme, no theme code is loaded (SC-010). Benchmarks: choosing a route, building the data of a listing, checking an answer; and the existing request benchmark must not get slower. |
| 3 | Crates added or changed, circle of each, edges inward | I | No crate and no edge between crates is added. Rules in `domain::theme`, the use case in `application::themes`, adapters outside. |
| 4 | New `dyn` uses | II | None. Lookups borrow the request through a generic; it was verified that the engine allows this (R4). |
| 5 | New dependencies | III | None new; `tempfile` and `serde_json` in one more place each. |
| 6 | Data stores | IV | N/A. The index is only read. |
| 7 | Extension write paths | V | None. No function of the host writes anything that persists. |
| 8 | No model on the request path | VI | Yes. `application::themes` becomes a root of `request-path.toml`, and `adapter-sandbox` one of its crates, so the guardrails follow both. No host function names a model. |
| 9 | Trust boundaries and capabilities | IX | IX.1–3: the handler runs in the sandbox under feature 21's limits; `read-content` must be requested and granted. IX.4: no secret, cookie, or visitor's address is ever passed. IX.5: the module is called through a typed entry point in a phase, with work, time, and memory bounded, as events are; it is never called on a thread that serves connections. IX.6: themes own presentation; content's addresses stay the host's. IX.7: loaded at the start only. IX.8: a failure ends only its call, repeated ones quarantine the theme (R9, R-30), and the core keeps serving the content itself (R19). IX.10: the signature is checked at every load, also of assets. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes. `site.theme` is versioned and validated. |
| 11 | Deterministic, no global mutable state | XI | Yes. Theme and routes are fixed at the start. Overlapping routes are refused, so their order means nothing. An answer depends on the commit, the request, and the moment. |
| 12 | Administration local-first | XII | N/A for clients. Building and testing themes works offline. |
| 13 | Tracing, typed errors, containment | XIII | Yes. Span `whisper.theme.answer` with route and outcome; metrics `whisper.theme.answers`, `whisper.theme.answer.duration`, `whisper.theme.lookups`. Typed `AnswerProblem`, `LookupRefusal`, and `Shown`. No query, header, or context value is recorded. |
| 14 | New `unsafe` | XIV | Only in the SDK, as in feature 24: the six imports in `crates/sdk/src/wasm.rs`, whose allowlist entry exists, and the attributes of `theme!`'s exports (Unsafe Register). |
| 15 | Pure logic, no panics, documented | XV | Yes. Routes, answers, and data are pure functions. Private constructors make an unchecked route, status, or header impossible. |
| 16 | Contracts and their tests | XVI | contracts/. Changed ports keep and extend their suites; `Surroundings` gets a fake and a suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two deviations of feature 24 cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms and how each is built and tested | XVIII | Everything on macOS, Windows, and Linux in CI, both starters included. |
| 19 | Within core scope | Scope | Yes: the core gives the runtime. The look of a site is an extension. The built-in pages are a core primitive: they keep the content served when an extension cannot (IX.8), are not configurable, and do not replace the default theme (32). |
| 20 | Quality targets affected | Targets | Request latency, startup, idle memory, isolation, determinism: each by a test named above. |
| 21 | Merge gates switched on / not applicable | Gates | None is new. **Extended**: `source-rules` and `dependency-graph` (the request path), `benchmarks` (three), `timing`, `tests` (theme fixtures in both languages). **Not yet applicable**: mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 03 (visitors get pages), 05 (`application::themes`, changed ports), 06 (6.3 the request, with its diagram; start; testing), 08 (themes, headers, escaping), 09 (AD-091 to AD-096), 10 (S-17, P-20, P-21, D-09), 11 (R-30, TD-51 extended), 12 (active theme, page kind, route, lookup, asset). |

**New decisions**:

- **AD-091**: The host resolves addresses, and themes bind handlers to page kinds. Content wins over a theme's own addresses.
- **AD-092**: A theme's answer is data: a template and a context that refers to the host's values. HTML never passes through a theme.
- **AD-093**: Lookups are host functions that borrow the request's index and moment, under `read-content`.
- **AD-094**: A request gets the phase *answer* between *propose* and *apply*. It changes AD-081.
- **AD-095**: Assets are served from the verified commit, at versioned addresses.
- **AD-096**: Built-in pages, rendered by the host without any extension, show the content when the active theme gives no answer or there is none.

**New risk**: **R-30**: quarantine is the whole theme's, as IX.8 has it. An address whose handler always fails, asked for 5 times in a minute, takes the theme's look away for a minute or longer. The content stays, on the built-in pages (R19). Lessened further by the harness, by logs that name the route,
and by trials that end the quarantine (R9).

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| Host interface 0.3.1 | domain, adapter-sandbox | host functions | contracts/host-interface.md |
| Answers to visitors | adapter-http | HTTP | contracts/http.md |
| `Routes`, `RoutePattern`, `PageKind`, `ThemeAnswer`, `Lookup`, `Assets`, … | domain | types, fns | data-model.md |
| `themes::{ActiveTheme, BuiltInPages, answer, check_site}`, `invoke_judged`, `index_files`, `Visitors::count` | application | fns | contracts/library-api.md |
| `Answers`, `Sandbox`, `RequestPhases`, `TemplateEngine`, `SiteFiles`, `PackageFolder`, `Toolchain` (changed), `Surroundings` (new) | application | port traits | contracts/library-api.md |
| `whispercms::theme`, `theme!` | sdk | public API, macro | contracts/sdk-rust.md |
| `@whispercms/sdk` themes | sdk/assemblyscript | package API | contracts/sdk-assemblyscript.md |
| Test files for themes | whisper | file format | contracts/test-file.md |
| Commands and `site.theme` | whisper | CLI, configuration | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `tempfile` (workspace) | whisper | the folder of the index that `extension test` makes, removed when it ends | already used by four adapters |
| `serde_json` (workspace) | domain | reads the JSON of a theme's answers and lookups, which is untrusted, and writes the data that a theme gets | the de-facto standard (III.2); no I/O; already in the program through seven crates. Added in implementation, agreed on 2026-12-21 |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `crates/sdk/src/wasm.rs` | six more imports in its `unsafe extern "C"` blocks, and their calls | a module reaches the host only through imports (XIV.1, FFI) | the entry of feature 24; `wasm32` only, so tested by built modules |
| `crates/sdk/src/theme.rs` | `#[unsafe(no_mangle)]` and `#[unsafe(link_section)]` in `theme!`'s expansion | the host calls fixed names, and the build reads the section | none, as for `plugin!`: the guardrail does not count attributes |

## Project Structure

### Documentation (this feature)

```text
specs/025-theme-runtime/
├── plan.md, research.md, data-model.md, quickstart.md, progress.md
├── contracts/{host-interface,http,sdk-rust,sdk-assemblyscript,test-file,whisper-cli,library-api}.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/
│   ├── theme/{kind,route,pattern,answer,lookup,header,asset}.rs (new)
│   ├── extension/{manifest,interface,capability,phase,events,trial,project}.rs
│   └── configuration/site.rs, media.rs
├── application/src/
│   ├── themes/{active,answer,built_in,facts,lookup,context,check}.rs (new)
│   ├── extensions/{check,load,invoke,sandbox,events,trial,build,starter}.rs
│   ├── serving/{answer,ports,start}.rs, templates/port.rs
│   └── index/rebuild.rs, visibility.rs
├── adapter-sandbox/src/{host,engine}.rs, theme.rs (new)
├── adapter-http/src/{respond,pages,media}.rs, page.rs (new)
├── adapter-git/src/files.rs              # was media.rs
├── adapter-templates/src/{parse,graph,rewrite,lib}.rs
├── adapter-config/src/test_file.rs
├── adapter-toolchain/src/{cargo,assemblyscript,module,folder}.rs
├── sdk/src/theme.rs, theme/{request,found,answer}.rs (new), section.rs, wasm.rs, recorder.rs
├── sdk-test/src/test.rs
├── testkit/src/{fakes,conformance}/… and packages.rs
├── xtask/request-path.toml
└── whisper/
    ├── pages/{layout,item,listing,not-found}.html (new, embedded)
    ├── starters/{rust-theme,assemblyscript-theme}/ (new)
    ├── src/{serve,validate}.rs, extension/{new,build,test,report}.rs
    └── tests/it/theme_{serve,validate,assets,failures,built_in,sdk,starter,parity,timing}.rs (new)
sdk/assemblyscript/assembly/{theme,site,answer,entry}.ts
docs/  themes.md (new), extensions.md, templates.md, configuration.md, usage.md, changelog.md, schemas/, flows/, arc42/
```

**Structure Decision**: No crate is added. The rules of routes and answers are in `domain::theme`, and the use case is in `application::themes`, apart from `extensions`, which knows modules and not pages.

## Spec Changes (approved and applied 2026-12-21)

1. **Built-in pages**, asked for by the user in the review of this plan: FR-031 to FR-033 and SC-011 are new. FR-004, FR-020, FR-021, SC-010, and the scenarios of User Stories 2 and 3 now show the content where they had a 500 or 503. A site that
   names no theme is also shown on them, in place of *This site has no theme installed yet* (feature 18).
2. **Statuses** of a handler may be 200 to 203 or 400 to 599; the others have no page, are for redirects, or belong to the host.

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | The six new imports and the exports of `theme!` run only inside a module. Contract tests run them through built themes on every platform, but `llvm-cov` cannot measure them (TD-51, as in feature 24) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | The theme API of the AssemblyScript SDK is not Rust, and no maintained coverage tool exists for it. Each export is reached by a fixture theme, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |
