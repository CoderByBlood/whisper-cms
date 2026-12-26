---

description: "Tasks for feature 034: Navigation menus"
---

# Tasks: Navigation Menus

**Input**: Design documents from `/specs/034-navigation-menus/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story, in their order. P1: US1 to US3; P2: US4 and US5; P3: US6.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **CI**: no job is added, no time limit raised, and nextest's configuration stays as it is.
- **Coverage**: 100 % on every platform on its own. The two deviations of plan.md, *Complexity Tracking*, are the only ones.
- **Dates** in tests, reports, and what is stored are in UTC; people see them in the site's time zone.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new crate, dependency, `dyn`, `unsafe`, or port.**
- **The signing key**: the private half of the project's key is only with the user. From T025 to T069 a throwaway key signs the default theme. Its private half is kept outside the repository, `publisher.pub` is marked with the comment `throwaway`, and `cargo xtask default-theme check` fails while it is there. T069 puts the project's `publisher.pub` back, as it is on `main`. Nothing signed with the throwaway key is committed.

---

## Phase 1: Setup

- [X] T001 Measure the benchmarks and `crates/whisper/tests/it/{serve_timing,theme_timing,default_theme_timing}.rs` in a release build on `2307ae6c`, as the base for T027 and T072. Record the figures in `specs/034-navigation-menus/progress.md`

---

## Phase 2: Foundational

**Purpose**: The rules of menus, their settings, locations in a manifest, what keeps prepared menus, and recursive loops.

### Tests

- [X] T002 [P] Write `crates/domain/tests/it/menu.rs`: the limits and forms of every type of `menu` in data-model.md; *Rules of showing*, steps 1 to 3 and 5, each rule alone; properties: what is not seen is as if it was not written, order is kept, marks change nothing else; each rule of research R4 (first page of an archive, section, query, `/` at the end, encoded letters, a base address with a path, nothing marked without a page)
- [X] T003 [P] Write `crates/application/tests/it/menu_config.rs` for contracts/configuration.md: every key, both ways of writing, every row of *Errors when it is read* with its place and help, the edge cases of an empty menu and of one menu in two locations; and extend `crates/adapter-config/tests/it/{parse,fingerprint_properties}.rs`: nested positions, and a site without menus keeps its fingerprint
- [X] T004 [P] Extend `crates/domain/tests/it/{extension_manifest,extension_project}.rs` and `crates/application/tests/it/extension_manifest.rs` for `[templates.locations]` in contracts/configuration.md: names, descriptions, the limit, host interface 0.3.11 and the help for older ranges, a plugin with locations, reading back what `Manifest::to_toml` writes, and both kinds of project
- [X] T005 [P] Extend the suite `crates/testkit/src/conformance/rendered_items.rs` for `get_or_prepare` in contracts/library-api.md: reuse while the validity holds, making again at the moment it ends, an earlier moment, an error, a panic, two calls at once. Run it for the fake and in `crates/adapter-cache/tests/it/conformance.rs`
- [X] T006 [P] Extend the suite `crates/testkit/src/conformance/template_engine.rs` for *Recursive loops* and `fields_read` in contracts/host-interface.md and contracts/library-api.md, and `crates/adapter-templates/tests/it/{language,escaping}.rs`: every refused form, `if` and `else` with `recursive`, `with` around the call, an endless recursion, hostile labels and addresses on the fifth level, HTML and XML; `menus.a`, `menus["a"]`, `menus[x]`, `x.menus.a`, and a `menus` that the template sets itself

### Implementation

- [X] T007 Implement in `crates/domain/src/menu.rs` and `crates/domain/src/menu/`, pure and total: `data-model.md` `menu::MenuName`, `menu::LocationName`, `menu::Label`, `menu::MenuAddress`, `menu::MenuTarget`, `menu::Entry.label`, `menu::Entry.target`, `menu::Entry.below`, `menu::Menu.entries`, `menu::Seen`, `menu::ShownEntry`, `Menu::shown`, and `marked` (T002)
- [X] T008 Add `data-model.md` `menu::Menus` in `crates/domain/src/menu/`, to `SiteConfiguration` in `crates/domain/src/configuration/site.rs` and to `crates/domain/src/configuration/fingerprint.rs`, and read `[menus]` and `[menu_locations]` in `crates/application/src/configuration/menus.rs`, with `schema.rs` and `problem.rs` beside it (T003)
- [X] T009 Implement `data-model.md` `theme::Locations` without `over` in `crates/domain/src/theme/locations.rs`, put it into `crates/domain/src/extension/templates.rs`, raise the host interface to 0.3.11 in `crates/domain/src/extension/version.rs`, and read it in `crates/application/src/extensions/manifest.rs` (T004)
- [X] T010 Define `data-model.md` `menus::PreparedMenus` and `menus::KeptMenus` in `crates/application/src/menus.rs`, add `get_or_prepare` to `RenderedItems` in `crates/application/src/serving/ports.rs`, to the fake in `crates/testkit/src/fakes/rendered_items.rs`, and to `crates/adapter-cache/src/lib.rs` (R3, T005)
- [X] T011 Permit recursive loops in `crates/adapter-templates/src/{parse,analyse,rewrite}.rs`, and tell which fields are read in `crates/adapter-templates/src/lib.rs`, `crates/application/src/templates/port.rs`, and the fake in `crates/testkit/src/fakes/templates.rs` (R6, R7, T006)

**Checkpoint**: menus can be read and checked, and a template can show a tree.

---

## Phase 3: User Story 1 - Give the site a menu (Priority: P1)

**Goal**: Assigned menus are on every page of the default theme, always with the right title and address.

**Independent Test**: A site with the default theme and one entry of each kind of target; every page kind is opened.

### Tests

- [X] T012 [P] [US1] Write `crates/testkit/src/plain_menus.rs`, a plain reading of the rules, with random menus, content, and moments, and its own tests in `crates/testkit/tests/it/`
- [X] T013 [P] [US1] Write `crates/application/tests/it/menu_prepare.rs`: each row of the table in R2, default labels, posts listing with and without a posts page, a term without items, a type; validity from the targets, also from the front page and the posts page; only assigned menus are prepared; a damaged index; the span `whisper.menus.prepare`
- [X] T014 [P] [US1] Write `crates/application/tests/it/menu_page.rs`: what templates get by contracts/host-interface.md, marks for each page kind (FR-013), entries that do not change are shared, nothing is read from the index while what is kept holds, no `menus` in feeds, none for a theme without locations, and a value `menus` of the theme's code goes first
- [X] T015 [P] [US1] Write `crates/application/tests/it/random_menus.rs` with few menus, and `crates/application/tests/it/random_menus_timing.rs` with 10,000 (SC-004), against T012
- [X] T016 [P] [US1] Write `crates/whisper/tests/it/menu_pages.rs`: a menu with each target on every page kind of the default theme; two menus at two places, and one at both; the same target twice; labels with HTML and from right to left; a base address with a path; the front page and the posts page, also when they had other addresses before; an address on the site that a redirect leads away from is shown as written (FR-012)
- [X] T017 [P] [US1] Write `crates/whisper/tests/it/menu_changes.rs`: after a change of slug, parent, title, date, and permalinks every entry gives 200 at once, and `site.toml` is the same (SC-002)
- [X] T018 [P] [US1] Write `crates/whisper/tests/it/menu_reach.rs`: 25 pages at the top and more below, all in menus or listings, are reached from the front page by links alone (SC-005)
- [X] T019 [P] [US1] Write `crates/whisper/tests/it/menus_timing.rs` for SC-007, and the benchmark `serving/menus` in `crates/whisper/tests/benchmarks/serving.rs`

### Implementation

- [X] T020 [US1] Implement `prepare` in `crates/application/src/menus/prepare.rs`, only through `Visitors` in `crates/application/src/visibility.rs` (R2, R3, T013, T015)
- [X] T021 [US1] Implement `for_page` with `data-model.md` `menus::PageMenus` in `crates/application/src/menus/page.rs`, without step 4 of *Rules of showing* (R3, R4, T014)
- [X] T022 [US1] Give templates `menus` in `crates/domain/src/theme/answer.rs` and `crates/application/src/themes/{answer,active}.rs`, with the address of the page and the request's query (R5, T014)
- [X] T023 [US1] Declare `primary` and `footer` in both starters' manifests (`crates/whisper/starters/{rust-theme,assemblyscript-theme}/`), and write the partials `menu` and `footer-menu` in `crates/whisper/starters/theme/templates/parts/`, their words in `words.html`, their place in `layout.html`, and their style in `crates/whisper/starters/theme/assets/site.css`, for one level (R12, T016)
- [X] T024 [US1] Let `whisper serve` and `theme render` give menus in `crates/whisper/src/{serve,theme_render}.rs` (T016, T017)
- [X] T025 [US1] Raise the default theme to 0.1.1, run `cargo xtask default-theme build`, and sign with the throwaway key (T016, T018)
- [X] T026 [US1] Add a menu as a comment to the file that `whisper init` writes, in `crates/application/src/configuration/init.rs`, and to its text in `docs/guide/configuration.md`, after extending `crates/application/tests/it/init.rs`
- [X] T027 [US1] Run T019 and the benchmarks before more is built on it, and compare with T001 (SC-007, SC-008). Make the code faster if a target is missed. Record the figures in `specs/034-navigation-menus/progress.md`

**Checkpoint**: a site has a menu that follows its content.

---

## Phase 4: User Story 2 - Menus never lead astray (Priority: P1)

**Goal**: Hidden and missing targets leave no trace for visitors, and the owner learns of them.

**Independent Test**: A menu with published, draft, private, scheduled, and missing targets, compared before and after each change.

### Tests

- [X] T028 [P] [US2] Write `crates/whisper/tests/it/menu_hidden.rs`: for each way to be hidden and for a missing target, every page kind has the same bytes as without the entry (SC-003), with visible entries below it, for the theme and the built-in pages; a scheduled page just before and at its moment, without a restart; content that the server takes over
- [X] T029 [P] [US2] Write `crates/application/tests/it/menu_review.rs`: every row of *Errors of `whisper validate` only* and of *Notices* in contracts/configuration.md, with place, help, and closest name; for a site without a theme too
- [X] T030 [P] [US2] Write `crates/whisper/tests/it/menu_validate.rs`: the same in words and in JSON; a server with a missing item and one with a missing term start and index, and warn once for each commit with the place (FR-031)
- [X] T031 [P] [US2] Write `crates/whisper/tests/it/menu_command.rs` for every row and reason of contracts/whisper-cli.md, at different moments, in words and in JSON against its schema

### Implementation

- [X] T032 [US2] Implement `review_menus` with `data-model.md` `menus::MenuReview` in `crates/application/src/menus/review.rs`, with the codes in `crates/application/src/configuration/problem.rs` and `crates/application/src/extensions/review.rs`, apart from `check_content` (R11, T029)
- [X] T033 [US2] Report it in `crates/whisper/src/validate.rs`, and warn when a commit is taken over in `crates/application/src/serving/start.rs` and where the server does so in `crates/whisper/src/serve.rs` (T030)
- [X] T034 [US2] Find what is left out, `data-model.md` `menus::LeftOut`, in `crates/application/src/menus/left_out.rs`, and write `whisper menu show` in `crates/whisper/src/menu.rs` and `crates/whisper/src/cli.rs`, with `docs/schemas/menu-show.schema.json` (R13, T031)
- [X] T035 [US2] Correct whatever T028 finds in `crates/application/src/menus/`

**Checkpoint**: no page tells of what is hidden, and nobody has to guess why an entry is missing.

---

## Phase 5: User Story 3 - Entries below entries (Priority: P1)

**Goal**: Groups that everybody can use, on every screen.

**Independent Test**: A menu of three levels at two widths, by mouse and keyboard, with scripts and without.

### Tests

- [X] T036 [P] [US3] Write `crates/whisper/tests/it/menu_levels.rs`: five levels in the default theme and in both starters; each entry's link is there once; a heading is no link; the groups above the current entry are marked; a heading with only hidden entries is not there
- [X] T037 [P] [US3] Extend `crates/whisper/tests/it/accessibility.rs`: every page kind with menus of three levels, closed and open, light and dark, at 320 and 1,280 pixels, by keyboard, and without scripts (SC-006), in the present run of the browser

### Implementation

- [X] T038 [US3] Show groups with a recursive loop and `<details>` in `crates/whisper/starters/theme/templates/parts/{menu,footer-menu,words}.html` and `crates/whisper/starters/theme/assets/site.css`, and build and sign again with the throwaway key (R12, T036, T037)
- [X] T039 [US3] Extend the tests of both starters in `crates/whisper/starters/theme/tests/` with a menu of two levels, and `crates/whisper/tests/it/theme_starter.rs` where it lists the starters' files

**Checkpoint**: larger sites can group their pages.

---

## Phase 6: User Story 4 - A theme says where menus go (Priority: P2)

**Goal**: Locations are visible to owners, inherited by children, and usable from code.

**Independent Test**: A theme with two locations and a site with three menus; change the theme and change back.

### Tests

- [X] T040 [P] [US4] Extend `crates/domain/tests/it/theme_inheritance.rs` and `crates/application/tests/it/{child_theme,child_theme_shown}.rs` for `Locations::over`: added, described anew, none taken away, too many together (FR-020)
- [X] T041 [P] [US4] Extend `crates/application/tests/it/{theme_check,child_theme}.rs` for `undeclared-location` with its place, in a theme, in a child, and in a parent whose child adds the location; an old theme with its own value `menus` stays valid
- [X] T042 [P] [US4] Extend `crates/domain/tests/it/{theme_lookup,theme_answer}.rs` and `crates/application/tests/it/{theme_lookups,theme_facts}.rs` for *The theme's code* in contracts/host-interface.md: the request with and without locations, the lookup, its right, its count, and a location that is not declared
- [X] T043 [P] [US4] Extend `crates/whisper/tests/it/{theme_sdk,sdk_parity}.rs`, the fixtures in `crates/whisper/tests/fixtures/sdk/`, and `crates/sdk-test/tests/` for the first two rows of contracts/sdk.md
- [X] T044 [P] [US4] Write `crates/whisper/tests/it/menu_locations.rs`: locations in the reports of `extension validate`, `install`, `theme add`, and the start, in words and in JSON; changing the theme and back alters no file (SC-009); a theme without locations has the bytes of before (FR-022); a child of the default theme with one partial of its own for each menu (FR-026)

### Implementation

- [X] T045 [US4] Implement `over` of `data-model.md` `theme::Locations` in `crates/domain/src/theme/locations.rs`, and use it in `crates/application/src/themes/inherit.rs` (T040)
- [X] T046 [US4] Report `undeclared-location` in `crates/application/src/extensions/{templates,review}.rs` and `crates/application/src/themes/inherit.rs` (R7, T041)
- [X] T047 [US4] Add the request's `menus` in `crates/domain/src/theme/request.rs` and `data-model.md` `theme::Lookup` `Menu` in `crates/domain/src/theme/lookup.rs`, answered in `crates/application/src/themes/{answer,lookup}.rs` (R8, T042)
- [X] T048 [US4] Extend the SDKs in `crates/sdk/src/theme/`, `crates/sdk-test/src/`, and `sdk/assemblyscript/assembly/theme.ts` (T043)
- [X] T049 [US4] List locations in `crates/whisper/src/extension/{report,validate,install}.rs`, `crates/whisper/src/{theme_add,serve}.rs`, and `docs/schemas/{extension-report,theme-add,serve}.schema.json` (T044)

**Checkpoint**: any theme can have places for menus.

---

## Phase 7: User Story 5 - A site without menus (Priority: P2)

**Goal**: Nothing gets worse without a menu, and a failing theme keeps the way around.

**Independent Test**: Every page kind without menus, before and after this feature, with the default theme and on the built-in pages.

### Tests

- [X] T050 [P] [US5] Extend `crates/application/tests/it/theme_built_in.rs` and `crates/whisper/tests/it/theme_built_in.rs` for contracts/http.md: without an assignment the present bytes; with one, a nested list with marks, without a theme, while one fails, with a theme without `primary`, and with everything hidden; every target is reached (SC-011); feeds as before
- [X] T051 [P] [US5] Write `crates/whisper/tests/it/menu_none.rs`: the default theme without menus has no navigation in the header and the present footer (FR-024, FR-025); a menu for the footer takes the links' place, also one that shows nothing; the pages at the top are then not looked up; no empty heading or list anywhere
- [X] T052 [P] [US5] Extend the check of built-in pages in `crates/whisper/tests/it/accessibility.rs` with a menu of three levels

### Implementation

- [X] T053 [US5] Give built-in pages `menu` in `crates/application/src/themes/{built_in,answer}.rs`, and show it in `crates/whisper/pages/layout.html` (R10, T050, T052)
- [X] T054 [US5] Finish the footer in `crates/whisper/starters/theme/templates/parts/footer.html`, and spare the lookup in `crates/whisper/starters/rust-theme/src/lib.rs` and `crates/whisper/starters/assemblyscript-theme/assembly/index.ts`; build and sign again with the throwaway key (R8, R12, T051)

**Checkpoint**: every existing site is as good as before.

---

## Phase 8: User Story 6 - A plugin adds an entry (Priority: P3)

**Goal**: Plugins add, the theme decides, and nothing of the owner's changes.

**Independent Test**: A plugin with an entry for the start and one for the end, with a theme that accepts, one that refuses, and with the plugin failing.

### Tests

- [X] T055 [P] [US6] Extend `crates/domain/tests/it/{proposal_kinds,proposal_rules}.rs`: every row of *Refusal* in contracts/host-interface.md, reading back what `to_json` writes, `accepts.menus` for a theme and a child, and hostile input: depth, size, wrong kinds
- [X] T056 [P] [US6] Extend `crates/application/tests/it/{proposal_apply,proposal_events,proposal_trace,feed_proposals}.rs`: every row of *Decision*, 20 entries over two handlers of a plugin, order of plugins, the page and the report agree, a dry run, too late in `response.answering`, a failing plugin
- [X] T057 [P] [US6] Write `crates/whisper/tests/it/menu_plugins.rs`: every combination of two plugins that propose, are refused, or fail, each entry of the owner once and in order (SC-010); conditions; a location without a menu; the default theme's footer with only a plugin's entry; built-in pages; the development header; the metric of proposals
- [X] T058 [P] [US6] Extend `crates/whisper/tests/it/{proposals_sdk,sdk_parity,proposals_trial}.rs`, the fixtures in `crates/whisper/tests/fixtures/sdk/`, and `crates/adapter-config/tests/it/test_file.rs` for proposing in both SDKs and expecting it in test files (contracts/sdk.md)

### Implementation

- [X] T059 [US6] Implement `data-model.md` `proposal::MenuProposal.location`, `proposal::MenuProposal.at`, `proposal::MenuProposal.entry`, and `proposal::MenuProposal.condition` in `crates/domain/src/proposal/menu.rs`, `data-model.md` `proposal::ProposalKind` `Menu` in `crates/domain/src/proposal/kind.rs`, `data-model.md` `proposal::AcceptanceRule` `Menus` in `crates/domain/src/proposal/rules.rs`, and the texts of `too-many` and `too-late` in `crates/domain/src/proposal/refusal.rs` (T055)
- [X] T060 [US6] Implement `decide_entries` in `crates/application/src/proposals/menus.rs`, count over the handlers of a plugin in `crates/application/src/proposals/collect.rs`, and use both in `crates/application/src/proposals/{apply,trace}.rs` and `crates/application/src/extensions/{events,trial}.rs` (R9, T056)
- [X] T061 [US6] Take proposed entries to the page: `Answers::answer` in `crates/application/src/serving/{ports,answer}.rs`, the fake in `crates/testkit/src/fakes/answers.rs`, `crates/adapter-http/src/respond.rs` with `crates/adapter-http/tests/it/`, and step 4 of *Rules of showing* in `crates/application/src/menus/page.rs` (T056, T057)
- [X] T062 [US6] Read `accepts.menus` in `crates/application/src/extensions/manifest.rs`, and extend the SDKs in `crates/sdk/src/proposal.rs` and `sdk/assemblyscript/assembly/propose.ts`, and `docs/schemas/extension-test.schema.json` (T058)

**Checkpoint**: all stories work.

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T063 [P] Write `crates/whisper/tests/it/menus_docs.rs`: the guide's example, taken from its text, with five entries, two of them below another
- [X] T064 Write `docs/guide/menus.md` for owners, for authors of themes (locations, recursive loops, what `applied` means), and for those who know WordPress (FR-033) (T063)
- [X] T065 [P] Update `docs/guide/{configuration,themes,child-themes,default-theme,templates,extensions,usage}.md` and the starters' `README.md`, with every new code, command, proposal, and version, and `docs/changelog.md`, with the note for children that copied `parts/words`
- [X] T066 [P] Update `docs/arc42/{05_building_block_view,06_runtime_view,08_crosscutting_concepts,10_quality_requirements,12_glossary}.md`, record AD-138 to AD-140 in `docs/arc42/09_architecture_decisions.md`, and R-42, TD-63, and the end of TD-61 in `docs/arc42/11_risks_and_technical_debt.md`. Regenerate the diagrams if the model or a flow changed
- [X] T067 Read every public item that is new or changed for its documentation (XV.7), and every message for what a person can do next, in `crates/{domain,application,whisper}/src/`
- [X] T068 Check each requirement and success criterion against the table below, and correct what is missing in `specs/034-navigation-menus/tasks.md`
- [X] T069 Build the default theme a last time with `cargo xtask default-theme build`, put the project's key back into `crates/whisper/default-theme/publisher.pub`, and remove the throwaway signature
- [X] T070 The user signs `crates/whisper/default-theme/files.sha256` with the project's key. Afterwards `cargo xtask default-theme check` passes, and the tests of the default theme run again
- [X] T071 Run steps 1 to 5 of quickstart.md. Ask the user who can do step 7 (SC-001), and record in `specs/034-navigation-menus/progress.md` what was done and what was not
- [X] T072 Run step 6 of quickstart.md and the benchmarks, compare with T001, and record the figures in `specs/034-navigation-menus/progress.md`
- [X] T073 Run the fast local checks from a clean coverage state: `cargo llvm-cov clean --workspace`, then `cargo xtask check --except timing benchmarks`

---

## Dependencies & Execution Order

- Phase 1 → Phase 2 → US1 → everything else.
- In phase 2: T007 before T008, T009, and T010; T011 needs only T006.
- **US2** needs US1. The part of T028 for built-in pages passes with T053.
- **US3** needs US1. **US4** needs US1; the child in T044 needs T045.
- **US5** needs US1; T053 needs T011, T054 needs T047 and T048. The footer with only a plugin's entry is tested in T057.
- **US6** needs US1 and US5 (the footer).
- T038 and T054 change the default theme like T023; they are done one after the other.
- T063 fails until T064. T069 needs T023, T038, and T054. T070 needs T069 and the user. T073 needs T070.

## Coverage of the Spec

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T002, T003 | T007, T008 |
| FR-002 | T003, T013, T016 | T007, T020 |
| FR-003 | T003, T017 | T007, T020 |
| FR-004 | T002, T003, T013 | T007, T020 |
| FR-005 | T002, T003 | T007, T008 |
| FR-006 | T002, T003, T036 | T007, T008 |
| FR-007 | T002, T003 | T007 |
| FR-008 | T002, T003 | T007, T008 |
| FR-009 | T002, T028 | T007, T020 |
| FR-010 | T005, T013, T028 | T010, T020 |
| FR-011 | T002, T036 | T007 |
| FR-012 | T013, T016 | T020 |
| FR-013 | T002, T014 | T007, T021 |
| FR-014 | T013, T015 | T020 |
| FR-015 | T004, T044 | T009, T049 |
| FR-016 | T003, T016, T044 | T008 |
| FR-017 | T006, T014, T036 | T011, T022 |
| FR-018 | T006, T016 | T007, T011 |
| FR-019 | T006, T041 | T011, T046 |
| FR-020 | T040 | T045 |
| FR-021 | T042, T043 | T047, T048 |
| FR-022 | T014, T041, T044 | T022, T046 |
| FR-023 | T016, T036, T037 | T023, T038 |
| FR-024 | T051 | T023 |
| FR-025 | T051, T057 | T054 |
| FR-026 | T039, T044 | T023, T038 |
| FR-027 | T050, T052 | T053 |
| FR-028 | T055, T056, T057 | T059, T061, T062 |
| FR-029 | T003, T029, T030 | T008, T032, T033 |
| FR-030 | T029, T030 | T032, T033 |
| FR-031 | T030 | T033 |
| FR-032 | T031 | T034 |
| FR-033 | T063 | T064, T065 |
| FR-034 | T056, T057 | T060, T061 |
| FR-035 | T055, T056 | T059, T062 |
| FR-036 | T055, T056 | T059, T060 |
| FR-037 | T056, T057 | T060, T061 |
| FR-038 | T056, T057, T058 | T060, T061, T062 |
| SC-001 | T071, by hand | T064 |
| SC-002 | T017 | T020 |
| SC-003 | T028 | T020, T035 |
| SC-004 | T012, T015 | T020, T021 |
| SC-005 | T018 | T023 |
| SC-006 | T037, T052 | T038, T053 |
| SC-007 | T019, T072 | T027 |
| SC-008 | T001, T072 | T027 |
| SC-009 | T044 | T008 |
| SC-010 | T057 | T060, T061 |
| SC-011 | T050 | T053 |

## Parallel Examples

- Foundation: T002 to T006 together. US1: T012 to T019. US2: T028 to T031. US3: T036 and T037.
- US4: T040 to T044. US5: T050 to T052. US6: T055 to T058. Polish: T063, T065, T066.

## Implementation Strategy

1. **MVP**: phases 1 to 3: a site with the default theme has a flat menu.
2. **Safe and complete for owners**: US2 and US3. **For themes and old sites**: US4 and US5. **Finished**: US6.
3. Speed is measured at T027, before most is built on it.
4. Everything goes into one pull request, as the feature is finished in one commit and one CI run. T070 comes before it.
