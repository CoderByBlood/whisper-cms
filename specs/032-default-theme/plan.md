# Implementation Plan: Default Theme and Template Hierarchy

**Branch**: `032-default-theme` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/032-default-theme/spec.md`

## Summary

New sites look finished. They have the project's own theme, whose templates are found by the names that WordPress uses, and an owner can put a page at the home address.

- **Front page**: `[front_page]` in `site.toml`. What is in force depends on the moment; the index does not (research R1, R2).
- **Hierarchy**: the host makes the names and takes the first template that the theme has, when a handler asks for it (R4 to R6). Editors can choose a template that the theme offers (R7).
- **Facts**: neighbours, pages below, and listings, only when a theme asks (R8).
- **Theme**: the starter is its only source. The package is built from the AssemblyScript starter, whose module has the same bytes on every platform measured (R10), signed by the project's owner (R11), and held in the binary.
- **Commands**: `whisper init` with the theme, `whisper theme add`, `whisper theme names` (R12, R13).
- **Accessibility**: Chromium without a window and `axe-core` check every page, locally on macOS and Linux, and in CI on Linux, with one pinned build that is fetched once and kept (R14).

The host interface becomes 0.3.9, and the index schema 13.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK and the theme's package.

**Primary Dependencies**: `idna` (direct use is new; it is in the lock file). For the check of accessibility only: `axe-core`, and Chromium.

**Storage**: none new. The content index (derived) has two more fields.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 31 (Complexity Tracking).

| What | How |
| ---- | --- |
| Names (FR-016, FR-018, SC-006) | `domain`: the table, properties; `application`, release build: 10,000 random sites, themes, and requests against a plain reading of the table in `testkit`; fewer in the normal run |
| Front page (FR-009 to FR-015, SC-008) | `application` with the resolution model of `testkit`, which gets the setting; `whisper`: the table of [http](contracts/http.md) with the default theme, another theme, and none |
| Neighbours | suite `content_index`, for the fake and the adapter; property test against a sorted list, equal dates and hidden items among them |
| Settings, offers, warnings, schemas | `adapter-config`, `application`, `whisper` |
| `init`, `theme add` | `application` with fakes, a failure at each step; `whisper` with real folders: every row of the CLI contract |
| Package against source and signature (FR-002, FR-029) | `whisper`: the three checks of R11 |
| Same bytes in both languages (FR-030, SC-009) | `whisper`: every page of the test site; CI does so on each platform |
| Accessibility (FR-026 to FR-028, SC-003) | `whisper`: HTML and contrast without a browser, on every platform. Guardrail `accessibility`: Chromium and `axe-core`, locally on macOS and Linux, and in CI on Linux |
| Links and size (SC-004, SC-007) | `whisper`: follows every link from the front page, with and without a front page setting |
| Speed (SC-002, SC-010) | timing test `default_theme_timing` in `whisper`; the present benchmarks and timing tests with their present limits |
| People (SC-001, SC-003, SC-005) | by hand, [quickstart](quickstart.md) 6 to 8 |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, `adapter-config`, and `adapter-index` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-config`, `adapter-index`, `adapter-sandbox`, `adapter-toolchain`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`.

**Performance Goals**: SC-002, SC-004, SC-010.

**Constraints**: model-free request path; the same bytes on every platform; no file read for a template while answering; no limit of a present test changes; a CI run stays at about 15 minutes, with its jobs as they are.

**Scale/Scope**: 10,000 posts of 10 KB.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: a site looks finished and everybody can use it. **Safety**: the theme has no way that others lack; hidden items change nothing; names from content only select among compiled templates. **Performance**: sites without the setting and the theme make no additional read; SC-010 checks it. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Ports are generic, without `dyn`. Benchmarks and timing tests, above. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Names and addresses in `domain`, use cases in `application`, one line of TOML in `adapter-config`, the list by date in `adapter-index`, the package in `whisper`, the outermost circle. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | `idna` (Dependency Register). |
| 6 | Data stores | IV | N/A: none new. Schema 13 makes the next start build the index again. |
| 7 | Extension write paths | V | N/A: a theme only reads. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | The theme is signed with the project's key, sandboxed, and has only `read-content`, which the site grants in its policy. Trust is written in the site's commit, which the owner signs; a server assumes none. The private key is never in the repository or in CI. Before anything is written, the package in the binary goes through the same checks as any other. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: setting, chosen template, theme, trust, and grants are files of the site and are validated. |
| 11 | Deterministic, no global mutable state | XI | Yes: a template depends on theme, commit, moment, and request. A new `whisper` changes no site. |
| 12 | Administration local-first | XII | Yes: the commands need no network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: typed errors for each refusal; the present span of an answer gets the template's step, never a slug. A theme without a fitting template fails like any, and the built-in page is shown. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `hierarchy::names` is pure and total. |
| 16 | Contracts and their tests | XVI | Below. New port `ThemeSettingFile` with a fake and a suite; `ContentIndex` and its suite extended. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two known deviations cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms | XVIII | As above; CI builds and tests as before. |
| 19 | Within core scope | Scope | Yes: the core decides what is at an address and which names fit; the look is the theme's. |
| 20 | Quality targets | Targets | Accessibility, request latency, startup, determinism, extension API: tests above. |
| 21 | Merge gates | Gates | All present gates apply. **Accessibility** is checked by machine for the first time: without a browser in the `tests` gate, and with one in the new guardrail `accessibility`, part of the required `check (linux)`. New in the `timing` gate: `default_theme_timing`, `random_hierarchy_timing`. Admin clients have no pages yet, so accessibility of those stays not applicable. |
| 22 | arc42 | Docs | 03, 05, 06 (§6.3, §6.9), 08 (§8.2, §8.7, §8.13, §8.14), 09, 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [http](contracts/http.md), [host-interface](contracts/host-interface.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `theme::hierarchy`, `address::{FrontPage, InForce}` | domain | public types and functions | Names of templates; what is at the home address; pure |
| `Visitors::addresses`, `resolve` | application | use cases, new and extended | Addresses at a moment |
| `ContentIndex::around` | application | port trait, extended | Neighbours; `IndexError` |
| `ThemeSettingFile` | application | **new port trait** | One line in `site.toml`; `NotAdded` |
| `configuration::{init, add_theme}` | application | use cases, extended and new | All or nothing; typed refusals |
| `[front_page]`, `template`, `[templates]` | adapter-config, application | configuration, content, manifest | Problems and warnings |
| Host interface 0.3.9 | adapter-sandbox, sdk | extension interface | The hierarchy, facts, three lookups |
| Home address, posts page | whisper | HTTP | [http](contracts/http.md) |
| `whisper init --no-theme`, `theme add`, `theme names` | whisper | CLI | [whisper-cli](contracts/whisper-cli.md) |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
|-------|---------|---------|----------------|
| `idna` 1.1 | domain | Punycode for slugs in other scripts | Already in the lock file through `url`, which `domain` uses; from the Servo project; MIT or Apache-2.0. Nothing is added to the lock file |

For tests only, not a crate and in no product: `axe-core` 4.14.1 (npm, MPL-2.0, no dependencies), the checker that most tools for WCAG are built on.

## New decisions, risk, and debt (arc42 09 and 11)

- **AD-130**: What is at the home address is decided by site and moment, not by the theme or the index. Resolves TD-28.
- **AD-131**: The host chooses the template by the hierarchy, when a theme asks.
- **AD-132**: The default theme is built from the starter, signed by the project's owner, and held in the binary; each site has its own copy.
- **AD-133**: `whisper init` and `whisper theme add` write trust in the project as a publisher. Changes AD-075, which gets a note.
- **AD-134**: Accessibility is checked with one pinned Chromium, locally and in CI.
- **R-40**: *The project's signing key is lost or stolen*: whoever has it can sign a theme that sites with the default trust would accept, if it got into their repository. Sites replace the key in their policy; the guide says how.
- **TD-60**: *The default theme's signature is made by hand*: a changed template or style needs the owner's key before a merge. Releases (78) will settle who signs.
- **TD-61**: *Pages beyond the first 20 at the top are not in the footer*: menus (34) resolve it.

## Project Structure

### Documentation (this feature)

```text
specs/032-default-theme/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, host-interface, http, library-api, sdk, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/  theme/hierarchy.rs (new), address/{site,structure,front}.rs, theme/{answer,lookup}.rs, extension/{manifest,project,version}.rs, content/item.rs
├── application/src/  visibility/, index/, themes/, serving/, content/, configuration/{init,add_theme}.rs, extensions/
├── adapter-config/src/; adapter-index/src/; adapter-sandbox/src/; adapter-toolchain/src/
├── sdk/src/; sdk-test/src/; testkit/src/{fakes,conformance}/, resolution.rs
├── xtask/src/{default_theme,accessibility,chromium}.rs (new)
└── whisper/  default-theme/ (new: package, publisher.pub), starters/, src/{init,theme_add,theme_names}.rs
             tests/it/{default_theme,front_page,theme_add,accessibility,default_theme_timing}.rs (new)
sdk/assemblyscript/assembly/
docs/  features.md (32), guide/{default-theme (new),themes,templates,configuration,content,policy,extensions,usage}.md,
       contributing/engineering-standards.md, changelog.md, schemas/, arc42/
```

**Structure Decision**: No new crate. The theme's source stays in `starters/`, so that there is only one.

## Spec Changes (approved by the user on 2026-12-25)

1. **Names in other scripts**: a template's file name has ASCII letters only, so a slug such as `segeln-für-anfänger` is written as domain names write it, `xn--…`. The edge case "names compare as slugs do" gets this, with a command that shows the names (R5).
2. **Terms below others**: the table gets the name with the whole path, as folders, before the one with the slug: `category-guides/boats`, then `category-boats`. The edge case asks for it, and the table lacked it (R6).
3. **A site with another theme**: FR-033 gets "If the site names another theme, that stays, and the command says which line changes it." Otherwise adding would change how a site looks.
4. **SC-007 without menus**: "every visible item is reached by links alone" gets "on a site with at most 20 pages at the top, whose posts have a listing". Until menus (34) come, the footer cannot hold more (R9).

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | New functions of the SDK inside a module; `llvm-cov` cannot measure them (TD-51, as in features 24 to 31) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | New functions of the AssemblyScript SDK are not Rust. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |

## After Phase 1 Design

Checked again on 2026-12-25: every row is answered. No new departure; the two are those of earlier features. VII and IX have none.

**Not measured yet**: the speed of the default theme under load (SC-002); that Windows builds the same module (AssemblyScript was compared on macOS and Linux); and Chromium on Intel machines, those of CI among them (R14). The first two are among the first tasks, as far as this machine can answer them.

**What only the project's owner can do**: sign the finished package before the pull request, with a key of their own.
