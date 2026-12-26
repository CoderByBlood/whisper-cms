# Implementation Plan: Theme Regions and Widgets

**Branch**: `035-theme-regions-widgets` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/035-theme-regions-widgets/spec.md`

## Summary

Widgets are lists in `site.toml`, one for each region of the theme. The host finds out what each shows to visitors; the theme gives it its look, or uses the plain form that comes with it.

- **Rules**: pure, in `domain::widget`, with the plain form. What visitors see comes from `Visitors`, as everywhere (research R4, R5).
- **Speed**: the widgets of a commit are prepared once, together with the menus, and kept until an item appears. A page only marks its own links (R6).
- **Templates**: every template gets `regions`. The template language stays as it is (R3, tried).
- **Themes**: `[templates.regions]` in the manifest, by the rules of menu locations, inherited by children (R2).
- **Plugins**: declare widgets in their manifest; the owner places them; a new proposal gives the content before the page is made (R8).
- **Without a theme**: built-in pages stay as they are.
- **Checks**: `whisper validate`, a warning of the server, and `whisper region show` (R9, R11).
- **Default theme**: a sidebar, with one partial for each kind of widget; version 0.1.2 (R10).

The host interface becomes 0.3.12. The index schema stays at 13.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK and starter.

**Primary Dependencies**: none new.

**Storage**: none new. Widgets are in `site.toml`; what is prepared of them is kept in memory.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 34 (Complexity Tracking).

| What | How |
| ---- | --- |
| Rules, sizes, plain form (FR-005 to FR-011, FR-015, FR-020, FR-021) | `domain`: each rule, properties, hostile text in every place. `application`, release build: 10,000 random sites against a plain reading in `testkit` (SC-003); fewer in the normal run |
| Settings (FR-001 to FR-004, FR-012, FR-034) | `application`, `adapter-config`: every row of [configuration](contracts/configuration.md), with its place |
| Keeping (FR-014) | suite `rendered_items`, for the fake and `adapter-cache`; `whisper`: a scheduled post just before and at its moment |
| Regions, children, old themes (FR-018 to FR-024) | `domain`, `application`; a theme without regions gets the same bytes |
| Hidden items (FR-013, SC-002) | `whisper`: each way to be hidden, every widget and page kind, byte for byte against a site without the item |
| Links (SC-004), changed theme (SC-008) | `whisper`: every link is followed and gives 200 at once; there and back |
| HTML of owners (FR-010) | `application`, `whisper`: refused elements, `id`, unclosed tags, with and without additions of the site |
| Plugins (FR-029 to FR-033, SC-009) | `domain`: parsing hostile input; `application`: every decision; `whisper`: every combination of giving, refused, failing, and missing, in both SDKs |
| Built-in pages, no widgets (FR-026, FR-028) | `whisper`: the present expected pages, unchanged |
| Default theme, its children (FR-025, FR-027, SC-005) | `whisper`: a child with one partial; the present check in a browser, with one widget of each kind |
| Guide (FR-037) | `whisper`: the example from the guide's text |
| Speed (SC-006, SC-007) | timing test `regions_timing`; new benchmark `serving/regions`; the present benchmarks with their present limits |
| People (SC-001) | by hand, [quickstart](quickstart.md) 7 |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-config` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-config`, `adapter-cache`, `adapter-http`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`, the AssemblyScript SDK, and the default theme.

**Performance Goals**: SC-006, SC-007.

**Constraints**: model-free request path; no reading of the index for widgets while what is kept holds; no limit of a present test changes; CI keeps its jobs and stays at about 15 minutes.

**Scale/Scope**: 16 regions with 32 widgets each; 10,000 posts.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: more is found, without a theme of one's own. **Safety**: only `Visitors` tells of content; HTML of owners and plugins is cleaned by the site's rules, or the widget is left out. **Performance**: prepared once, marked for each page; a site without widgets does nothing more. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Generic ports, no `dyn`. The present serving benchmarks, `serving/regions`, and `regions_timing`. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules in `domain`, use cases in `application`, positions in `adapter-config`, keeping in `adapter-cache`, passing proposals on in `adapter-http`, command in `whisper`. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. |
| 6 | Data stores | IV | N/A: none new. What is kept in memory can be made again at any time. |
| 7 | Extension write paths | V | N/A: extensions only read and propose. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | Yes. Plugins propose under the present right, each proposal is checked when it is made, the owner places, and the theme decides (IX.6). They cannot change or see another widget. What templates get is what every visitor may see. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: widgets are in `site.toml`, with its schema. |
| 11 | Deterministic, no global mutable state | XI | Yes: commit, moment, and address give the core widgets; sizes are whole numbers; what is kept belongs to one served commit. |
| 12 | Administration local-first | XII | Yes: every command works without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a typed problem with its place for each mistake; what cannot be shown costs its widget and a warning; preparing runs in the span `whisper.regions.prepare`. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `domain::widget` is pure and total. |
| 16 | Contracts and their tests | XVI | Below. No new port. `RenderedItems` and `Answers` are changed, with their fakes, and the suite of the first; `Answers` has none, and is tested through `application` and `adapter-http`. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two known deviations cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms | XVIII | As above. |
| 19 | Within core scope | Scope | Yes: only the host knows what visitors may see, and regions are where themes and plugins of different authors meet. The look is the theme's. |
| 20 | Quality targets | Targets | Request latency, startup time, determinism, error transparency, extension API, accessibility: tests above. |
| 21 | Merge gates | Gates | All present gates apply. New in the `timing` gate: `regions_timing`, `random_regions_timing`; in `benchmarks`: `serving/regions`. `accessibility` checks the default theme with widgets. Accessibility of admin clients stays not applicable. |
| 22 | arc42 | Docs | 05, 06 (§6.3), 08 (§8.2, §8.4, §8.7, §8.13), 09, 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [host-interface](contracts/host-interface.md), [http](contracts/http.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `widget` | domain | public types and functions, new | What is placed, what is shown, and its plain form; pure |
| `Templates::regions`, `Manifest::widgets`, `Proposal::Widget`, `AcceptanceRule::Widgets` | domain | public types | [data model](data-model.md) |
| `regions::{prepare, for_page, review_regions}` | application | use cases, new | Widgets of a moment and of a page; what is wrong with them |
| `RenderedItems` | application | port trait, changed | Keeps menus and regions together |
| `Answers` | application | port trait, extended | Widgets of plugins reach the page |
| `[regions]` | application | site configuration | [configuration](contracts/configuration.md) |
| `[templates.regions]`, `[widgets]`, `accepts.widgets` | application | manifest | Host interface 0.3.12 |
| Host interface 0.3.12 | domain, sdk | extension interface | `regions`, a proposal |
| `whisper region show` | whisper | CLI | [whisper-cli](contracts/whisper-cli.md) |

## Dependency Register

No new dependency.

## New decisions, risk, and debt (arc42 09 and 11)

- **AD-141**: Regions belong to the theme, widgets to the site. The owner places those of plugins too.
- **AD-142**: Every widget comes with a plain form. So a theme can show kinds that it does not know, and give others its own look.
- **AD-143**: Widgets and menus are prepared together, once for a commit, and hold until an item appears.
- **R-43**: *A widget disappears without anybody noticing*, when its term is deleted, its plugin removed, or its HTML no longer permitted. `whisper validate` reports it, the server warns, and `whisper region show` gives the reason.
- **TD-63** (*A Changed Menu Needs a Restart*) covers widgets too, until feature 40.
- **TD-64**: *A region has the same widgets on every page*. Conditions for one widget can be added later.

## Project Structure

### Documentation (this feature)

```text
specs/035-theme-regions-widgets/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, host-interface, http, library-api, sdk, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/  widget.rs, widget/ (new), template/value.rs, theme/{locations,answer}.rs,
│                proposal/{widget (new),kind,rules,refusal}.rs, extension/{manifest,project,templates,version}.rs,
│                configuration/{site,fingerprint}.rs
├── application/src/  regions.rs, regions/ (new), menus.rs, configuration/regions.rs (new),
│                configuration/{schema,problem,init}.rs, themes/{answer,active,inherit}.rs,
│                serving/{ports,view,start}.rs, proposals/{widgets (new),apply,collect,trace}.rs,
│                extensions/{manifest,review,offered,events,trial}.rs
├── adapter-config/src/; adapter-cache/src/; adapter-http/src/respond.rs
├── sdk/src/; sdk-test/src/; testkit/src/{plain_regions (new),fakes/,conformance/}; xtask/src/
└── whisper/  starters/, default-theme/ (built and signed again), src/region_show.rs (new),
             src/{cli,serve,validate,theme_render}.rs, src/extension/, tests/it/region*.rs (new),
             tests/benchmarks/serving.rs
sdk/assemblyscript/assembly/{propose,index}.ts
docs/  features.md (35), README.md, guide/{widgets (new),configuration,themes,child-themes,default-theme,extensions,usage}.md,
       changelog.md, schemas/, arc42/
```

**Structure Decision**: No new crate. `application::regions` is beside `menus`, whose marks and entries it uses.

## Spec Changes (approved by the user on 2026-12-26)

1. **Recent posts** (FR-005): only posts, or a declared type whose items have dates. Pages, and types whose items are below each other, have no order by date (R5).
2. **Categories** (FR-006): at most 500 terms, the first in their order, so that a site with thousands does not send all of them with each page (R5).
3. **HTML of widgets** (FR-010, FR-029): the rules of content, but without `id`. A widget is beside content with identifiers of its own, and a double one breaks the link that skips to the content, or a label (R7).
4. **When plugins can give a widget** (FR-029): only before the page is made, so in handlers of `request.received` and `content.resolved`, as entries of menus (R8).

## Complexity Tracking

| Departure | Why it is needed | Simpler alternative, and why not |
|-----------|------------------|----------------------------------|
| XVII.4: platform-specific code covered on its own platform | Proposals for widgets are built by the SDK inside a module; `llvm-cov` cannot measure it (TD-51, as in features 24 to 34) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | New functions of the AssemblyScript SDK are not Rust. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |

## After Phase 1 Design

Checked again on 2026-12-26: every row is answered. The two departures are those that earlier features had. VII and IX have none.

**Tried**: regions in the present template engine (R3). **Measured**: counting for widgets with 10,000 posts (R5). **Not measured yet**: whole pages with widgets (SC-006). It is among the first tasks.

**What only the project's owner can do**: sign the default theme again, before the pull request.
