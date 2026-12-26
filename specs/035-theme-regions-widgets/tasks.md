---

description: "Tasks for feature 035: Theme regions and widgets"
---

# Tasks: Theme Regions and Widgets

**Input**: Design documents from `/specs/035-theme-regions-widgets/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story, in their order. P1: US1 to US3; P2: US4 to US6.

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
- **The signing key**: the private half of the project's key is only with the user. From T021 to T064 a throwaway key signs the default theme. Its private half is kept outside the repository, `publisher.pub` is marked with the comment `throwaway`, and `cargo xtask default-theme check` fails while it is there. T064 puts the project's `publisher.pub` back, as it is on `main`. Nothing signed with the throwaway key is committed.

---

## Phase 1: Setup

- [X] T001 Measure the serving benchmarks and `crates/whisper/tests/it/{serve_timing,default_theme_timing,menus_timing}.rs` in a release build on `39428e53`, as the base for T024 and T067. Record the figures in `specs/035-theme-regions-widgets/progress.md`

---

## Phase 2: Foundational

**Purpose**: The rules of widgets, their settings, regions in a manifest, and what keeps prepared widgets.

### Tests

- [X] T002 [P] Write `crates/domain/tests/it/widget.rs`: the limits and forms of every type of `widget` in data-model.md; `sizes` with one tag, equal counts, and properties (order kept, 1 and 5 reached when counts differ); `Shown::plain` for each kind of the core by R4: hostile text in every place, no `id`, `class`, or landmark, the current link, marked words, nested terms, texts from right to left; and `crates/domain/tests/it/html_identifiers.rs` for `has_identifiers` in contracts/library-api.md: in an element, in a text, in a value, and in hostile HTML
- [X] T003 [P] Write `crates/application/tests/it/region_config.rs` for contracts/configuration.md: every key and default, both ways of writing, every row of *Errors when it is read* with its place and help, `title = ""`; and extend `crates/adapter-config/tests/it/{parse,fingerprint_properties}.rs`: nested positions, and a site without regions keeps its fingerprint
- [X] T004 [P] Extend `crates/domain/tests/it/{extension_manifest,extension_project}.rs` and `crates/application/tests/it/extension_manifest.rs` for `[templates.regions]` in contracts/configuration.md: names, descriptions, the limit, host interface 0.3.12 and the help for older ranges, a plugin with regions, reading back what `Manifest::to_toml` writes, and both kinds of project
- [X] T005 [P] Change the suite `crates/testkit/src/conformance/rendered_items.rs` for `get_or_prepare` in contracts/library-api.md, so that it keeps menus and regions together, with every case that it has now. Run it for the fake and in `crates/adapter-cache/tests/it/conformance.rs`

### Implementation

- [X] T006 Implement in `crates/domain/src/widget.rs` and `crates/domain/src/widget/`, pure and total: `data-model.md` `widget::Title`, `widget::WidgetName`, `widget::PluginWidget`, `widget::Heading`, `widget::Kind`, `widget::Widget`, and `widget::Shown` with `sizes` and `plain`, which makes `CleanedHtml` in `crates/domain/src/template/value.rs`; and `has_identifiers` in `crates/domain/src/html/identifiers.rs` (R4, R7, T002)
- [X] T007 Add `data-model.md` `widget::Regions` in `crates/domain/src/widget/`, to `SiteConfiguration` in `crates/domain/src/configuration/site.rs` and to `crates/domain/src/configuration/fingerprint.rs`, and read `[regions]` in `crates/application/src/configuration/regions.rs`, with `schema.rs` and `problem.rs` beside it, by `data-model.md` `widget::Kind` (R1, T003)
- [X] T008 Add `data-model.md` `extension::Templates.regions` in `crates/domain/src/extension/templates.rs`, raise the host interface to 0.3.12 in `crates/domain/src/extension/version.rs`, and read it in `crates/application/src/extensions/{manifest,offered}.rs` (R2, T004)
- [X] T009 Define `data-model.md` `regions::PreparedRegions` in `crates/application/src/regions.rs` and `serving::Prepared` in `crates/application/src/serving/ports.rs`, and let `RenderedItems::get_or_prepare` keep the latter, in the port, the fake `crates/testkit/src/fakes/rendered_items.rs`, `crates/adapter-cache/src/lib.rs`, and `crates/application/src/serving/view.rs` (R6, T005)

**Checkpoint**: widgets can be read and checked, and written in their plain form.

---

## Phase 3: User Story 1 - Fill the sidebar (Priority: P1)

**Goal**: Placed widgets of the core are on the pages of the default theme, in the owner's order.

**Independent Test**: A site with the default theme and one widget of each kind; every page kind is opened.

### Tests

- [X] T010 [P] [US1] Write `crates/testkit/src/plain_regions.rs`, a plain reading of the rules, with random widgets, content, and moments, and its own tests in `crates/testkit/tests/it/plain_regions.rs`
- [X] T011 [P] [US1] Write `crates/application/tests/it/region_prepare.rs`: each row of the table in R5 with each setting; usual titles, also of other types and taxonomies, and `title_language` on a site in another language; a taxonomy for two types; posts at the first and last instant of a month in the site's time zone; a gap of years; more than 500 terms; a site without a search; HTML that is unclosed; validity; only what is placed is prepared; a damaged index; the span `whisper.regions.prepare`
- [X] T012 [P] [US1] Write `crates/application/tests/it/region_page.rs`: what templates get by contracts/host-interface.md, marks on an item, an archive, and its second page, widgets that do not change are shared, nothing is read from the index while what is kept holds, no `regions` in feeds, none for a theme without regions, a value `regions` of the theme's code goes first
- [X] T013 [P] [US1] Write `crates/application/tests/it/random_regions.rs` with few sites, and `crates/application/tests/it/random_regions_timing.rs` with 10,000 (SC-003), against T010
- [X] T014 [P] [US1] Write `crates/whisper/tests/it/region_pages.rs`: one widget of each kind on every page kind of the default theme, none on a landing page; the same kind twice; no title; titles with HTML and from right to left; a base address with a path; every link of every widget gives 200 without a redirect (SC-004); each number is that of the items in the archive
- [X] T015 [P] [US1] Extend `crates/whisper/tests/it/accessibility.rs`: every page kind with one widget of each kind, light and dark, at 320 and 1,280 pixels, by keyboard, and without scripts (SC-005), in the present run of the browser
- [X] T016 [P] [US1] Write `crates/whisper/tests/it/regions_timing.rs` for SC-006, and the benchmark `serving/regions` in `crates/whisper/tests/benchmarks/serving.rs`

### Implementation

- [X] T017 [US1] Implement `prepare` in `crates/application/src/regions/prepare.rs`, only through `Visitors` in `crates/application/src/visibility.rs`; for `menu` with the present rules in `crates/application/src/menus/prepare.rs`; for `html` with `InsertionMarkup::snippet` and `has_identifiers` (R5, R7, T011, T013)
- [X] T018 [US1] Implement `for_page` with `data-model.md` `regions::PageRegions` in `crates/application/src/regions/page.rs`, step 4 of *Rules of showing* (R6, T012)
- [X] T019 [US1] Give templates `regions` in `crates/domain/src/theme/answer.rs` and `crates/application/src/themes/{answer,active}.rs` (R3, T012)
- [X] T020 [US1] Declare `sidebar` in both starters' manifests (`crates/whisper/starters/{rust-theme,assemblyscript-theme}/`), and write `parts/sidebar`, `parts/widget`, and a partial for each kind in `crates/whisper/starters/theme/templates/parts/widgets/`, their words in `words.html`, the block `sidebar` in `layout.html`, empty in `landing.html`, and their style in `crates/whisper/starters/theme/assets/site.css` (R10, T014, T015)
- [X] T021 [US1] Raise the default theme to 0.1.2 in `crates/xtask/src/default_theme.rs`, run `cargo xtask default-theme build`, and sign with the throwaway key (T014, T015)
- [X] T022 [US1] Let `whisper serve` and `theme render` give regions in `crates/whisper/src/{serve,theme_render}.rs`, after extending `crates/whisper/tests/it/theme_render.rs` (T014)
- [X] T023 [US1] Add a region as a comment to the file that `whisper init` writes, in `crates/application/src/configuration/init.rs`, and to its text in `docs/guide/configuration.md`, after extending `crates/application/tests/it/init.rs`
- [X] T024 [US1] Run T016 and the serving benchmarks before more is built on it, and compare with T001 (SC-006, SC-007). Make the code faster if a target is missed. Record the figures in `specs/035-theme-regions-widgets/progress.md`

**Checkpoint**: a site has a sidebar that follows its content.

---

## Phase 4: User Story 2 - Widgets show only what visitors may see (Priority: P1)

**Goal**: Hidden items leave no trace in any widget.

**Independent Test**: A site with published, draft, private, and scheduled items, compared with one that never had the hidden ones.

### Tests

- [X] T025 [P] [US2] Write `crates/whisper/tests/it/region_hidden.rs`: for each way to be hidden, every widget and every page kind has the same bytes as without the item (SC-002), also when only it has the category, tag, month, or year; a scheduled post just before and at its moment, without a restart; a new post that the server takes over; a widget and a region with nothing to show

### Implementation

- [X] T026 [US2] Correct whatever T025 finds in `crates/application/src/regions/`

**Checkpoint**: no page tells of what is hidden.

---

## Phase 5: User Story 3 - A site without widgets (Priority: P1)

**Goal**: Nothing gets worse without a widget.

**Independent Test**: Every page kind without widgets, before and after this feature.

### Tests

- [X] T027 [P] [US3] Write `crates/whisper/tests/it/region_none.rs`: the default theme without widgets, and with only widgets that have nothing to show, has no `aside`, and for every page kind the `<body>` of before (FR-026), as files made with `39428e53` in `crates/whisper/tests/fixtures/region-none/`; a theme made before has the same bytes (FR-024)
- [X] T028 [P] [US3] Extend `crates/application/tests/it/theme_built_in.rs` and `crates/whisper/tests/it/theme_built_in.rs`: with placed widgets the built-in pages and feeds have the bytes of a site without (FR-028), without a theme and while one fails

### Implementation

- [X] T029 [US3] Correct whatever T027 and T028 find in `crates/application/src/themes/answer.rs` and `crates/whisper/starters/theme/`; build and sign again with the throwaway key if a file of the theme changed

**Checkpoint**: every existing site is as good as before.

---

## Phase 6: User Story 4 - A theme says where widgets go (Priority: P2)

**Goal**: Regions are visible to owners, inherited by children, and shown in a theme's own way.

**Independent Test**: A theme with two regions and its own form for one kind; change the theme and change back.

### Tests

- [X] T030 [P] [US4] Extend `crates/domain/tests/it/theme_inheritance.rs` and `crates/application/tests/it/{child_theme,child_theme_shown}.rs` for regions: added, described anew, none taken away, too many together (FR-023)
- [X] T031 [P] [US4] Extend `crates/application/tests/it/{theme_check,child_theme}.rs` for `undeclared-region` with its place, in a theme, in a child, and in a parent whose child adds the region; an old theme with its own value `regions` stays valid
- [X] T032 [P] [US4] Write `crates/whisper/tests/it/region_themes.rs`: regions in the reports of `extension validate`, `install`, `theme add`, and the start, in words and in JSON; a theme with only the four lines of contracts/host-interface.md shows every kind; changing the theme and back alters no file, and the widgets are there again (SC-008); a child of the default theme with one partial of its own for one kind (FR-027)
- [X] T033 [P] [US4] Extend the tests of both starters in `crates/whisper/starters/theme/tests/` with a widget of each kind, and `crates/whisper/tests/it/theme_starter.rs` where it lists the starters' files

### Implementation

- [X] T034 [US4] Inherit regions in `crates/application/src/themes/inherit.rs`, by `data-model.md` `extension::Templates.regions` (R2, T030)
- [X] T035 [US4] Report `undeclared-region` in `crates/application/src/extensions/{templates,review}.rs` and `crates/application/src/themes/inherit.rs` (T031)
- [X] T036 [US4] List regions in `crates/whisper/src/extension/{locations,report,validate,install}.rs`, `crates/whisper/src/{theme_add,serve}.rs`, and `docs/schemas/{extension-report,theme-add,serve}.schema.json` (T032)

**Checkpoint**: any theme can have places for widgets.

---

## Phase 7: User Story 5 - A widget of a plugin (Priority: P2)

**Goal**: Plugins offer and give, the owner places, the theme decides.

**Independent Test**: A plugin with a widget, with a theme that accepts, one that refuses, and with the plugin failing, missing, or without the right.

### Tests

- [X] T037 [P] [US5] Extend `crates/domain/tests/it/{extension_manifest,extension_project}.rs` and `crates/application/tests/it/extension_manifest.rs` for *`extension.toml` of a plugin* in contracts/configuration.md: names, descriptions, the limit, the missing capability, a theme with widgets, host interface 0.3.12, both kinds of project, and `accepts.widgets`
- [X] T038 [P] [US5] Write `crates/domain/tests/it/proposal_widgets.rs` and extend `crates/domain/tests/it/proposal_rules.rs`: every row of *Refusal* in contracts/host-interface.md, reading back what `to_json` writes, `accepts.widgets` for a theme and a child, and hostile input: depth, size, wrong kinds
- [X] T039 [P] [US5] Extend `crates/application/tests/it/{proposal_apply,proposal_events,proposal_trace,feed_proposals}.rs`: every row of *Decision*, the same widget from two handlers, the same HTML with an `id` first at `body-end` and then in a widget, and the other way round, the limits with other insertions, the page and the report agree, a dry run, too late in `response.answering`, a failing plugin
- [X] T040 [P] [US5] Write `crates/whisper/tests/it/region_plugins.rs`: every combination of two plugins that give, are refused, fail, are missing, or lack the right, each core widget once and in order (SC-009); a widget placed twice, and one that is not placed; the owner's title and the plugin's; empty HTML; an addition to `[html]` of the site; conditions; built-in pages; the development header; the metric of proposals; widgets in the reports of `extension validate`, `install`, and the start
- [X] T041 [P] [US5] Extend `crates/whisper/tests/it/{proposals_sdk,sdk_parity,proposals_trial}.rs`, `crates/sdk/tests/it/proposal.rs`, the fixtures `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/proposals/`, and `crates/adapter-config/tests/it/test_file.rs` for contracts/sdk.md: giving in both SDKs, and expecting it in test files

### Implementation

- [X] T042 [US5] Add `data-model.md` `extension::Manifest.widgets` in `crates/domain/src/extension/{manifest,project}.rs`, and read it in `crates/application/src/extensions/{manifest,offered}.rs` (R8, T037)
- [X] T043 [US5] Implement `data-model.md` `proposal::WidgetProposal.name`, `proposal::WidgetProposal.title`, `proposal::WidgetProposal.html`, and `proposal::WidgetProposal.condition` in `crates/domain/src/proposal/widget.rs`, its kind in `crates/domain/src/proposal/kind.rs`, `data-model.md` `proposal::AcceptanceRule` `Widgets` in `crates/domain/src/proposal/rules.rs`, and the texts of `too-late`, `too-large`, and `markup` in `crates/domain/src/proposal/refusal.rs` (T038)
- [X] T044 [US5] Implement `decide_widgets` in `crates/application/src/proposals/widgets.rs`, give `Proposing` in `crates/application/src/proposals.rs` the theme's regions and what the site has placed, take only declared names and HTML without `id`, and count the HTML, in `crates/application/src/proposals/collect.rs`, and use both in `crates/application/src/proposals/{apply,trace}.rs` and `crates/application/src/extensions/{events,trial}.rs` (R8, T039)
- [X] T045 [US5] Take widgets to the page: `BeforePage` and `Answers::answer` in `crates/application/src/serving/{ports,answer}.rs`, the fake in `crates/testkit/src/fakes/answers.rs`, `crates/adapter-http/src/respond.rs` with `crates/adapter-http/tests/it/`, and step 3 of *Rules of showing* in `crates/application/src/regions/page.rs` (T039, T040)
- [X] T046 [US5] Extend the SDKs in `crates/sdk/src/proposal.rs`, `crates/sdk/src/widget.rs`, `crates/sdk-test/src/`, and `sdk/assemblyscript/assembly/{propose,index}.ts`, and `docs/schemas/extension-test.schema.json` (T041)
- [X] T047 [US5] List widgets of plugins in `crates/whisper/src/extension/{report,validate,install}.rs`, `crates/whisper/src/serve.rs`, and `docs/schemas/{extension-report,serve}.schema.json` (T040)

**Checkpoint**: plugins can offer widgets, and owners place them.

---

## Phase 8: User Story 6 - See what is wrong, and why something is missing (Priority: P2)

**Goal**: No widget is missing without a reason that the owner can find.

**Independent Test**: A configuration with one mistake of each sort, checked, served, and listed.

### Tests

- [X] T048 [P] [US6] Write `crates/application/tests/it/region_review.rs`: every row of *Errors of `whisper validate` only* and of *Notices* in contracts/configuration.md, with place, help, and closest name, also without a theme; HTML that `inspect` finds nothing in but `snippet` refuses
- [X] T049 [P] [US6] Write `crates/whisper/tests/it/region_validate.rs`: the same in words and in JSON; a server with a missing term, a missing plugin, and refused HTML starts and indexes, shows all other widgets, and warns once for each commit with the place (FR-012)
- [X] T050 [P] [US6] Write `crates/whisper/tests/it/region_command.rs` for every row and reason of contracts/whisper-cli.md, at different moments, in words and in JSON against its schema

### Implementation

- [X] T051 [US6] Implement `review_regions` in `crates/application/src/regions/review.rs`, with the codes in `crates/application/src/configuration/problem.rs` and `crates/application/src/extensions/review.rs`, apart from `check_content` (R9, T048)
- [X] T052 [US6] Report it in `crates/whisper/src/validate.rs`, and warn by `not_shown` when a commit is taken over in `crates/application/src/serving/start.rs` and `crates/whisper/src/serve.rs` (T049)
- [X] T053 [US6] Find what is left out, `data-model.md` `regions::WhyNotShown`, in `crates/application/src/regions/not_shown.rs`, and write `whisper region show` in `crates/whisper/src/region_show.rs` and `crates/whisper/src/cli.rs`, with `docs/schemas/region-show.schema.json` (R11, T050)

**Checkpoint**: all stories work.

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T054 [P] Write `crates/whisper/tests/it/widgets_docs.rs`: the guide's example, taken from its text, with three widgets and one of a plugin
- [X] T055 Write `docs/guide/widgets.md` for owners, for authors of themes (the four lines, a form of its own for a kind), for authors of plugins (declaring, giving, headings, no `id`, what `applied` means), and for those who know WordPress (FR-037), and its row in `docs/README.md` (T054)
- [X] T056 [P] Update `docs/guide/{configuration,themes,child-themes,default-theme,extensions,usage}.md` and the starters' `README.md`, with every new code, command, proposal, and version, and `docs/changelog.md`, with the note for children that copied `layout` or `parts/words`
- [X] T057 [P] Update `docs/arc42/{05_building_block_view,06_runtime_view,08_crosscutting_concepts,10_quality_requirements,12_glossary}.md`
- [X] T058 [P] Record AD-141 to AD-143 in `docs/arc42/09_architecture_decisions.md`, and R-43, TD-63, and TD-64 in `docs/arc42/11_risks_and_technical_debt.md`
- [X] T059 Regenerate the diagrams with `cargo make generate-diagrams` and check them with `cargo make check-diagrams`, if the model or a flow in `docs/arc42/` changed
- [X] T060 Read every public item that is new or changed for its documentation (XV.7), and every message for what a person can do next, in `crates/{domain,application,whisper}/src/`
- [X] T061 Check each requirement and success criterion against the table below, and correct what is missing in `specs/035-theme-regions-widgets/tasks.md`
- [X] T062 Try the feature by hand with `whisper serve` on a new site with `WHISPER_SETTINGS` and `HOME` in a temporary folder: place widgets by `docs/guide/widgets.md`, and look at a wide and a narrow page
- [X] T063 Run steps 1 to 5 of `specs/035-theme-regions-widgets/quickstart.md`
- [X] T064 Build the default theme a last time with `cargo xtask default-theme build`, put the project's key back into `crates/whisper/default-theme/publisher.pub`, and remove the throwaway signature
- [X] T065 The user signs `crates/whisper/default-theme/files.sha256` with the project's key. Afterwards `cargo xtask default-theme check` passes, and the tests of the default theme run again
- [X] T066 Ask the user who can do step 7 of quickstart.md (SC-001), and record in `specs/035-theme-regions-widgets/progress.md` what was done and what was not
- [X] T067 Run step 6 of quickstart.md and the benchmarks, compare with T001, and record the figures in `specs/035-theme-regions-widgets/progress.md`
- [X] T068 Run the fast local checks from a clean coverage state: `cargo llvm-cov clean --workspace`, then `cargo xtask check --except timing benchmarks`

---

## Dependencies & Execution Order

- Phase 1 → Phase 2 → US1 → everything else.
- In phase 2: T006 before T007 and T009; T008 needs only T004.
- **US2**, **US3**, and **US4** need US1, and not each other.
- **US5** needs US1. T042 before T044; T043 before T044 and T046; T044 before T045.
- **US6** needs US1 and T042 (which widgets a plugin declares).
- T020 and T029 change the default theme; each time it is built and signed again with the throwaway key.
- T054 fails until T055. T064 needs T020, T029, and T060. T065 needs T064 and the user. T067 and T068 need T065.

## Coverage of the Spec

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T003, T014 | T006, T007 |
| FR-002 | T002, T003, T011, T014 | T006, T017 |
| FR-003 | T032 | T007 |
| FR-004 | T002, T003 | T006, T007 |
| FR-005 | T003, T011, T013 | T007, T017 |
| FR-006 | T003, T011, T013, T014 | T007, T017 |
| FR-007 | T002, T011, T013, T015 | T006, T017, T020 |
| FR-008 | T011, T014 | T017 |
| FR-009 | T011, T013, T014 | T017 |
| FR-010 | T011, T048, T049 | T017, T051 |
| FR-011 | T003, T011, T014 | T007, T017 |
| FR-012 | T048, T049 | T051, T052 |
| FR-013 | T011, T025 | T017, T026 |
| FR-014 | T005, T011, T025 | T009, T017 |
| FR-015 | T011, T025, T027 | T017, T020 |
| FR-016 | T002, T012 | T006, T018 |
| FR-017 | T002, T013 | T006, T017 |
| FR-018 | T004, T032 | T008, T036 |
| FR-019 | T012, T032 | T019 |
| FR-020 | T002, T012, T032 | T006, T019 |
| FR-021 | T002, T014 | T006, T019 |
| FR-022 | T031 | T035 |
| FR-023 | T030 | T034 |
| FR-024 | T012, T027, T031 | T019 |
| FR-025 | T014, T015 | T020, T021 |
| FR-026 | T027 | T020, T029 |
| FR-027 | T032, T033 | T020 |
| FR-028 | T028 | T029 |
| FR-029 | T037, T038, T040, T041 | T042, T043, T045, T046, T047 |
| FR-030 | T037, T038, T039 | T043, T044 |
| FR-031 | T039, T040 | T044, T045 |
| FR-032 | T039, T040 | T045 |
| FR-033 | T039, T040, T041 | T044, T046 |
| FR-034 | T003, T048, T049 | T007, T051, T052 |
| FR-035 | T048, T049 | T051, T052 |
| FR-036 | T050 | T053 |
| FR-037 | T054 | T055, T056 |
| SC-001 | T066, by hand | T055 |
| SC-002 | T025 | T017, T026 |
| SC-003 | T010, T013 | T017, T018 |
| SC-004 | T014 | T017 |
| SC-005 | T015 | T020 |
| SC-006 | T016, T067 | T024 |
| SC-007 | T001, T067 | T024 |
| SC-008 | T032 | T007 |
| SC-009 | T040 | T044, T045 |

## Parallel Examples

- Foundation: T002 to T005 together. US1: T010 to T016. US3: T027 and T028.
- US4: T030 to T033. US5: T037 to T041. US6: T048 to T050. Polish: T054, T056 to T058.

## Implementation Strategy

1. **MVP**: phases 1 to 3: a site with the default theme has a sidebar.
2. **Safe for every site**: US2 and US3. **For themes and plugins**: US4 and US5. **Finished**: US6.
3. Speed is measured at T024, before most is built on it.
4. Everything goes into one pull request, as the feature is finished in one commit and one CI run. T065 comes before it.
