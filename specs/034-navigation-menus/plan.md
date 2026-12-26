# Implementation Plan: Navigation Menus

**Branch**: `034-navigation-menus` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/034-navigation-menus/spec.md`

## Summary

Menus are lists in `site.toml`, and `[menu_locations]` says where a theme shows each. The host works out what visitors see of them; the theme gives them their look.

- **Rules**: pure, in `domain::menu`. What visitors see of a target comes from `Visitors`, as everywhere (research R2).
- **Speed**: the menus of a commit are prepared once and kept until one of their targets appears. A page only marks its own entries (R3, R4).
- **Templates**: every template gets `menus`. The template language gets the recursive loop of Jinja, as five levels cannot be written well without it (R5, R6).
- **Themes**: `[templates.locations]` in the manifest, inherited by children (R7). Code sees which locations are filled, and can look inside (R8).
- **Plugins**: a new proposal for entries at the start or the end, made before the page is (R9).
- **Without a theme**: built-in pages show the menu for `primary` (R10).
- **Checks**: `whisper validate`, a warning of the server, and `whisper menu show` (R11, R13).
- **Default theme**: a header menu with `<details>`, and a footer menu; version 0.1.1 (R12).

The host interface becomes 0.3.11. The index schema stays at 13.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK and starter.

**Primary Dependencies**: none new.

**Storage**: none new. Menus are in `site.toml`; what is prepared of them is kept in memory.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 32 (Complexity Tracking).

| What | How |
| ---- | --- |
| Rules of showing and marking (FR-009 to FR-014) | `domain`: each rule, and properties. `application`, release build: 10,000 random menus against a plain reading in `testkit` (SC-004); fewer in the normal run |
| Settings (FR-001 to FR-008, FR-029) | `application`, `adapter-config`: every row of [configuration](contracts/configuration.md), with its place |
| Keeping (FR-010) | suite `rendered_items`, for the fake and `adapter-cache`; `whisper`: a scheduled item just before and at its moment |
| Recursive loops (FR-017, FR-018) | suite `template_engine`; `adapter-templates`: every refused form, endless recursion, hostile labels in every place |
| Locations, children, old themes (FR-015, FR-019 to FR-022) | `domain`, `application`; a theme without locations gets the same bytes |
| Hidden targets (SC-003) | `whisper`: each way to be hidden, every page kind, theme and built-in, byte for byte against a site without the entry |
| Changed addresses (SC-002), changed theme (SC-009) | `whisper`: slug, parent, title, date, permalinks; every link is followed and gives 200 at once |
| Plugins (FR-028, FR-034 to FR-038, SC-010) | `domain`: parsing hostile input; `application`: every decision; `whisper`: every combination of proposing, refused, and failing, in both SDKs |
| Built-in pages (FR-027, SC-011) | `whisper`: without a theme, and while one fails |
| Reachability (SC-005) | `whisper`: from the front page to every visible item, over 20 pages at the top |
| Accessibility (SC-006) | the present check in a browser, with menus of three levels, open and closed |
| Guide (FR-033) | `whisper`: the example from the guide's text |
| Speed (SC-007, SC-008) | timing test `menus_timing`; new benchmark `serving/menus`; the present benchmarks with their present limits |
| People (SC-001) | by hand, [quickstart](quickstart.md) 7 |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-config` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-config`, `adapter-cache`, `adapter-templates`, `adapter-http`, `sdk`, `sdk-test`, `testkit`, `whisper`, the AssemblyScript SDK, and the default theme.

**Performance Goals**: SC-007, SC-008.

**Constraints**: model-free request path; no reading of the index for menus while what is kept holds; no limit of a present test changes; CI keeps its jobs and stays at about 15 minutes.

**Scale/Scope**: 32 menus with 500 entries each; 16 locations of a theme.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: visitors find their way. **Safety**: only `Visitors` tells of content; addresses are checked by the rules for content; recursion keeps the engine's limits. **Performance**: prepared once, marked for each page; a site without menus does nothing more. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Generic ports, no `dyn`. The present serving benchmarks, `serving/menus`, and `menus_timing`. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules in `domain`, use cases in `application`, positions in `adapter-config`, keeping in `adapter-cache`, loops in `adapter-templates`, passing proposals on in `adapter-http`, command and pages in `whisper`. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. |
| 6 | Data stores | IV | N/A: none new. What is kept in memory can be made again at any time. |
| 7 | Extension write paths | V | N/A: extensions only read and propose. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | Yes. Plugins propose under the present right, each proposal is checked when it is made, and the theme decides (IX.6). They cannot change or see an entry. A theme's code needs `read-content` to look inside. What templates get is what every visitor may see. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: menus are in `site.toml`, with its schema. |
| 11 | Deterministic, no global mutable state | XI | Yes: commit and moment give the menus; what is kept belongs to one served commit. |
| 12 | Administration local-first | XII | Yes: every command works without a network, and none visits an address. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a typed problem with its place for each mistake; a missing target costs its entry and a warning; preparing runs in the span `whisper.menus.prepare`. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `domain::menu` is pure and total. Depth and size are limited before anything walks a menu. |
| 16 | Contracts and their tests | XVI | Below. No new port. `RenderedItems`, `TemplateEngine`, and `Answers` are extended, with their fakes, and with the suites of the first two; `Answers` has none, and is tested through `application` and `adapter-http`. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two known deviations cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms | XVIII | As above. |
| 19 | Within core scope | Scope | Yes: only the host knows what visitors may see. The look is the theme's. |
| 20 | Quality targets | Targets | Request latency, startup time, determinism, error transparency, extension API, accessibility: tests above. |
| 21 | Merge gates | Gates | All present gates apply. New in the `timing` gate: `menus_timing`, `random_menus_timing`; in `benchmarks`: `serving/menus`. `accessibility` checks the default theme with menus. Accessibility of admin clients stays not applicable. |
| 22 | arc42 | Docs | 05, 06 (§6.3), 08 (§8.2, §8.4, §8.7, §8.13), 09, 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [host-interface](contracts/host-interface.md), [http](contracts/http.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `menu` | domain | public types and functions, new | What is shown, and what is marked; pure |
| `theme::Locations`, `Proposal::Menu`, `Lookup::Menu`, `AcceptanceRule::Menus` | domain | public types | [data model](data-model.md) |
| `menus::{prepare, for_page, review_menus}` | application | use cases, new | Menus of a moment and of a page; what is wrong with them |
| `RenderedItems` | application | port trait, extended | Keeps prepared menus |
| `TemplateEngine` | application | port trait, extended | Recursive loops; which fields of a value are read |
| `Answers` | application | port trait, extended | Entries of plugins reach the page |
| `[menus]`, `[menu_locations]` | application | site configuration | [configuration](contracts/configuration.md) |
| `[templates.locations]`, `accepts.menus` | application | manifest | Host interface 0.3.11 |
| Host interface 0.3.11 | domain, sdk | extension interface | `menus`, a lookup, a proposal |
| `whisper menu show` | whisper | CLI | [whisper-cli](contracts/whisper-cli.md) |

## Dependency Register

No new dependency.

## New decisions, risk, and debt (arc42 09 and 11)

- **AD-138**: Menus belong to the site, locations to the theme. The host decides what is shown, the theme how.
- **AD-139**: Menus are prepared once for a commit, hold until a target appears, and are marked for each page.
- **AD-140**: Templates may loop recursively, within the present limits and at one place of the HTML.
- **R-42**: *An entry disappears without anybody noticing*, when its page is deleted or unpublished. `whisper validate` reports it, the server warns, and `whisper menu show` gives the reason.
- **TD-61** (*Pages Beyond the First 20 at the Top Are Not Linked*) is paid: an owner can link them in a menu.
- **TD-63**: *A changed menu needs a restart*, like all of `site.toml`, until servers take over configuration (feature 40).

## Project Structure

### Documentation (this feature)

```text
specs/034-navigation-menus/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, host-interface, http, library-api, sdk, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/  menu.rs, menu/ (new), theme/{locations (new),lookup,request,answer}.rs,
│                proposal/{menu (new),kind,rules,refusal}.rs, extension/{templates,version}.rs,
│                configuration/{site,fingerprint}.rs
├── application/src/  menus.rs, menus/ (new), configuration/menus.rs (new), configuration/{schema,problem}.rs,
│                themes/{answer,built_in,lookup,active,inherit}.rs, serving/{ports,answer,view}.rs,
│                proposals/{apply,collect,trace}.rs, extensions/{manifest,review,templates,events,trial}.rs,
│                templates/port.rs
├── adapter-config/src/; adapter-cache/src/; adapter-templates/src/{parse,analyse,lib}.rs; adapter-http/src/respond.rs
├── sdk/src/; sdk-test/src/; testkit/src/{plain_menus (new),fakes/,conformance/}
└── whisper/  pages/layout.html, starters/, default-theme/ (built and signed again), src/menu.rs (new),
             src/{cli,serve,validate}.rs, tests/it/menu*.rs (new), tests/benchmarks/serving.rs
sdk/assemblyscript/assembly/{theme,propose}.ts
docs/  features.md (34), guide/{menus (new),configuration,themes,child-themes,default-theme,templates,extensions,usage}.md,
       changelog.md, schemas/, arc42/
```

**Structure Decision**: No new crate. `application::menus` is beside `themes`, as built-in pages and the command need it without a theme.

## Spec Changes (approved by the user on 2026-12-25)

1. **When plugins can propose entries** (FR-028): only before the page is made, so in handlers of `request.received` and `content.resolved`. In `response.answering` the menu is already on the page, and the proposal is refused as `too-late`, as a status is (R9).
2. **Which entries are never marked** (FR-013): one with a section, such as `/about/#team`, as several of them would all be current on one page. One with a query is marked only on a request with the same query (R4).
3. **Looking inside a menu from code** (FR-021): which locations are filled is told without a right; what is in them needs `read-content`, as every lookup. Templates need nothing (R8).
4. **Feature 23's template language** gets recursive loops, which it refuses today (R6).

## Complexity Tracking

| Departure | Why it is needed | Simpler alternative, and why not |
|-----------|------------------|----------------------------------|
| XVII.4: platform-specific code covered on its own platform | Lookups and proposals for menus are built by the SDK inside a module; `llvm-cov` cannot measure it (TD-51, as in features 24 to 32) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | New functions of the AssemblyScript SDK are not Rust. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |

## After Phase 1 Design

Checked again on 2026-12-25: every row is answered. The two departures are those that earlier features had. VII and IX have none.

**Tried**: recursive loops in the engine (R6). **Not measured yet**: a page with 200 entries (SC-007). It is among the first tasks.

**What only the project's owner can do**: sign the default theme again, before the pull request.
