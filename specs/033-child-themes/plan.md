# Implementation Plan: Child Themes

**Branch**: `033-child-themes` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/033-child-themes/spec.md`

## Summary

A theme can name a parent and have only the files and defaults that differ. The host makes one theme of both when it starts; a request never knows that there were two.

- **Package**: `[parent]` in the manifest, and no module (research R1, R2).
- **Resolving**: once, after both packages passed their own checks, by one use case that start, validation, installing, and the authors' commands share (R3).
- **Templates**: compiled together by name. A child's template can build on the parent's own by `parent:single` (R4).
- **Settings**: the child's defaults are a third layer below the site's two files; values stay where they are (R7).
- **Code**: the parent's, under its own name, grants, and quarantine (R8).
- **A pair that does not fit** is a refused child: warning and built-in pages. A new parent that would break an installed child is refused before anything is written (R9, R10).
- **Authors**: `extension new --parent`, `theme parts`, `theme take`; build, test, and check need only `whisper` (R11, R12).
- **Default theme**: two new blocks in its layout, for style sheets and a logo (R13).

The host interface becomes 0.3.10, for the manifest only. The index schema stays at 13.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`.

**Primary Dependencies**: none new.

**Storage**: none new.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.

| What | How |
| ---- | --- |
| Rules of inheriting (FR-005, FR-007 to FR-011, FR-023) | `domain`: each rule, and properties. `application`, release build: 10,000 random pairs against a plain reading in `testkit` (SC-004); fewer in the normal run |
| `parent:` and originals (FR-006) | suite `template_engine`, for the fake and the adapter |
| Settings (FR-012 to FR-014) | `domain`, `application`: every layer, each environment, changing between parent and child |
| Child without code (FR-016), levels (FR-003), trust (FR-004) | `application`, `whisper`: every row of [configuration](contracts/configuration.md) |
| Unusable parents (FR-020, SC-006) | `whisper`: a table of every way, each validated and served |
| Quarantine, whose code runs (FR-021, FR-022) | `application` with the fake sandbox; `whisper` with a failing parent |
| Installing (FR-026) | `application`: each order, and that nothing is written on a refusal |
| Same pages (SC-003, SC-007) | `whisper`: an empty child against the default theme, every page of both test sites, byte for byte |
| Replacing a parent (SC-008) | `whisper`: a later version with the same names; no other file changes |
| Commands without tools (FR-017, FR-029, FR-030) | `whisper`: with a `PATH` without compilers, on every platform |
| Guide's example (FR-032, SC-002) | `whisper`: footer, colours, one category, taken from the guide's text |
| Speed (SC-005) | timing test `child_theme_timing`; the present benchmarks with their present limits |
| People (SC-001) | by hand, [quickstart](quickstart.md) 6 |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-config` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-templates`, `adapter-config`, `adapter-toolchain`, `testkit`, `whisper`, and the default theme's source.

**Performance Goals**: SC-005, SC-007.

**Constraints**: model-free request path; no file read and no name compared for inheritance while answering; the same result on every platform; no limit of a present test changes; CI keeps its jobs and stays at about 15 minutes.

**Scale/Scope**: two packages of at most 2,000 files and 64 MiB together.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX and DX**: small changes stay small. **Safety**: a child has no code, and neither theme gains trust or a grant through the other. **Performance**: resolved at the start; a request is answered as for one theme. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Generic ports, no `dyn`. The present serving benchmarks, and `child_theme_timing`. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules in `domain`, resolving in `application`, `parent:` in `adapter-templates`, test files in `adapter-config`, the package folder in `adapter-toolchain`, commands in `whisper`. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. |
| 6 | Data stores | IV | N/A: none new, none changed. |
| 7 | Extension write paths | V | N/A: a theme only reads. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | Yes. Both packages are signed, and checked at install and at each load; the site trusts each publisher and grants each theme. The parent's code runs with the parent's grants and limits. What the unchecked manifest says decides only what is kept in memory. A child's templates go through the same guard and escaping. IX.2 asks that every extension *executes* as a WebAssembly module: a child executes nothing, and the code that answers for it is the parent's module in its sandbox. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: packages, policy, and settings are files of the site and are validated. |
| 11 | Deterministic, no global mutable state | XI | Yes: the resolved theme depends on the commit alone and does not change. |
| 12 | Administration local-first | XII | Yes: every command works without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a typed reason for each way a pair does not fit; `template_theme` in the present span; a pair that does not fit costs the site its look, never its pages. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `inheritance` is pure and total. |
| 16 | Contracts and their tests | XVI | Below. No new port. `TemplateEngine` and `PackageFolder` are extended, with their fakes and suites. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. No new code of an SDK, so no deviation. |
| 18 | Platforms | XVIII | As above. Names that differ only in capitals are refused, so no platform differs. |
| 19 | Within core scope | Scope | Yes: only the host loads packages and chooses files. |
| 20 | Quality targets | Targets | Request latency, startup time, determinism, extension isolation, error transparency, extension API: tests above. |
| 21 | Merge gates | Gates | All present gates apply. New in the `timing` gate: `child_theme_timing`, `random_inheritance_timing`. `accessibility` checks the default theme as before. Accessibility of admin clients stays not applicable. |
| 22 | arc42 | Docs | 05, 06 (§6.2, §6.3, §6.9), 08, 09, 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [host-interface](contracts/host-interface.md), [http](contracts/http.md), [library-api](contracts/library-api.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `theme::inheritance`, `Offers::over`, `AcceptanceRules::over` | domain | public types and functions | Which part comes from which theme; pure |
| `themes::inherit` → `ResolvedTheme` | application | use case, new | One theme of two, or `Unfit` with every problem |
| `TemplateEngine` | application | port trait, extended | A parent's own templates, by `parent:` |
| `PackageFolder` | application | port trait, extended | A package without a module |
| `install_package`, `build`, `load_trial`, `check_installed`, `load_installed` | application | use cases, extended | Children, and parents that have some |
| `[parent]`, `[defaults]` | application | manifest | Host interface 0.3.10 |
| `expect.theme` | adapter-config | test file | Which theme a template is from |
| `extension new --parent`, `theme parts`, `theme take`, `--parent` | whisper | CLI | [whisper-cli](contracts/whisper-cli.md) |

## Dependency Register

No new dependency.

## New decisions, risk, and debt (arc42 09 and 11)

- **AD-135**: Parent and child become one theme when a server starts; nothing asks for a parent later.
- **AD-136**: A child theme has no code; the parent's code answers with the parent's name and grants.
- **AD-137**: `parent:` names a parent's own template; every other name is the resolved theme's.
- **R-41**: *An override keeps a fault that the parent has repaired*: a child's copy of a template or style sheet stays as it is when the parent's gets a repair. The guide advises to change blocks and small partials, not whole files; `theme parts` shows what is overridden.
- **TD-62**: *Nobody is told that the original of an override changed*: `theme take` does not record what it copied. Recording it, and comparing at the parent's next version, can come later without changing a child.

## Project Structure

### Documentation (this feature)

```text
specs/033-child-themes/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, host-interface, http, library-api, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/  theme/inheritance.rs (new), theme/{asset,offers}.rs, extension/{manifest,version}.rs,
│                proposal/rules.rs, setting/resolved.rs, template/failure.rs
├── application/src/  themes/{inherit (new),active,answer,check}.rs, extensions/{check,contents,installed,load,
│                install,build,templates,manifest,trial}.rs, extensions/settings/, templates/port.rs,
│                proposals/trace.rs, serving/start.rs
├── adapter-templates/src/{lib,graph}.rs; adapter-config/src/test_file.rs; adapter-toolchain/src/folder.rs
├── testkit/src/  plain_inheritance.rs (new), fakes/, conformance/
└── whisper/  starters/child/ (new), starters/theme/templates/layout.html, default-theme/ (built and signed again),
             src/{theme_parts,theme_take,parent}.rs (new), src/extension/, src/{cli,serve,validate,theme_names,theme_render}.rs
             tests/it/{child_theme*}.rs (new)
docs/  features.md (33), guide/{child-themes (new),themes,templates,extensions,default-theme,configuration,usage}.md,
       changelog.md, schemas/, arc42/
```

**Structure Decision**: No new crate. Resolving is in `application::themes`, beside the active theme that it makes.

## Spec Changes (approved by the user on 2026-12-25)

1. **Installing a parent that would break a child** (FR-026): the spec says that the owner must be *told* before anything is written. The plan *refuses*, and writes nothing. When both have new versions, installing the child first and the parent second always works; an owner who no longer wants the child deletes it first (R10). FR-026 gets this.
2. **The default theme changes a little** (assumption "needs no change for it"): its layout gets two blocks, one for further style sheets and one around the site's name, so that colours and a logo need no copies of large files. Its pages stay the same, byte for byte. **The package needs the owner's signature once more** (R13).
3. **Any template of the parent can be built on** (FR-006 names only the one that is overridden): `parent:` works for every template of the parent, in `extends` and in `include`, so that a child can also wrap a partial (R4).
4. **Feature 25's rule** that no other theme's code runs and no other theme's files are served gets "than the active theme's and its parent's", as FR-022 says.

## Complexity Tracking

No rule is departed from.

## After Phase 1 Design

Checked again on 2026-12-25: every row is answered, with no departure. VII and IX have none.

**Not measured yet**: how much longer a start with a child takes (SC-005: at most 10 %). The parent's templates are compiled twice there. It is among the first tasks, and R14 names what changes if it is too much.

**What only the project's owner can do**: sign the default theme again, before the pull request.
