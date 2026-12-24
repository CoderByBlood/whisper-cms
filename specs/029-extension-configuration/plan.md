# Implementation Plan: Extension Configuration

**Branch**: `029-extension-configuration` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/029-extension-configuration/spec.md`

## Summary

An extension declares its settings in its manifest. A site gives values in files of its own for each extension, and for each environment where they differ. WhisperCMS checks them at the start, and the extension reads its own, one by one, with a capability.

- **Files**: `settings/<publisher>/<name>/settings.toml`, and `settings.<environment>.toml` beside it. No two can collide, and policy by path covers one extension or one environment (research R2).
- **Dates are UTC** wherever they are stored; the site's time zone is only for showing them (R3a).
- **One set of rules** with custom fields, and one function for start, validate, install, build, and test files (R3, R6, R10).
- **Reading**: by name, from texts that are made once at the start (R7, R8).
- **Themes**: templates have `settings`; a new filter, `css`, lets them put a colour or a number into a style (R5, R9).
- **Both SDKs and test files** offer all of it (R10, R11).

The host interface becomes 0.3.6.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only but for the SDK's reviewed bridge (Principle XIV); functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: none new.

**Storage**: none new. Values are files in the site's repository.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the two deviations of features 24 to 28 and 81 (Complexity Tracking).

| What | How |
|------|-----|
| Declarations, values, places, which value applies | `domain`: each rule and limit; property tests: a place is read back as what it was made of, no two are equal, and an accepted value keeps every rule |
| Custom fields and settings alike (FR-002) | the same table of cases against both |
| Dates | `domain`: UTC accepted; local times, days, and other offsets refused, in settings files, manifests, projects, and test files. `whisper`: another `site.time_zone` changes what a page shows, on both sides of a clock change, and not what a handler reads |
| A million random settings files (SC-003) | in a release build; fewer in the normal run |
| All files and environments, order and wording of problems | `application`, with fakes; a test that no message has a value |
| Reading | `adapter-sandbox`: every phase and result; `testkit` suite |
| The filter `css` | `adapter-templates`: every kind of value in every place; property test: what it writes has only the permitted characters, and an HTML parser sees the same page around it |
| Together (SC-001, SC-002, SC-004, SC-007, SC-009) | `whisper`: serve, validate, install, build, test; merging the branch of one environment into another's; signers for one extension and for one environment; a hostile extension; the same extension in both languages |
| No value in any output (FR-021) | `whisper`: a marked value, valid and invalid, is searched for in logs, metrics, traces, and reports |
| Speed | timing tests `settings_timing` for SC-005 and SC-006; benchmark `extensions/setting`; the others as before |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-sandbox` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-config`, `adapter-policy`, `adapter-sandbox`, `adapter-templates`, `adapter-toolchain`, `sdk`, `sdk-test`, `testkit`, `whisper`, `xtask`.

**Performance Goals**: within 2 % without settings (SC-005); a start in under 1 second, and 95 % of pages under 50 ms, with 20 extensions of 100 settings (SC-006).

**Constraints**: values are fixed from start to end; at most 64 KiB for each extension, held twice for a theme.

**Scale/Scope**: 100 settings for each extension; 1,000 values in a list or entries in a group.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **Safety**: only checked values reach code; each extension sees its own; none writes; the filter writes only characters that mean nothing in HTML and CSS. **Performance**: reading by name costs what is used; SC-005 and SC-006 are timing tests. UX: every mistake at once, before a commit. DX: typed settings, and tests with them. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Ports stay generic. A module that does not read settings costs one more comparison. Existing benchmarks must not get slower. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules in `domain::setting`, use case in `application::extensions::settings`; adapters depend inward as before. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. |
| 6 | Data stores | IV | N/A: nothing is stored. |
| 7 | Extension write paths | V | None (V.2): there is no function that writes a setting. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | IX.1–3: one capability; the function takes a name among the extension's own settings, so another's cannot be asked for. IX.4: settings are no place for secrets, which reports and documentation say. IX.5: values are typed and checked. IX.7: declarations are validated at the start. IX.9: changing the files needs `signers`. IX.10: declarations are in the signed package. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: this feature is that rule for extensions. |
| 11 | Deterministic, no global mutable state | XI | Yes: values come from the served commit and are fixed until the end. |
| 12 | Administration local-first | XII | Yes: files, `validate`, and `install` work without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a mistake stops one extension only. No value is recorded. |
| 14 | New `unsafe` | XIV | One more import in the SDK's bridge (Unsafe Register). |
| 15 | Pure logic, no panics, documented | XV | Yes. An unchecked value, and a group in a group, cannot be written as types. |
| 16 | Contracts and their tests | XVI | Below. No new port; four suites are extended. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The two known deviations cover more lines of the same kind (Complexity Tracking). |
| 18 | Platforms and how each is built and tested | XVIII | Everything on macOS, Windows, and Linux in CI; mobile builds of the three crates above. |
| 19 | Within core scope | Scope | Yes: the extension runtime. What settings mean is each extension's own. |
| 20 | Quality targets affected | Targets | Determinism, startup, request latency, isolation, optional features, error transparency, extension API: each by a test named above. |
| 21 | Merge gates switched on / not applicable | Gates | None is new. **Extended**: `source-rules` (names and lists of both SDKs), `benchmarks`, `timing`, `tests`. **Not yet applicable**: mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (extension runtime, manifest, templates), 06 (loading an extension), 08 (configuration, extensions, templates), 09 (AD-115 to AD-117), 10 (S-22), 11 (R-35; TD-48 narrowed, TD-51 extended, TD-54), 12 (setting, settings file). `workspace.dsl` stays: no new crate or neighbour. |

**New decisions**:

- **AD-115**: A site's values for an extension are files of their own, one for all environments and one for each that differs.
- **AD-116**: Settings are checked once at the start, for every environment, and read one by one.
- **AD-117**: Templates may put colours and numbers into styles, through one filter that writes nothing else.

**New risk**: **R-35**: somebody writes a password into a setting, and it stays in the history of the repository. Lessened by the reports, the documentation, and the secrets of features 27 and 28, which plugins need no settings for.

**New debt**: **TD-54**: when a new version of an extension renames a setting, an administrator has to rename the value by hand; the install names it.

**After Phase 1 design**: unchanged; every row still holds.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| Manifest, settings files, policy, reports, templates | whisper, application, adapter-templates | configuration, CLI, template language | [configuration.md](contracts/configuration.md) |
| Host interface 0.3.6 | domain, adapter-sandbox | host function | [host-interface.md](contracts/host-interface.md) |
| `setting::*` | domain | types, fns | [data-model.md](data-model.md) |
| `extensions::settings::*`; `Sandbox`, `TemplateEngine`, `Toolchain` (changed) | application | fns, port traits | [library-api.md](contracts/library-api.md) |
| `setting!`, `plugin!`, `theme!`, `Host::setting`; AssemblyScript | sdk, sdk/assemblyscript | public API | [sdk.md](contracts/sdk.md) |
| Settings in test files | adapter-config, whisper, sdk-test | file format | [test-file.md](contracts/test-file.md) |

## Dependency Register

None.

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `crates/sdk/src/wasm.rs` | one more import in its `unsafe extern "C"` blocks, and its call | a module reaches the host only through imports (XIV.1, FFI) | the entry of feature 24; `wasm32` only, so tested by built modules |

## Project Structure

### Documentation (this feature)

```text
specs/029-extension-configuration/
├── plan.md, research.md, data-model.md, quickstart.md, progress.md
├── contracts/{configuration,host-interface,library-api,sdk,test-file}.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/
│   ├── setting.rs, setting/{declared,kind,value,place,resolved}.rs (new)
│   ├── theme/answer.rs
│   └── extension/{access,capability,phase,interface,manifest,project,trial,version}.rs
├── application/src/
│   ├── extensions/settings.rs, settings/{declared,files,check}.rs (new)
│   ├── extensions/{manifest,check,load,installed,install,review,build,trial}.rs
│   ├── configuration/problem.rs, content/fields.rs
│   └── serving/start.rs, themes/{answer,active}.rs
├── adapter-config/src/{render,test_file}.rs; adapter-policy/src/
├── adapter-sandbox/src/{host,settings (new)}.rs
├── adapter-templates/src/{html,rewrite,escape,filters}.rs
├── adapter-toolchain/src/{module,declared,assemblyscript,assemblyscript_settings (new)}.rs
├── sdk/src/{setting (new),host,plugin,theme,recorder,section,wasm}.rs; sdk-test/src/
├── testkit/src/{fakes,conformance}/; xtask/
└── whisper/src/{serve,validate}.rs, extension/; tests/it/settings_*.rs (new), tests/benchmarks/
sdk/assemblyscript/assembly/{setting (new),host}.ts
docs/  features.md (29), guide/{configuration,extensions,policy,secrets,templates,themes,usage}.md, changelog.md, schemas/, flows/, arc42/
```

**Structure Decision**: No new crate: settings bring no external concern. They are rules (`domain`), a use case (`application`), and one more function, filter, or section in adapters that exist.

## Spec Changes (approved and applied 2026-12-24)

1. **The index** (FR-011): today every new commit makes the next start build the index again, whatever it changed. The sentence "MUST NOT cause the index to be built again" becomes "MUST NOT be a reason of its own to build the index again: a commit that changes settings costs what every other commit does." Keeping the index across commits would be a feature of its own (research R13).
2. **Colours in styles** (FR-018, US4): templates refuse every value in `<style>` and `style="…"`, so a theme could hardly show the site's colour. FR-018 gets: "Templates MUST be able to put a colour or a number into a style, and nothing else" (R5). It holds for every value of a template, not only settings.
3. **Dates are stored as UTC** (FR-002, FR-004, FR-017, and the edge case *A date without an offset*; decided by the user on 2026-12-24): "A date MUST be a date and time in UTC, in settings files, declarations, and test files, and extensions MUST get it as UTC. Anything else MUST be refused. The site's time zone MUST be used only to show dates." The edge case becomes: "refused, as is one with another offset: the report says to write UTC". Since the change of feature 09 on the same day (AD-114), dates of posts, pages, and custom fields follow the same rule, so settings and custom fields take the same values.
4. **Problems never repeat a value** (FR-012, FR-021): they name the place, the setting, what is expected, and what kind of thing was found, because a start writes them to the log.

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| XVII.4: platform-specific code covered on its own platform | The new import runs only inside a module. Contract tests run it through built extensions on every platform, but `llvm-cov` cannot measure it (TD-51, as in features 24 to 28 and 81) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |
| XVII.1: 100 % of lines, regions, and functions | The new functions of the AssemblyScript SDK are not Rust, and no maintained coverage tool exists for it. Each export is reached by a fixture, and `source-rules` fails on one that no fixture names (TD-51) | A coverage tool for AssemblyScript is a project of its own |
