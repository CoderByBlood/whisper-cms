# Implementation Plan: Plugins and Response Proposals

**Branch**: `026-plugin-response-proposals` | **Date**: 2026-12-22 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/026-plugin-response-proposals/spec.md`

## Summary

Handlers make proposals through two new host functions. WhisperCMS checks each at once and tells the handler if it is refused. The event bus keeps those of handlers that end well, judges them by the rules in the theme's package, and applies the accepted ones to the finished page before it is sent (research R1, R2, R12).

- **A plugin never writes into a page.** Entries of the head and scripts are typed values that WhisperCMS writes. HTML for the body passes the sanitizer of content (R3, R4, R7).
- **Places are found as a browser reads the page**, with the parser that the project has (R5).
- **A status or redirect is decided before the page is made**, so no work is wasted, and the theme never gets the content (R8).
- **Headers** are those of a theme. Caching replaces only the fallback, and a content policy can only make a page stricter (R9).
- **Scripts** need a grant that names their addresses (R7).
- **The order** is `site.plugin_order` (R11). **Development mode** is an option of `whisper serve`, for the own machine only (R13).

The host interface becomes 0.3.2; plugins and themes made before keep working (R14).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only but for the SDK's reviewed bridge (Principle XIV); functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: none new, and none in a new place.

**Storage**: none. Nothing of a proposal is stored. Cleaned snippets are kept in memory, at most 1 MiB, while the server runs.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 and 25 (Complexity Tracking).

| What | How |
|------|-----|
| Checks of proposals | `domain`: each kind, limit, and refusal; property tests: what is accepted and written again is the same, and no script address outside the grant passes |
| Hostile plugins (SC-003) | a million random proposals applied to a page, which is then read by the tree builder of `html5ever`: only what the rules permit was added, and without it the page is the same byte for byte |
| Places | conformance suite: tags in scripts, comments, titles, attributes, and text areas; checked against the full parser |
| Judging and applying | `application`, with fakes: every decision, conflict, order, and the dry run |
| Hidden items (SC-005) | the answers with each kind of proposal, on a site with and without each hidden item |
| Together | `whisper`: serve, validate, build, test, both SDKs with the same pages; SC-004 by comparing with bytes written in the test |
| Speed | timing tests `proposals_timing` for SC-001 and SC-002; benchmarks `proposals/none`, `proposals/apply`, and `proposals/snippet` |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, `adapter-markup`, and `adapter-sandbox` still build for mobile.

**Project Type**: changed: `domain`, `application`, `adapter-sandbox`, `adapter-markup`, `adapter-cache`, `adapter-http`, `adapter-config`, `adapter-toolchain`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`. No new crate.

**Performance Goals**: within 2 % without proposals (SC-001); at most 5 ms more with 20 plugins (SC-002); 95 % of answers under 50 ms.

**Constraints**: model-free request path (VI); the handlers' budget of feature 22 stays; never part of a page.

**Scale/Scope**: 16 proposals for each handler, 16 KB each insertion, 128 KB for each page.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | UX and DX: plugins can change what visitors get, and one can see what they do. **Safety** is protected: a grant, a check of each proposal, the theme's rules, and application by WhisperCMS alone. Scripts, the one kind that leaves the sandbox, need a grant of their own that names addresses. **Performance** is protected by SC-001 and SC-002 as timing tests. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Ports are generic. Without a plugin that may propose, nothing is collected and no page is read. Three benchmarks, and the existing ones for requests must not get slower. |
| 3 | Crates added or changed, circle of each, edges inward | I | No crate and no edge is added. Rules in `domain::proposal`, use case in `application::proposals`, adapters outside. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. `ammonia` and `html5ever` are used where they are, in `adapter-markup`. |
| 6 | Data stores | IV | N/A. |
| 7 | Extension write paths | V | None. A response proposal is for one answer and never persists; it is no change proposal. |
| 8 | No model on the request path | VI | Yes. `application::proposals` becomes a root in `request-path.toml`. |
| 9 | Trust boundaries and capabilities | IX | IX.1–3: plugins stay in the sandbox; `propose-responses` and `add-scripts` must be requested and granted, and uses without a grant are denied and logged. IX.4: no secret is passed. IX.5: a proposal is a typed command in a phase. IX.6: the theme decides by its rules, and WhisperCMS applies; plugins only add. IX.7: rules, order, and grants are read at the start. IX.8: a failed handler loses only its own proposals. IX.9: grants are part of the policy. IX.10: a theme's rules are in its signed package. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: `plugin_order`, `scripts`, and `[accepts]` are versioned and validated. |
| 11 | Deterministic, no global mutable state | XI | Yes. The order is fixed at the start and part of the fingerprint. Kept snippets change no result and no charge (R6). |
| 12 | Administration local-first | XII | N/A for clients; everything works offline. |
| 13 | Tracing, typed errors, containment | XIII | Yes: [library-api.md](contracts/library-api.md), *Telemetry*. No values are recorded. |
| 14 | New `unsafe` | XIV | Only two more imports in the SDK's bridge (Unsafe Register). |
| 15 | Pure logic, no panics, documented | XV | Yes. Checks, judging, and applying are pure. An unchecked proposal cannot be made. |
| 16 | Contracts and their tests | XVI | Below. New ports `InsertionMarkup` and `KeptSnippets` get a fake and a suite; changed ports extend theirs. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two deviations of features 24 and 25 cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms and how each is built and tested | XVIII | Everything on macOS, Windows, and Linux in CI; mobile builds of the four crates above. |
| 19 | Within core scope | Scope | Yes: the core gives the mechanism. Analytics, search metadata, and the like remain extensions. |
| 20 | Quality targets affected | Targets | Request latency, isolation, determinism, optional features, extension API: each by a test named above. |
| 21 | Merge gates switched on / not applicable | Gates | None is new. **Extended**: `source-rules` (request path, exported symbols of the SDK), `benchmarks`, `timing`, `tests`. **Not yet applicable**: mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (proposals, host interface, trace headers), 06 (6.3 with its flow, *apply*), 08 (events, extensions, headers), 09 (AD-097 to AD-101), 10 (S-18, P-22, D-10), 11 (R-31; TD-47 closed; TD-51 extended), 12 (response proposal, insertion, acceptance rules, development mode). |

**New decisions**:

- **AD-097**: Proposals are typed values, checked when they are made, and applied by the host to the finished page.
- **AD-098**: Themes decide by rules in their package, not by code. Silence is acceptance.
- **AD-099**: Scripts need a capability of their own, with granted addresses.
- **AD-100**: A status or redirect is decided before the page is made.
- **AD-101**: The administrator orders plugins in the site configuration; it replaces the order of names of feature 22.

**New risk**: **R-31**: a script at a granted address can change after it was granted, and runs outside the sandbox. Lessened by the separate grant, its plain description, `integrity`, themes that accept no scripts, and content policies of themes and of other plugins. What remains is the administrator's choice.

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| Host interface 0.3.2 | domain, adapter-sandbox | host functions | [host-interface.md](contracts/host-interface.md) |
| Answers and trace headers | adapter-http | HTTP | [http.md](contracts/http.md) |
| `proposal::*` | domain | types, fns | [data-model.md](data-model.md) |
| `InsertionMarkup`, `KeptSnippets` (new); `Surroundings`, `RequestPhases`, `Answers` (changed); `proposals::apply` | application | port traits, fn | [library-api.md](contracts/library-api.md) |
| `site.plugin_order`, `scripts`, `[accepts]`, `whisper serve --development` | whisper, adapter-config | configuration, CLI | [configuration.md](contracts/configuration.md) |
| `propose`, `add_script`, and their types | sdk, sdk/assemblyscript | public API | [sdk.md](contracts/sdk.md) |
| Proposals in test files | whisper, sdk-test | file format | [test-file.md](contracts/test-file.md) |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `crates/sdk/src/wasm.rs` | two more imports in its `unsafe extern "C"` blocks, and their calls | a module reaches the host only through imports (XIV.1, FFI) | the entry of feature 24; `wasm32` only, so tested by built modules |

## Project Structure

### Documentation (this feature)

```text
specs/026-plugin-response-proposals/
├── plan.md, research.md, data-model.md, quickstart.md, progress.md
├── contracts/{host-interface,http,configuration,library-api,sdk,test-file}.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/
│   ├── proposal.rs, proposal/{kind,header,insertion,script,rules,refusal}.rs, extension/order.rs (new)
│   ├── extension/{capability,phase,interface,access,manifest,events,project,trial,version}.rs
│   ├── policy/grants.rs, configuration/{site,fingerprint}.rs, theme/request.rs
├── application/src/
│   ├── proposals.rs, proposals/{collect,apply,trace,ports}.rs (new)
│   ├── extensions/{events,sandbox,invoke,manifest,check,review,build,trial}.rs
│   └── themes/answer.rs, serving/{ports,answer,start}.rs, policy/, configuration/
├── adapter-sandbox/src/host.rs, proposals.rs (new)
├── adapter-markup/src/insertion.rs (new)
├── adapter-cache/src/snippets.rs (new)
├── adapter-http/src/{respond,page}.rs
├── adapter-config/src/{render,test_file}.rs, adapter-toolchain/src/
├── sdk/src/proposal.rs (new), host.rs, wasm.rs, recorder.rs, section.rs; sdk-test/src/
├── testkit/src/{fakes,conformance}/
├── xtask/request-path.toml
└── whisper/src/{cli,serve,validate}.rs, extension/; tests/it/proposals_*.rs (new)
sdk/assemblyscript/assembly/{propose (new),host,index,theme}.ts
docs/  guide/{extensions,themes,configuration,policy,usage}.md, changelog.md, schemas/, flows/, arc42/
```

**Structure Decision**: No crate is added. The rules are in `domain::proposal`, and judging and applying in `application::proposals`, apart from `extensions`, which knows modules, and from `themes`, which makes pages.

## Spec Changes (approved and applied 2026-12-22)

1. **Redirects while the theme fails**: FR-016 allows proposals only on pages that the theme made. A redirect needs no page, so it is followed also while the active theme is in quarantine or busy. Without an active theme it is not.
2. **The proposed status wins on its page**: FR-015 lets the theme's own answer win over every proposal, and FR-007 gives the page the proposed status. The theme decides about statuses by its rules; once it accepts them, a status that its handler sets does not replace the proposed one.
3. **Order across events**: conflicts and insertions follow the plugins' order first, and only then the order of events (R11). FR-015 says *the order of the handlers*, which can be read either way.
4. **Names of `meta` entries**: FR-011 asks for a fixed list of entries. The forms are fixed, and so are the relations of links, but names of `meta` are open except for four, because search engines and social networks invent their own.
5. **Caching, content policies, and links**, asked for by the user in the review of this plan: FR-009 gets one exception, for the fallback of `Cache-Control`, and FR-034 and FR-035 are new (R9).

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | The two new imports run only inside a module. Contract tests run them through built plugins on every platform, but `llvm-cov` cannot measure them (TD-51, as in features 24 and 25) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | The new functions of the AssemblyScript SDK are not Rust, and no maintained coverage tool exists for it. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |
