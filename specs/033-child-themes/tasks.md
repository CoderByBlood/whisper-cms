---

description: "Tasks for feature 033: Child themes"
---

# Tasks: Child Themes

**Input**: Design documents from `/specs/033-child-themes/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story, in their order. P1: US1 to US3; P2: US4 and US5.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **CI**: no job is added, no time limit raised, and nextest's configuration stays as it is.
- **Coverage**: 100 % on every platform on its own, without exceptions for this feature.
- **Paths that are shown**: joined part by part, never from a text with `/`, so that Windows shows them in its own way.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new crate, dependency, `dyn`, `unsafe`, or port.** *Overrides* and *adds* are the words for what a child has; *resolved theme* is the word for the result.
- **The signing key**: the private half of the project's key is only with the user. From T042 to T067 a throwaway key signs the default theme, as many tests load the signed package. Its private half is kept outside the repository, `publisher.pub` is marked with the comment `throwaway`, and `cargo xtask default-theme check` fails while it is there. T067 puts the project's `publisher.pub` back, as it is on `main`. Nothing signed with the throwaway key is committed.

---

## Phase 1: Setup

- [X] T001 Measure the benchmarks and `crates/whisper/tests/it/{serve_timing,theme_timing,default_theme_timing}.rs` in a release build on the commit where the branch starts, and what compiling the default theme's templates takes of a start, as the base for T026 and T069. Record the figures in `specs/033-child-themes/progress.md`

---

## Phase 2: Foundational

**Purpose**: The rules of inheriting, a package without code, and templates that reach the parent's own.

### Tests

- [X] T002 [P] Write `crates/domain/tests/it/theme_inheritance.rs` for *Rules of resolving*, step 3, of data-model.md: `merge` for templates and assets, `Offers::over` with the limit of 50, `AcceptanceRules::over` for pages and feeds in each combination of what child and parent say, and the properties of contracts/library-api.md (an empty child changes nothing; the order of the input does not matter; every key of either is there once)
- [X] T003 [P] Extend `crates/domain/tests/it/{extension_manifest,proposal_rules,template,theme_assets}.rs` for `data-model.md` `extension::Parent`, `extension::VersionRange`, host interface 0.3.10, reading back what `Manifest::to_toml` writes, `theme::Assets` with origins and unchanged addresses, and `template::RenderFailure.original`
- [X] T004 [P] Extend `crates/application/tests/it/{extension_manifest,extension_docs}.rs` for every row of *A child's `extension.toml`* in contracts/configuration.md, each with its place and help, and `[parent]` and `[defaults]` in a plugin and in a theme with a module
- [X] T005 [P] Extend `crates/application/tests/it/{extension_check,extension_seal,child_theme_load}.rs`: a child without a module is checked, sealed, and compared like any package; one with a module is refused; a theme without parent and module is refused as before; signature, trust, grants, and limits hold for a child on its own (FR-004)
- [X] T006 [P] Extend the suite `crates/testkit/src/conformance/template_engine.rs` for *In templates of a child* of contracts/host-interface.md: `extends` and `include` of an original, `super()`, an original that names resolved templates, an unused original with a mistake that harms nothing, circles through originals, HTML and XML, a failure that tells which of two templates it is, an original that is not there, and `parent:` without any original. Run it in `crates/testkit/tests/it/` and `crates/adapter-templates/tests/it/conformance.rs`

### Implementation

- [X] T007 Implement `data-model.md` `theme::inheritance::Origin` and `theme::inheritance::Merged` in `crates/domain/src/theme/inheritance.rs`, `data-model.md` `theme::Offers` in `crates/domain/src/theme/offers.rs`, `data-model.md` `theme::Assets` in `crates/domain/src/theme/asset.rs`, and `data-model.md` `proposal::AcceptanceRules` in `crates/domain/src/proposal/rules.rs`, pure and total (T002)
- [X] T008 Implement `data-model.md` `extension::VersionRange` and `HostInterface::CURRENT` 0.3.10 in `crates/domain/src/extension/version.rs`, and `data-model.md` `extension::Parent.id`, `extension::Parent.versions`, and `extension::Manifest.parent` in `crates/domain/src/extension/manifest.rs`. Correct the version in the tests and comments that name it, but not in the SDKs' requirement, which stays `^0.3` (T003)
- [X] T009 Read and check `[parent]` and `[defaults]` in `crates/application/src/extensions/{manifest,check}.rs` and `crates/application/src/configuration/`, with the problem codes of contracts/configuration.md. `[defaults]` is kept as written, with positions (T004)
- [X] T010 Let a package have no module exactly if it names a parent, `data-model.md` `extensions::CheckedPackage`, in `crates/application/src/extensions/{check,contents,installed,seal}.rs`, and let `crates/testkit/src/packages.rs` make children (R2, T005)
- [X] T011 Extend `TemplateSource` and `TemplateEngine` in `crates/application/src/templates/port.rs`, `data-model.md` `template::RenderFailure.original` in `crates/domain/src/template/failure.rs`, the fake in `crates/testkit/src/fakes/templates.rs`, and the adapter in `crates/adapter-templates/src/{lib,graph,errors}.rs` (R4, T006)

**Checkpoint**: a child is a valid package, and its templates can name the parent's.

---

## Phase 3: User Story 1 - Change one thing, and keep the rest (Priority: P1)

**Goal**: A site is shown through a child and its parent.

**Independent Test**: A child of the default theme with one partial, one asset, and one new template. Compare every page kind with that of the parent.

### Tests

- [X] T012 [P] [US1] Write `crates/testkit/src/plain_inheritance.rs`, a plain reading of the rules, with random pairs of packages, and its own tests in `crates/testkit/tests/it/`
- [X] T013 [P] [US1] Write `crates/application/tests/it/child_theme.rs` for `inherit`: every row of *The pair* in contracts/configuration.md, but for settings, with its place; step 1 of the data model alone, all others together; two paths that differ only in capitals; a layout without a block that the parent fills, told at the parent's file with the name of the child's; notices for the child's files only; limits of the result
- [X] T014 [P] [US1] Write `crates/application/tests/it/random_inheritance.rs` with few pairs, and `crates/application/tests/it/random_inheritance_timing.rs` with 10,000 (SC-004), against T012
- [X] T015 [P] [US1] Write `crates/application/tests/it/child_theme_load.rs`: parent before and after the child in the order of names; only the active pair is resolved, prepared, and tried; a second child and the parent's other child are only checked; the same commit gives the same fingerprint, and another file of either gives another; the start for each unusable parent (FR-020)
- [X] T016 [P] [US1] Write `crates/application/tests/it/child_theme_shown.rs`: the hierarchy over both (FR-007), offers, assets of both with whose package they are read from, the parent's routes and acceptance, access and settings of the parent's code, and quarantine under the parent's name
- [X] T017 [P] [US1] Write `crates/whisper/tests/it/child_theme_pages.rs`: an empty child of the default theme against its parent, byte for byte, on both test sites (SC-003); a partial, an asset, and a template for one category, with nothing else changed; the rows of contracts/http.md
- [X] T018 [P] [US1] Write `crates/whisper/tests/it/child_theme_unusable.rs`: a table of every way in which a parent can be unusable (SC-006), each served, with the built-in pages, no asset of either theme, and a warning that names the theme; T031 adds `whisper validate`
- [X] T019 [P] [US1] Write `crates/whisper/tests/it/child_theme_timing.rs` for SC-005: start and answers with an empty child against the parent alone

### Implementation

- [X] T020 [US1] Implement `inherit` with `data-model.md` `themes::Parts`, `themes::ResolvedTheme.child`, `themes::ResolvedTheme.code`, `themes::ResolvedTheme.overrides`, `themes::ResolvedTheme.adds`, and `themes::Unfit` in `crates/application/src/themes/inherit.rs`, with the steps of *Rules of resolving* but step 4 (T012, T013, T014)
- [X] T021 [US1] Implement `parent_of` in `crates/application/src/themes/inherit.rs`, and resolve the active pair in `crates/application/src/extensions/load.rs` (R3, T015)
- [X] T022 [US1] Give `ActiveTheme` in `crates/application/src/themes/active.rs` the resolved theme and the two names of R8, `data-model.md` `themes::ActiveTheme`, report an unusable pair as `data-model.md` `themes::NotShown`, and use them in `crates/application/src/themes/{answer,facts,check}.rs` and `crates/application/src/serving/{start,answer}.rs` (T016)
- [X] T023 [US1] Ask the resolved theme for routes, offers, and acceptance everywhere else that asked the active theme's manifest: `crates/application/src/extensions/{review,offered,routes}.rs`, `crates/application/src/themes/check.rs`, and `crates/whisper/src/{serve,validate}.rs` (R6, T016)
- [X] T024 [US1] Keep the parent among the loaded extensions, so that it gets the events that its manifest subscribes to under its own name, and the child among the installed ones, which are checked and never run, in `crates/application/src/extensions/{load,events}.rs` (T015)
- [X] T025 [US1] Let `whisper serve` start and serve with a pair in `crates/whisper/src/serve.rs` (T017, T018)
- [X] T026 [US1] Run T019 and the benchmarks before more is built on it (R14). Make the code faster if a target is missed. Record the figures in `specs/033-child-themes/progress.md`

**Checkpoint**: a hand-made child changes one thing on a site.

---

## Phase 4: User Story 2 - Take the parent's new version (Priority: P1)

**Goal**: New parents keep the child's changes, and one that does not fit is noticed first.

**Independent Test**: Install a newer parent that changes an inherited template, one that drops a partial that the child uses, and one outside the versions that the child names.

### Tests

- [X] T027 [P] [US2] Extend `crates/application/tests/it/{extension_install,add_theme}.rs` for *`whisper extension install`, `whisper theme add`* in contracts/whisper-cli.md: child first and parent first; both with new versions; a parent that drops, renames, or adds a colliding setting, raises its version, or gets a parent itself; two children; nothing is written on a refusal, with `--replace` too
- [X] T028 [P] [US2] Extend `crates/application/tests/it/child_theme_load.rs`: every installed child is resolved with its parent, and the refused ones tell which theme is concerned
- [X] T029 [P] [US2] Write `crates/whisper/tests/it/child_theme_update.rs`: a newer parent with the same names changes no other file of the site, and its new parts are shown (SC-008); a refusal in words and in JSON, with the way out

### Implementation

- [X] T030 [US2] Check installed children against an offered parent, and an offered child against its installed parent, in `crates/application/src/extensions/install.rs`, with `ChildDoesNotFit` and the notice `parent-needed` (R10, T027)
- [X] T031 [US2] Resolve every child in `crates/application/src/extensions/installed.rs`, and report it in `crates/application/src/themes/check.rs` at `site.theme` and in `crates/whisper/src/validate.rs`, with what each child overrides and adds (FR-027, T028). Extend `crates/whisper/tests/it/child_theme_unusable.rs` first with `whisper validate` for each way
- [X] T032 [US2] Tell refusals and notices in `crates/whisper/src/extension/install.rs` and `crates/whisper/src/theme_add.rs` (T029)

**Checkpoint**: an owner learns of a broken pair before visitors do.

---

## Phase 5: User Story 3 - Start a child theme with one command (Priority: P1)

**Goal**: From nothing to a changed footer with only `whisper`, Git, and a key.

**Independent Test**: On a computer with only these, make, test, sign, and install a child.

### Tests

- [X] T033 [P] [US3] Extend the suite `crates/testkit/src/conformance/folder.rs`: a module that the new files do not have is removed. It runs for the fake and in `crates/adapter-toolchain/tests/it/conformance.rs`
- [X] T034 [P] [US3] Extend `crates/application/tests/it/{extension_build,extension_starter,extension_trial}.rs`: a child is built without the port `Toolchain`, with its manifest byte for byte; a project with `extension.toml` and no parent is refused; the pair's problems are at the project's files; tests run on the resolved theme, with `expect.theme`
- [X] T035 [P] [US3] Extend `crates/domain/tests/it/extension_trial.rs` and `crates/adapter-config/tests/it/test_file.rs` for `expect.theme`
- [X] T036 [P] [US3] Write `crates/whisper/tests/it/child_theme_commands.rs`, with a `PATH` without compilers and without network: *Finding the parent* in each order; `new`, `theme parts`, `theme take`, `build`, `test`, `validate`, and `seal`, each row of contracts/whisper-cli.md, in words and in JSON; the new project builds and passes its tests unchanged, and its pages are the parent's
- [X] T037 [P] [US3] Extend `crates/whisper/tests/it/{default_theme_pages,cli}.rs`: the blocks `head` and `brand` of the default theme can be filled by a child, and its own pages have the same bytes as before (R13)

### Implementation

- [X] T038 [US3] Remove a module that is left over in `crates/adapter-toolchain/src/folder.rs` and in `crates/testkit/src/fakes/folder.rs`, and say so at the port in `crates/application/src/extensions/ports.rs` (T033)
- [X] T039 [US3] Build a child in `crates/application/src/extensions/build.rs` (R11), and test one in `crates/application/src/extensions/trial.rs`, with `expect.theme` in `crates/domain/src/extension/trial.rs` and `crates/adapter-config/src/test_file.rs` (T034, T035)
- [X] T040 [US3] Find the parent in the order of R12 in `crates/whisper/src/parent.rs`, and add `--parent` and `--site` in `crates/whisper/src/cli.rs` and `crates/whisper/src/extension/{build,test,validate}.rs`. Without a parent, check in `crates/application/src/extensions/seal.rs` what can be checked, and never report the package as good (FR-025, T036)
- [X] T041 [US3] Write the starter in `crates/whisper/starters/child/` and `whisper extension new --parent` in `crates/whisper/src/extension/new.rs` and `crates/application/src/extensions/starter.rs` (T034, T036)
- [X] T042 [US3] Add the blocks `head` and `brand` to `crates/whisper/starters/theme/templates/layout.html`, run `cargo xtask default-theme build`, and sign with the throwaway key (T037). Both blocks are the only change of the default theme in this feature
- [X] T043 [US3] Implement `whisper theme parts` in `crates/whisper/src/theme_parts.rs` and `whisper theme take` in `crates/whisper/src/theme_take.rs`, with paths checked as those of a package, so that none leaves the project (T036)
- [X] T044 [US3] List what a child overrides and adds in `crates/whisper/src/extension/{validate,report}.rs` (T036)

**Checkpoint**: somebody without a compiler has a child theme.

---

## Phase 6: User Story 4 - Other defaults for settings (Priority: P2)

**Goal**: A child's defaults count where the site says nothing.

**Independent Test**: A parent with three settings and a child that changes the default of one and adds one. Look at the values with and without those of the site.

### Tests

- [X] T045 [P] [US4] Extend `crates/domain/tests/it/setting_values.rs` for `data-model.md` `setting::Source`: the four layers in each combination
- [X] T046 [P] [US4] Extend `crates/application/tests/it/{settings_check,settings_load,child_theme}.rs`: each environment; a required setting with only the child's default; a wrong value and an unknown name at their places in the child's manifest, dates in UTC; `setting-taken`; the defaults of a child that is not the site's theme do not count; the parent's code gets only its own settings, templates get both; a child's own settings without `read-settings` are refused as for any extension
- [X] T047 [P] [US4] Write `crates/whisper/tests/it/child_theme_settings.rs`: values stay when the site changes from parent to child and back (FR-014); the source `child` in the start report and in reports of settings; `extension test` with a child's defaults

### Implementation

- [X] T048 [US4] Add `data-model.md` `setting::Source` `Child` in `crates/domain/src/setting/resolved.rs` (T045)
- [X] T049 [US4] Implement step 4 of *Rules of resolving* in `crates/application/src/themes/inherit.rs`, the third layer in `crates/application/src/extensions/settings/{check,files,trial}.rs`, and the site's theme in `SiteSettings` (R7, T046)
- [X] T050 [US4] Make the values of both once for templates in `crates/application/src/themes/active.rs` (T046)
- [X] T051 [US4] Tell the source `child` in `crates/whisper/src/extension/settings.rs` and `crates/whisper/src/serve.rs`, and list settings in `crates/whisper/src/theme_parts.rs` (T047)

**Checkpoint**: a child changes the look by defaults alone.

---

## Phase 7: User Story 5 - Know what comes from where (Priority: P2)

**Goal**: Every report names the theme of each part.

**Independent Test**: For every page kind, ask which template showed it and which theme it is from. Make the parent's code fail, then a template of the child, and read the log.

### Tests

- [X] T052 [P] [US5] Extend `crates/application/tests/it/{proposal_trace,theme_names,theme_failures}.rs`: `template_theme` in the span and its development header; a failure in a template of the child, in one of the parent, and in the parent's original, each with its theme; no value of a page in any
- [X] T053 [P] [US5] Write `crates/whisper/tests/it/child_theme_reports.rs`: the start report with child, parent, and versions; `theme names` and `theme render` with a pair; nothing of it in what visitors get (FR-028); every report in JSON against its schema in `docs/schemas/`

### Implementation

- [X] T054 [US5] Tell the theme of a template in `crates/application/src/themes/answer.rs`, `crates/application/src/proposals/trace.rs`, and `crates/application/src/templates/render.rs` (R8, T052)
- [X] T055 [US5] Extend `crates/whisper/src/{serve,theme_names,theme_render}.rs`, with `--parent` for `theme render` (T053)
- [X] T056 [US5] Update `docs/schemas/{serve,theme-names,theme-render,extension-report,extension-test}.schema.json`, and add those of `theme parts` and `theme take` (T053)

**Checkpoint**: all stories work.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T057 [P] Write `crates/whisper/tests/it/child_theme_docs.rs`: the guide's example, taken from its text, with footer, colours, and one category; at most 3 files are written or edited for the footer (SC-002)
- [X] T058 [P] Extend `crates/application/tests/it/theme_hostile.rs`: hostile children: paths, `parent:` with odd names, huge pairs, a manifest that changes between its first reading and its check, and a child that names a parent of a publisher that the site does not trust
- [X] T059 Write `docs/guide/child-themes.md` for owners, for authors of parents (what a new version may change), and for those who know WordPress (FR-032), with the advice of R-41 (T057)
- [X] T060 [P] Update `docs/guide/{themes,templates,extensions,default-theme,configuration,usage}.md` and `crates/whisper/starters/{rust-theme,assemblyscript-theme}/README.md` where they name themes, manifests, commands, or problem codes
- [X] T061 [P] Update `docs/changelog.md`
- [X] T062 [P] Update `docs/arc42/{05_building_block_view,06_runtime_view,08_crosscutting_concepts,10_quality_requirements,12_glossary}.md` (§6.2, §6.3, §6.9)
- [X] T063 [P] Record AD-135 to AD-137 in `docs/arc42/09_architecture_decisions.md`, and R-41 and TD-62 in `docs/arc42/11_risks_and_technical_debt.md`. Regenerate the diagrams if the model or a flow changed (`cargo make generate-diagrams`, `cargo make check-diagrams`)
- [X] T064 Read every public item that is new or changed for its documentation (XV.7), and every message for what a person can do next
- [X] T065 Check each requirement and success criterion against the table below, and correct what is missing in `specs/033-child-themes/tasks.md`
- [X] T066 Build the default theme a last time with `cargo xtask default-theme build`, put the project's key back into `crates/whisper/default-theme/publisher.pub`, and remove the throwaway signature
- [X] T067 The user signs `crates/whisper/default-theme/files.sha256` with the project's key. Afterwards `cargo xtask default-theme check` passes, and T017, T037, and the tests of the default theme run again
- [X] T068 Run steps 1 to 4 of quickstart.md. Ask the user who can do step 6 (SC-001), and record in `specs/033-child-themes/progress.md` what was done and what was not
- [X] T069 Run step 5 of quickstart.md and the benchmarks, compare with T001, and record the figures in `specs/033-child-themes/progress.md`
- [X] T070 Run the fast local checks from a clean coverage state: `cargo llvm-cov clean --workspace`, then `cargo xtask check --except timing benchmarks`

---

## Dependencies & Execution Order

- Phase 1 → Phase 2 → US1 → everything else.
- In phase 2: T007 before T009 and T010; T008 before T009; T011 needs only T006.
- **US2** needs US1. T029 for `theme add` also needs nothing of US3.
- **US3** needs US1. The commands of T036 that install need US2.
- **US4** needs US1; `theme parts` for settings (T051) needs T043.
- **US5** needs US1.
- T023 follows T022, and T024 follows T021. T020 to T025 are done one after the other, as they share files.
- T057 fails until T059. T059 needs US2 to US4.
- T066 needs T042, the only change of the default theme's package. T067 needs T066 and the user. T070 needs T067.

## Coverage of the Spec

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T003, T004, T017 | T008, T009 |
| FR-002 | T015, T018 | T021, T025 |
| FR-003 | T004, T013, T027 | T009, T020 |
| FR-004 | T005, T058 | T010 |
| FR-005 | T002, T013, T014, T017 | T007, T020 |
| FR-006 | T006 | T011 |
| FR-007 | T016, T017 | T022 |
| FR-008 | T002, T016 | T007, T023 |
| FR-009 | T003, T017 | T007, T022 |
| FR-010 | T002, T016 | T007, T023 |
| FR-011 | T002, T017, T060 | T007, T059 |
| FR-012 | T046 | T049 |
| FR-013 | T046 | T049, T050 |
| FR-014 | T045, T047 | T048, T049 |
| FR-015 | T016 | T022 |
| FR-016 | T004, T005 | T009, T010 |
| FR-017 | T034, T036 | T039, T041 |
| FR-018 | T015, T019 | T021, T022 |
| FR-019 | T002, T014, T015 | T020, T021 |
| FR-020 | T015, T018 | T021, T025 |
| FR-021 | T016 | T022 |
| FR-022 | T015, T017, T018 | T021, T022 |
| FR-023 | T013, T058 | T020 |
| FR-024 | T013 | T020 |
| FR-025 | T036 | T040 |
| FR-026 | T027, T029 | T030, T032 |
| FR-027 | T018, T028 | T031 |
| FR-028 | T052, T053 | T054, T055 |
| FR-029 | T036 | T041 |
| FR-030 | T036 | T043 |
| FR-031 | T034, T035 | T039 |
| FR-032 | T057 | T059, T060 |
| SC-001 | T068, by hand | T059 |
| SC-002 | T057 | T041, T042 |
| SC-003 | T017 | T020, T022 |
| SC-004 | T012, T014 | T020 |
| SC-005 | T019, T069 | T026 |
| SC-006 | T018 | T025, T031 |
| SC-007 | T001, T069 | T021, T026 |
| SC-008 | T029 | T030 |

## Parallel Examples

- Foundation: T002 to T006 together. US1: T012 to T019. US2: T027 to T029. US3: T033 to T037.
- US4: T045 to T047. US5: T052 and T053. Polish: T057, T058, T060 to T063.

## Implementation Strategy

1. **MVP**: phases 1 to 3: a child written by hand changes one thing.
2. **Safe and easy**: US2 and US3. **Finished**: US4 and US5.
3. Speed is measured at T026, before most is built on it.
4. Everything goes into one pull request, as the feature is finished in one commit and one CI run. T067 comes before it.
