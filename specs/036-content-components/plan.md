# Implementation Plan: Content Components

**Branch**: `036-content-components` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/036-content-components/spec.md`

## Summary

A component is a tag such as `<acme-shop-notice kind="warning">` in Markdown. A plugin declares it in its manifest, with typed values and a small form in HTML. The host checks each use and shows it; no code of the plugin runs.

- **Rules**: pure, in `domain::component`: declarations, reading of values, and the plain form. Values become text or whole attributes, never markup (research R4, R5).
- **Reading**: one step in `adapter-markup` for checking and showing. A body without components takes the present path (R3).
- **Mistakes**: kept apart from what makes content invalid. They cost only the component: its inside stays (R6).
- **Patterns**: files in `content/patterns/`, shown by `<use-pattern name="…" />` (R7).
- **Index**: has the HTML with plain forms, and the places of the uses. Feeds, search, and excerpts need nothing more (R8).
- **Themes**: a template `components/<tag>.html` replaces the plain form when a page is made (R8, measured).
- **Tools**: `whisper validate`, `whisper component list`, and component tests in `extension test` (R11).

The host interface becomes 0.3.13, and the index schema 14.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its starter.

**Primary Dependencies**: none new.

**Storage**: none new. Patterns are files in Git; the content index, which can be made again at any time, gets the uses and the patterns.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the known deviation of features 24 to 35 (Complexity Tracking).

| What | How |
| ---- | --- |
| Declarations, values, plain form (FR-005, FR-007, FR-009, FR-013, FR-014) | `domain`: every rule, properties, hostile text in every place |
| Reading and showing (FR-001 to FR-004, FR-026, FR-029) | Suite `content_markup` for `adapter-markup` and the fake; every edge case of the spec |
| Nothing changes without components (FR-006, SC-008) | `adapter-markup`: the CommonMark and GitHub suites, byte for byte |
| Mistakes and missing plugins (FR-010 to FR-012, SC-004) | `application`: every code with line and column; `whisper`: a plugin taken from 200 items and brought back (SC-003) |
| Patterns (FR-019 to FR-022, SC-009) | `application`, `whisper`: links at any depth, loops, one pattern in 1,000 items |
| Hidden items (FR-008, FR-027) | `whisper`: values, insides, and patterns that lead to one, byte for byte against a site without it |
| Index (FR-025, FR-028) | Suite `index_store`; another plugin makes the index anew; the same digest on each platform |
| Themes, feeds, built-in pages (FR-023, FR-024) | `application`, `whisper`: with a form, without, failing, in a child |
| Plugins and SDKs (FR-015 to FR-017) | `application`, `whisper`: a plugin without handlers and grants; both starters |
| Hostile values (SC-005) | Release build: a million random bodies; fewer in the normal run |
| Speed (SC-006, SC-007) | Timing test `components_timing`; new benchmark `rendering/components`; the present ones with their present limits |
| Guide (FR-030) | `whisper`: the examples from the guide's text |
| Other tools, people (SC-001, SC-002) | By hand, [quickstart](quickstart.md) 7 and 8 |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-config` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-markup`, `adapter-index`, `adapter-config` (test files), `adapter-toolchain` (settings of projects), `testkit`, `whisper`, `xtask`, and the two plugin starters.

**Performance Goals**: SC-006, SC-007.

**Constraints**: model-free request path; no limit of a present test changes; CI keeps its jobs and stays at about 15 minutes; the memory of an idle server on macOS is close to its limit, so a site without components keeps nothing new.

**Scale/Scope**: 32 components for a plugin, 1,000 uses in an item, 10,000 posts.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: richer content without HTML, and mistakes are told early. **Safety**: values are never markup, the sanitizer still has the last word, addresses are answered as links are. **Performance**: forms are shown when content is indexed; bodies without components take the present path. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Generic ports, no `dyn`. The present benchmarks, `rendering/components`, and `components_timing`. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules in `domain`, use cases in `application`, reading in `adapter-markup`, storage in `adapter-index`, command in `whisper`. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. |
| 6 | Data stores | IV | N/A: none new. The index has more in it and can still be made again from Git. |
| 7 | Extension write paths | V | N/A: a component is a declaration and writes nothing. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | Yes. Only signed, trusted packages provide components. Their forms are read by strict rules, run no code, and do only what an author wrote. Two plugins cannot take a tag from each other. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: uses are in Markdown that other tools can read, patterns are files, and each use is checked against its declaration. `whisper validate` refuses a wrong use before it is committed (X.4). A server stores nothing in Git here; it rejects the wrong use alone and shows the valid Markdown inside it, as it leaves out wrong entries of menus (34) and widgets (35). |
| 11 | Deterministic, no global mutable state | XI | Yes: commit, extensions, and moment give the HTML. The order of plugins has no influence. |
| 12 | Administration local-first | XII | Yes: every command works without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a typed problem with line and column for each mistake; each costs one component; a warning of the server, and a field of the span `whisper.content.render`. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `domain::component` is pure and total. |
| 16 | Contracts and their tests | XVI | Below. No new port. `ContentMarkup`, `ContentIndex`, and `IndexRebuild` are changed, with their fakes and suites. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. One known deviation covers the starters (Complexity Tracking). |
| 18 | Platforms | XVIII | As above. |
| 19 | Within core scope | Scope | Yes: content that outlives its plugins needs the host to check and show it. The components themselves are left to plugins, their look to themes. |
| 20 | Quality targets | Targets | Request latency, startup time, determinism, error transparency, extension API: tests above. |
| 21 | Merge gates | Gates | All present gates apply. New in `timing`: `components_timing`, `random_components_timing`; in `benchmarks`: `rendering/components`. `accessibility` stays as it is, since the default theme does not change. Accessibility of admin clients stays not applicable. |
| 22 | arc42 | Docs | 05, 06, 08 (§8.2, §8.3, §8.5, §8.7, §8.11), 09, 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [host-interface](contracts/host-interface.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `component` | domain | public types and functions, new | Declarations, values, plain form; pure |
| `Manifest::components`, `RenderedContent::uses` | domain | public types | [data model](data-model.md) |
| `components::{site_components, review, list}`, `themes::compose` | application | use cases, new | Components of a site, what is wrong with uses, forms of themes |
| `ContentMarkup` | application | port trait, changed | Knows components and patterns |
| `ContentIndex`, `IndexRebuild` | application | port traits, extended | Patterns, and uses of stored content |
| Tags in a body, `content/patterns/` | application | content format | [configuration](contracts/configuration.md) |
| `[components]` | application | manifest | Host interface 0.3.13 |
| `templates/components/<tag>.html` | application | theme templates | [host-interface](contracts/host-interface.md) |
| `whisper component list`, `component` in test files | whisper | CLI, file format | [whisper-cli](contracts/whisper-cli.md), [sdk](contracts/sdk.md) |

## Dependency Register

No new dependency.

## New decisions, risk, and debt (arc42 09 and 11)

- **AD-145**: A component is a tag in Markdown that a plugin declares as data. The host shows it; no code of the plugin runs.
- **AD-146**: A mistake in a component costs only the component. Its inside is always shown, and a form that could lose it is refused.
- **AD-147**: The index has the plain form and the places of the uses; a theme's form is put in when a page is made.
- **AD-148**: Patterns are files without an address, shown by a tag of the core.
- **R-44**: *A changed plugin changes old content*. A new version may drop a component or a value that hundreds of items use. `whisper validate` reports each place, and visitors still get the insides.
- **TD-65**: *A plugin that only declares components still needs a module*, so its author needs the tools for one.

## Project Structure

### Documentation (this feature)

```text
specs/036-content-components/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, host-interface, library-api, sdk, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/  component.rs, component/ (new), html.rs, content/kind.rs,
│                extension/{manifest,project,version}.rs
├── application/src/  components.rs, components/ (new), markup.rs,
│                content/{check,links,validate,patterns (new)}.rs,
│                index/{ports,rebuild,rendered}.rs, visibility/{render,list}.rs,
│                themes/{answer,compose (new)}.rs, serving/{start,view}.rs,
│                extensions/{offered,manifest,tables,review}.rs, extensions/trial/
├── adapter-markup/src/  markdown.rs, tags.rs, finish.rs, sanitize.rs, components.rs (new)
├── adapter-index/src/   stored content with uses, patterns
├── adapter-config/src/test_file.rs, adapter-toolchain/src/{cargo,assemblyscript}.rs
├── testkit/src/  fakes/markup.rs, the index fake, conformance/{markup,index_store}.rs
├── xtask/src/    timing tests and benchmark, where they are listed
└── whisper/  starters/{rust,assemblyscript}/, src/component_list.rs (new),
              src/{cli,validate,rebuild_index,content_render,serve}.rs, src/extension/,
              tests/it/component*.rs, tests/it/pattern*.rs (new), tests/benchmarks/rendering.rs
docs/  features.md (36), README.md, guide/{components (new),content,extensions,themes,child-themes,usage}.md,
       changelog.md, schemas/, arc42/
```

**Structure Decision**: No new crate. Reading tags belongs to `adapter-markup`, as only it knows Markdown; all rules that need no parser of Markdown are in `domain`.

## Spec Changes (approved by the user on 2026-12-26)

1. **Names** (FR-005): the tag has the names of publisher, plugin, and component, such as `<acme-shop-notice>`; `_` and `.` become `-`. Should two plugins of a site give the same tag, neither provides it, and that is an error of `whisper validate` (R1).
2. **Plain form** (FR-014): it may have the HTML that a body may have on *every* site, not what one site adds, and no `id`. A plugin is checked without knowing the site. And a component with an inside must always show it, exactly once, so that no text of an author is lost (R4).
3. **Misspelt plugin** (FR-010, FR-012): in `<acme-shpo-notice>` the plugin is wrong. The host cannot tell this from a plugin that was removed. It is a warning, with the nearest name, and not an error (R6).
4. **Search and excerpts** (FR-025): they use the words of the plain form. Words that only a theme's own form adds are not found (R8).
5. **Bounds** (FR-029): forms and patterns add at most 1 MiB to an item. If the whole then breaks a limit that bodies have today, the item is shown with the insides alone (R10).

Also new, within the spec: `patterns` can no longer be the name of a content type, and there are two types for addresses, `address` for links and `media` for pictures.

## Complexity Tracking

| Departure | Why it is needed | Simpler alternative, and why not |
|-----------|------------------|----------------------------------|
| XVII.4: platform-specific code covered on its own platform | The starters' modules run inside WebAssembly, which `llvm-cov` cannot measure (TD-51, as in features 24 to 35). This feature adds no function to either SDK | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |

## After Phase 1 Design

Checked again on 2026-12-26: every row is answered. The one departure is known from earlier features. VII and IX have none.

**Tried**: how Markdown splits the tags (R2); the same file in GitHub and Pandoc (R2); marks through the sanitizer (R8). **Measured**: a theme's form, 0.5 µs (R8). A plugin without handlers was tried too (R11). Whole pages (SC-006), the time to index, and random bodies (SC-005) were measured while building; `progress.md` has the figures.
