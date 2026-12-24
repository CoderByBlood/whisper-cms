---

description: "Tasks for feature 029: Extension configuration"
---

# Tasks: Extension Configuration

**Input**: Design documents from `/specs/029-extension-configuration/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Tasks are grouped by user story. P1: US1 to US3; P2: US4 and US5; P3: US6. Until US5, extensions in tests are modules written in WebAssembly's text form by `testkit`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If one fails, the code is made faster; a limit is changed only after asking the user.
- **Coverage**: 100 % on every platform on its own; the two deviations of plan.md, Complexity Tracking, are the only code not measured.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new `dyn`, dependency, store, or port.** The one new `unsafe` import is in T038.

---

## Phase 1: Setup

- [X] T001 Run the tests of the crates that change (`cargo nextest run -p domain -p application -p adapter-sandbox -p adapter-templates`) on `84028a0`, and measure the existing benchmarks and `crates/whisper/tests/it/{serve_timing,theme_timing}.rs` in a release build as the base for T047 and T048. Find why `a_thousand_requests_tell_the_same_plugins_the_same_in_the_same_order` in `crates/whisper/tests/it/plugin_events_order.rs` fails when the whole suite runs, and correct the cause without changing only a limit. Record the figures in `specs/029-extension-configuration/progress.md`

---

## Phase 2: Foundational (blocking)

**Purpose**: Declarations and values, the capability, the host interface 0.3.6, and reading in the sandbox. A server behaves as before at the end of this phase.

### Rules in `domain`

- [X] T002 [P] Write `crates/domain/tests/it/setting_declared.rs` for `data-model.md` `SettingName`, `SettingType`, `SettingDeclaration`, `Shape`, `GroupField`, and `SettingDeclarations`: every limit from both sides, `required` with a default, defaults that break each rule, the count with the fields of groups, and the order
- [X] T003 [P] Write `crates/domain/tests/it/setting_values.rs` for `data-model.md` `SettingValue`, `Color`, `SettingAddress`, `ContentDate`, and `Settings`: every type and rule from both sides; the same table of cases against custom fields and settings (FR-002; an `address` that is a path is the one difference); a whole number for a `decimal`, a text for a number, one value for a list, and an empty text; dates only in UTC; the entry and field in each problem, and no value in any problem or `Debug`; the JSON of contracts/host-interface.md, and 64 KiB from both sides
- [X] T004 [P] Write `crates/domain/tests/it/setting_place.rs` for `data-model.md` `SettingsPlace` and *Which value applies*: every row, empty lists and groups, whole lists and groups replaced; the properties that a place is read back as what it was made of and that no two are equal, also where case does not count
- [X] T005 [P] Write `crates/domain/tests/it/random_settings.rs`: random declarations and values are refused or give values that keep every rule, and none panics.
- [X] T006 Implement `crates/domain/src/setting.rs` and `crates/domain/src/setting/{declared,kind}.rs`: `data-model.md` `SettingName`, `SettingType`, `SettingDeclaration` (its `label`, `description`, `required`, and `Shape`), `Shape.rules`, `Shape.counts`, `Shape.default`, `GroupField`, and `SettingDeclarations` (their number and names), on the `FieldRules` of custom fields (R3) (T002)
- [X] T007 Implement `crates/domain/src/setting/value.rs`: `data-model.md` `Color`, `SettingAddress`, and `SettingValue`, with `SettingDeclaration::check` as the only way to one, and a `compile_fail` doctest for it; dates through `data-model.md` `ContentDate` (T003, T005)
- [X] T008 Implement `crates/domain/src/setting/{place,resolved}.rs`: `data-model.md` `SettingsPlace`, *Which value applies*, and `Settings` (its size and `Debug`), with the base path of the site in front of paths (R8) (T003, T004)
- [X] T009 Extend the host interface to 0.3.6, with tests first in `crates/domain/tests/it/{extension_access,extension_events,extension_manifest,extension_project,policy}.rs`:
  - `data-model.md` `Capability`, `HostCall`, and `Phase` in `crates/domain/src/extension/{capability,phase,interface,version}.rs`, with the text of contracts/configuration.md, *Policy*
  - `data-model.md` `Manifest`, `project::Built`, `project::Settings`, and `compose` (their `settings`) in `crates/domain/src/extension/{manifest,project}.rs`
  - `data-model.md` `Access.settings` and `Access::with_settings` in `crates/domain/src/extension/access.rs`
  - packages for 0.3.0 to 0.3.5 still load unchanged (FR-025)

### Manifest and sandbox

- [X] T010 [P] Write `crates/application/tests/it/setting_declarations.rs`: every row and problem of contracts/configuration.md, *Manifest*, at its place; `configuration` now names `settings` as the help (R1); the same problems for a manifest and for what a project declares, where a date is a text, as JSON has no dates
- [X] T011 [P] Extend `crates/testkit/src/conformance/sandbox.rs` and `crates/testkit/src/fakes/sandbox.rs` as contracts/library-api.md says for `Sandbox::run`: every phase, every result of contracts/host-interface.md, a capacity that is too small, a name that is too long or not UTF-8, an address outside the memory, its work, and two extensions one after the other. Add modules that read settings to `crates/testkit/src/packages/`
- [X] T012 Implement `declarations` in `crates/application/src/extensions/{settings (new),settings/declared (new)}.rs`, and use it in `crates/application/src/extensions/manifest.rs`, with `too-many-settings` in `crates/application/src/configuration/problem.rs` and `capability-not-requested` in both directions. Share `field_value` and its checks with `crates/application/src/{configuration/fields,content/fields}.rs` (T010)
- [X] T013 Implement `whispercms:settings` in `crates/adapter-sandbox/src/{settings (new),host,engine}.rs`: linked only for modules that import it, answered from `Access` (R7) (T011)

**Checkpoint**: The suite passes. A manifest can declare settings, and the sandbox can give values that a test puts into `Access`.

---

## Phase 3: User Story 1 - The administrator sets up an extension (Priority: P1) 🎯 MVP

**Goal**: Values of the shared file reach every handler, and reports say what can be set.

**Independent Test**: A plugin that answers with its settings gives the value of one and the default of another.

### Tests for User Story 1

- [X] T014 [P] [US1] Write `crates/application/tests/it/settings_check.rs` for `check_settings` and `SettingsFiles` of contracts/library-api.md with the shared file: values, defaults, none, an extension without a file, no file and no settings, 1 MiB for a file, a file that cannot be read, `schema`, and files for an extension that is not installed. Extend `crates/application/tests/it/extension_load.rs`: values are in `Access` before `start` runs, and the fingerprint changes with each value, also with a default that a new version changes, also without the grant, but is as before for extensions without settings (FR-011); the span of loading has the number of settings and no value
- [X] T015 [P] [US1] Write `crates/whisper/tests/it/settings_serve.rs`: scenarios 1 to 4 of US1; a value read in every phase, `start` included; a changed file has no effect until the next start; packages made before this feature behave as before (FR-025); an install, a replacement, and the removal of an extension leave its files as they are (FR-009)
- [X] T016 [P] [US1] Extend `crates/whisper/tests/it/{extension_validate,extension_install}.rs` for contracts/configuration.md, *Reports*: the list, the lines to add for each type with a placeholder that passes its own rules where one can, the sentence about secrets, and the JSON against `docs/schemas/{extension-report,serve}.schema.json`

### Implementation for User Story 1

- [X] T017 [US1] Implement `SettingsFiles` and `check_settings` in `crates/application/src/extensions/settings/{files,check}.rs` (new): `data-model.md` *`application::extensions::settings`*, with the signature for all environments and, until T044, the shared file only (T014)
- [X] T018 [US1] Load settings as `data-model.md` *The settings of an extension at the start* says, in `crates/application/src/extensions/{load,installed,check}.rs`, with `CheckPorts` of contracts/library-api.md, and `crates/application/src/serving/start.rs`; `LoadedExtensions::fingerprint` covers the values of the server's environment, also when the capability is not granted; the span of loading has the number of settings (T014, T015)
- [X] T019 [US1] Pass the folder, the environments, and the base address in `crates/whisper/src/{serve,validate,theme_render}.rs` and `crates/whisper/src/extension/{install,validate,test}.rs` (T015)
- [X] T020 [US1] Show settings in `crates/whisper/src/extension/{report,settings (new)}.rs` and `crates/whisper/src/serve.rs`, and extend `docs/schemas/{extension-report,serve}.schema.json` (T016)

**Checkpoint**: The MVP. A site gives a plugin its settings.

---

## Phase 4: User Story 2 - Mistakes are found before visitors see them (Priority: P1)

**Goal**: Every mistake is reported at once, at its place, before a commit; at a start it stops only its extension.

**Independent Test**: A value that breaks each rule is found by `whisper validate`, and the site is served without this extension.

### Tests for User Story 2

- [X] T021 [P] [US2] Extend `crates/application/tests/it/settings_check.rs`: each row of the table in contracts/configuration.md, *Settings files*, but those for environments, all in one run, with place, entry, and field; the nearest name; every rule of every type (SC-002). Write `crates/adapter-config/tests/it/random_settings_timing.rs`: a million random settings files, as text, are refused or give values that keep every rule, and none panics (SC-003), with a short run in `crates/adapter-config/tests/it/random_settings.rs`. Test that no message, help, or `Debug` has a value of a settings file, its lines included (FR-012)
- [X] T022 [P] [US2] Write `crates/whisper/tests/it/settings_mistakes.rs`: scenarios 1 to 6 of US2; the start serves everything else and says why, also when the extension is the active theme; `install` over an older version names what no longer fits, is missing, or is no longer read, and installs; mistakes are found without the grant (R6)
- [X] T023 [P] [US2] Write `crates/whisper/tests/it/settings_untold.rs`: a marked value, valid and invalid, is in no log, metric, trace, or report of `serve`, `validate`, `install`, and `test` (FR-021)

### Implementation for User Story 2

- [X] T024 [US2] Report every problem of contracts/configuration.md, *Settings files*, in `crates/application/src/extensions/settings/{files,check}.rs`, with `settings-too-large`, `unexpected-file`, and `settings-not-installed` in `crates/application/src/configuration/problem.rs` and `crates/adapter-config/src/render.rs`. The help of `unexpected-file` names files that tools leave behind, such as `.DS_Store`, as that of packages does. A syntax error of TOML gives its place without the line's text (T021)
- [X] T025 [US2] Refuse the extension at a start as `RefusedPackage` in `crates/application/src/extensions/{load,installed}.rs`, and give way to the default theme in `crates/application/src/themes/active.rs` (T022)
- [X] T026 [US2] Check the site's files in `crates/whisper/src/validate.rs` and `crates/whisper/src/extension/install.rs`, and compare with the version before in `crates/application/src/extensions/{install,review}.rs` (T022, T023)

---

## Phase 5: User Story 3 - Settings belong to one extension (Priority: P1)

**Goal**: No extension learns of another's settings or changes any.

**Independent Test**: A hostile extension beside another gets none of its values and changes none.

### Tests for User Story 3

- [X] T027 [P] [US3] Write `crates/whisper/tests/it/settings_hostile.rs`: scenarios 1 to 3 of US3; names that look like paths, other extensions, or files; reading without a grant is denied, counted, and logged; required and not granted is not loaded; optional and not granted gets no defaults (Edge Cases)
- [X] T028 [P] [US3] Extend `crates/whisper/tests/it/pull_signers.rs` for FR-008: a signer for `settings/acme/shop/*` changes this extension's files and no others, no configuration, and no package

### Implementation for User Story 3

- [X] T029 [US3] Extend `crates/application/src/extensions/review.rs` with the grant's text and advice for `read-settings`, and whatever T027 and T028 show to be missing in `crates/adapter-sandbox/src/settings.rs` and `crates/adapter-policy/src/schema.rs`

**Checkpoint**: Safe to use for plugins.

---

## Phase 6: User Story 4 - A theme is adapted to a site (Priority: P2)

**Goal**: Templates and handlers of a theme have its settings, colours in styles included.

**Independent Test**: Other values for a colour, a picture, and a number change the pages without a change to the package.

### Tests for User Story 4

- [X] T030 [P] [US4] Extend `crates/testkit/src/conformance/template_engine.rs` and `crates/adapter-templates/tests/it/{escaping,language}.rs` for contracts/configuration.md, *Templates*: the filter `css` with every kind of value in `<style>`, in `style="…"`, and in text; `css` missing or not last is `template-unsafe-place` with the help; still nothing in scripts. A property test: what it writes has only the characters of research R5, and an HTML parser sees the same page around it
- [X] T031 [P] [US4] Extend `crates/domain/tests/it/theme_answer.rs`: `ThemeAnswer::context` with `settings`, and a value of that name from the handler first (R9)
- [X] T032 [P] [US4] Write `crates/whisper/tests/it/settings_theme.rs`: scenarios 1 to 3 of US4; an address in `href` and `src` stays an address, whatever its text; base path in front of pictures and paths; without the grant the name is missing; `date` shows a UTC setting in `site.time_zone` on both sides of a clock change while a handler reads the same bytes; `whisper theme render` takes `settings` from its context file

### Implementation for User Story 4

- [X] T033 [US4] Implement the filter `css` and the guard's exception for it in `crates/adapter-templates/src/{filters,escape,html,rewrite}.rs`, and in `crates/testkit/src/fakes/templates.rs` (T030)
- [X] T034 [US4] Give templates `settings` through `data-model.md` `ThemeAnswer::context` in `crates/domain/src/theme/answer.rs` and `crates/application/src/themes/{answer,active}.rs`, made once at the start and only with the grant (T031, T032)

---

## Phase 7: User Story 5 - Write and test settings with the SDK (Priority: P2)

**Goal**: Declaring, reading, and testing settings in Rust and AssemblyScript.

**Independent Test**: The same extension in both languages gives the same manifest and gets the same values.

### Tests for User Story 5

- [X] T035 [P] [US5] Write `crates/sdk/tests/it/setting.rs`, and extend `crates/sdk/tests/it/{host,plugin,theme}.rs` and the doctests for contracts/sdk.md, *Rust*: every type, list, and group with its `Option`, `Denied` and `Unreadable`, the section, `Recorder`, and each `compile_fail`
- [X] T036 [P] [US5] Extend `crates/testkit/src/conformance/toolchain.rs`, `crates/adapter-toolchain/tests/it/{assemblyscript,rust}.rs`, and `crates/application/tests/it/extension_build.rs` for contracts/sdk.md, *AssemblyScript* and *Build*: declarations from the section and from `package.json`; a default that breaks its rule and every other mistake refused with the setting's name; numbers that JSON cannot say; dates that are not UTC; two names that become one; a `settings.ts` that the build did not write
- [X] T037 [P] [US5] Extend `crates/domain/tests/it/extension_trial.rs`, `crates/adapter-config/tests/it/test_file.rs`, `crates/application/tests/it/extension_trial.rs`, and `crates/sdk-test/tests/it/run.rs` for contracts/test-file.md: each rule, and that `moment` and `signed_at` are only in UTC too (FR-002), which changes the cases there that have another offset. Write the same plugin and the same theme with every type, list, and group in both languages in `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/settings/`, and `crates/whisper/tests/it/settings_sdk.rs`: the same manifests and values (SC-009). Its toolchain tests are in the group `fixture-builds` of `.config/nextest.toml`

### Implementation for User Story 5

- [X] T038 [US5] Implement `crates/sdk/src/setting.rs` (new), and extend `crates/sdk/src/{host,lib,plugin,theme,recorder,section,wasm}.rs`. The import in `wasm.rs` is the only new `unsafe`, with its `SAFETY` comment (T035)
- [X] T039 [P] [US5] Implement `sdk/assemblyscript/assembly/setting.ts` (new), and extend `host.ts` and `index.ts` there (T037)
- [X] T040 [US5] Read declarations in `crates/adapter-toolchain/src/{module,declared,assemblyscript}.rs`, and write `assembly/settings.ts` in `crates/adapter-toolchain/src/assemblyscript_settings.rs` (new) (T036)
- [X] T041 [US5] Write manifests with `settings`, the capability, and `^0.3.6` in `crates/domain/src/extension/project.rs` and `crates/application/src/extensions/build.rs`, with the checks of T012 (T036)
- [X] T042 [US5] Give settings in test files: `data-model.md` `trial::TestFile` and `trial::Trial` (their `settings` and `refused_settings`) in `crates/domain/src/extension/trial.rs`, `crates/application/src/extensions/trial.rs`, `crates/adapter-config/src/test_file.rs`, `crates/sdk-test/src/{report,test,toml}.rs`, `crates/whisper/src/extension/test.rs`, and `docs/schemas/extension-test.schema.json`, checked by `check_settings`. Read `moment` and `signed_at` only in UTC, also in `crates/sdk-test/src/test.rs` (T037)
- [X] T043 [US5] Extend `source-rules` in `crates/xtask/src/source_rules.rs`, test first in `crates/xtask/tests/it/source_rules.rs`: the new exports of the AssemblyScript SDK, and that types, rules, results, and limits are the same in `domain` and both SDKs (SC-009)

---

## Phase 8: User Story 6 - Staging and production differ (Priority: P3)

**Goal**: A file for an environment overrides the shared one there and nowhere else.

**Independent Test**: After merging the branch of `staging` into that of `production`, each server has its own values.

- [X] T044 [P] [US6] Extend `crates/application/tests/it/settings_check.rs`: the shared file and one for each environment; an environment file alone; a value needed and set only in some; a mistake in the shared file that another file replaces still counts; mistakes in another environment's file are a warning at the start and a problem in `validate`; `unknown-environment`; the environment in each report, and `shared`, `own`, `default`, or `none` for each setting (FR-007, FR-013, FR-021)
- [X] T045 [P] [US6] Write `crates/whisper/tests/it/settings_environments.rs`: scenarios 1 to 5 of US6 with real branches and a merge, and a signer for `settings/*/settings.staging.toml`
- [X] T046 [US6] Read and check the files of all environments in `crates/application/src/extensions/settings/{files,check}.rs`, with `unknown-environment` in `crates/application/src/configuration/problem.rs`, and show them in `crates/whisper/src/extension/{report,settings}.rs` and `crates/whisper/src/{serve,validate}.rs` (T044, T045)

---

## Phase 9: Verification & Cross-Cutting Concerns

- [X] T047 [P] Write `crates/whisper/tests/it/settings_timing.rs` for SC-005 against the figures of T001, and SC-006: 20 extensions of 100 settings, the start, and pages when every handler reads its settings
- [X] T048 [P] Add the benchmark `extensions/setting` in `crates/whisper/tests/benchmarks/extensions.rs`, with an allowance from measured numbers. The existing benchmarks do not get slower
- [X] T049 [P] Write the chapter *Settings* of `docs/guide/extensions.md`, and update `docs/guide/{configuration,policy,secrets,templates,themes,usage}.md` for FR-024: declaring, types, rules, limits, places, environments, granting, reading, the filter `css`, every problem, UTC, and that settings are no place for secrets or visitors' personal data. Its examples, a plugin and a theme, run in both languages from the document in `crates/whisper/tests/it/settings_docs.rs`; the tables are compared with the code in `crates/application/tests/it/extension_docs.rs`
- [X] T050 [P] Update `docs/changelog.md`, `docs/contributing/observability.md`, and `README.md`
- [X] T051 [P] Update arc42 as plan row 22 says: `docs/arc42/` 05, 06, 08 to 12, with AD-115 to AD-117, S-22, R-35, TD-48 narrowed, TD-51 extended, and TD-54, and `docs/flows/WhisperCMS-Flow-Server-Startup.puml` and `WhisperCMS-Flow-Extension-Build.puml`; then `cargo make generate-diagrams` and `cargo make check-diagrams`
- [X] T052 Remove code that no contract reaches (XVII.2), and reach 100 % coverage on this platform
- [X] T053 Follow quickstart.md by hand in both languages without a network, and time SC-001 and SC-008
- [X] T054 Run the fast local check of `docs/contributing/engineering-standards.md` from a clean coverage state, and by name in a release build the timing tests of T021 and T047

---

## Dependencies & Execution Order

- **Setup** first, then **Foundational**, which blocks every story. Within it T006, T007, T008, and T009 follow one another.
- **US1** needs only the foundation. **US2** needs US1. **US3** needs US1. **US4** needs US1. **US5** needs US1, and US4 for its theme. **US6** needs US2.
- US2 and US6 change the same files, so they do not run side by side.
- **Verification** comes last. Within a story: tests, `domain`, `application`, adapters, `whisper`.

## Parallel Examples

- **Foundation**: T002 to T005 together; T010 beside T011, then T012 beside T013.
- **US1**: T014 to T016. **US2**: T021 to T023. **US3**: T027 and T028. **US4**: T030 to T032, then T033 beside T034. **US5**: T035 to T037, then T039 beside T038. **US6**: T044 and T045.
- **Verification**: T047 to T051; measuring (T047, T048) alone on the machine.

## Implementation Strategy

1. **MVP**: Phases 1 to 3. A site sets up a plugin.
2. **Safe to serve**: Phases 4 and 5. Nothing before them may be released.
3. **Complete**: themes in 6, SDKs in 7, environments in 8.
4. At every checkpoint the whole suite passes. The feature is one pull request, together with the change of dates to UTC (`84028a0`).

## Coverage of the Specification

| Requirement | Tasks |
|---|---|
| FR-001 | T002, T006, T009, T010, T012 |
| FR-002 | T002, T003, T006, T007, T030, T037, T042 |
| FR-003 | T002, T003, T006, T007 |
| FR-004 | T002, T006, T010, T012 |
| FR-005 | T002, T003, T006, T008, T010, T024 |
| FR-006 | T004, T008, T014, T017 |
| FR-007 | T004, T008, T044, T046 |
| FR-008 | T028, T045 |
| FR-009 | T015 |
| FR-010 | T014, T015, T018, T019 |
| FR-011 | T014, T018 |
| FR-012 | T003, T021, T024 |
| FR-013 | T021, T022, T025, T044, T046 |
| FR-014 | T019, T022, T026, T044, T046 |
| FR-015 | T009, T013, T027, T029 |
| FR-016 | T009, T011, T013, T015, T027 |
| FR-017 | T003, T008, T011, T013 |
| FR-018 | T030, T031, T032, T033, T034 |
| FR-019 | T027 |
| FR-020 | T009, T027 |
| FR-021 | T016, T020, T023, T044, T046 |
| FR-022 | T035, T036, T038, T039, T040, T041 |
| FR-023 | T037, T042 |
| FR-024 | T049 |
| FR-025 | T009, T015, T031 |
| SC-001 | T016, T053 |
| SC-002 | T021, T022 |
| SC-003 | T005, T021, T054 |
| SC-004 | T027 |
| SC-005 | T001, T047 |
| SC-006 | T047 |
| SC-007 | T003, T008, and every test on each platform in CI |
| SC-008 | T053 |
| SC-009 | T037, T043 |

## Where some tests are

- T009: the policy's rules are tested in `crates/adapter-policy/tests/it/signers.rs`.
- T045: the signer of settings is tested in `crates/whisper/tests/it/pull_signers.rs`.
- What reports say is tested in `crates/whisper/tests/it/settings_reports.rs`, and loading in `crates/application/tests/it/settings_load.rs`.
- T043: the SDKs repeat only the types and the results of the host interface; the limits are checked by the build.
