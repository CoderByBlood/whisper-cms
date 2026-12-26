---

description: "Tasks for feature 036: Content components"
---

# Tasks: Content Components

**Input**: Design documents from `/specs/036-content-components/`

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
- **Coverage**: 100 % on every platform on its own. The deviation of plan.md, *Complexity Tracking*, is the only one.
- **Dates** in tests, reports, and what is stored are in UTC; people see them in the site's time zone.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new crate, dependency, `dyn`, `unsafe`, or port.** An index of an older schema is made anew; no code reads it.
- **The default theme** does not change, so nobody signs it.

---

## Phase 1: Setup

- [X] T001 Measure the benchmarks `rendering/*`, `serving/*`, and those of `crates/whisper/tests/benchmarks/ingestion.rs`, the timing tests `crates/whisper/tests/it/{serve_timing,content_timing,index_timing}.rs`, and the memory of an idle server in a release build on `6bc12d87`, as the base for T022 and T062. Record the figures in `specs/036-content-components/progress.md`
- [X] T002 [P] Try what the plan has not tried, in a temporary folder: that `extension build`, `install`, and `serve` take a plugin without any handler (R11). Record the result in `specs/036-content-components/research.md`. If it is refused, stop and tell the user what the plan needs

---

## Phase 2: Foundational

**Purpose**: Declarations and plain forms, `[components]` in a manifest, and the components of a site.

### Tests

- [X] T003 [P] Write `crates/domain/tests/it/component.rs`: the types of *Declared* in data-model.md with their limits; tags by R1 with `_`, `.`, a digit first, and names that HTML reserves; `Component::read` for each type of R5, with capitals, a value given twice, bare attributes, defaults, and limits; `Component::example`, which always fits its declaration; `Components::find` for each case of `Found`, two plugins with one tag, the nearest names, and any order of the offers; `digest`
- [X] T004 [P] Write `crates/domain/tests/it/component_form.rs`: every row of *The plain form* in contracts/configuration.md and of the table in R4, each mistake with its line and column; `Form::show` with values left out, `false`, dates in a time zone, and hostile text in every place; as a property, that values are only in texts and values of attributes, and that the pieces are always closed in order
- [X] T005 [P] Extend `crates/domain/tests/it/{extension_manifest,extension_project,content_types}.rs`, `crates/application/tests/it/extension_manifest.rs`, and `crates/adapter-config/tests/it/manifest_text.rs`: every key of *`extension.toml` of a plugin* in contracts/configuration.md with its place, host interface 0.3.13 and the help for older ranges, a theme with components, reading back what `Manifest::to_toml` writes, both kinds of project, `form` as a list of lines, and the reserved type name `patterns`
- [X] T006 [P] Write `crates/application/tests/it/component_site.rs` for `site_components` in contracts/library-api.md: sound, unsigned, not trusted, and damaged plugins; a site where no manifest has components opens no other file of a package

### Implementation

- [X] T007 Implement in `crates/domain/src/component.rs` and `crates/domain/src/component/{name,value}.rs`, pure and total: `data-model.md` `ComponentName`, `ComponentTag`, `ComponentValue.name`, `ComponentValue.type`, `ComponentValue.required`, `ComponentValue.default`, and the limits of `ComponentValue`, with the present rules in `crates/domain/src/setting/declared.rs` (R1, R5, T003)
- [X] T008 Implement `data-model.md` `Form` in `crates/domain/src/component/form.rs` and `crates/domain/src/component/form/{parse,check,show}.rs` (R4, T004)
- [X] T009 Implement `data-model.md` `Component.name`, `Component.values`, `Component.inside`, `Component.inline`, `Component.description`, `Component.form`, `OfferedComponents`, and `Components` with `find`, `example`, and `digest` in `crates/domain/src/component/{offered,site}.rs` (T003)
- [X] T010 Add `data-model.md` `Manifest.components` in `crates/domain/src/extension/{manifest,project}.rs`, read a project's in `crates/adapter-toolchain/src/{cargo,assemblyscript,settings}.rs`, add `TypeSlug::RESERVED` in `crates/domain/src/content/kind.rs`, host interface 0.3.13 in `crates/domain/src/extension/version.rs`, and read it in `crates/application/src/extensions/{manifest,offered,tables}.rs` with the code `component-form` in `crates/application/src/configuration/problem.rs` (T005)
- [X] T011 Implement `site_components` in `crates/application/src/components.rs` and `crates/application/src/components/site.rs`, and give `data-model.md` `SiteRules` the components in `crates/application/src/content/validate.rs`, none by default (R6, R9, T006)

**Checkpoint**: components can be declared, checked, and shown as pieces.

---

## Phase 3: User Story 1 - Use a component in a post (Priority: P1)

**Goal**: Visitors see components in the plain form at their place in the text.

**Independent Test**: A site with a plugin that provides one component of each sort: with values, with an inside, within a sentence, and within another component.

### Tests

- [X] T012 [P] [US1] Extend the suite `crates/testkit/src/conformance/markup.rs` with the promises of contracts/library-api.md, *Ports, changed*, and run it in `crates/testkit/tests/it/markup_conformance.rs`, also against broken fakes, and `crates/adapter-markup/tests/it/conformance.rs`
- [X] T013 [P] [US1] Write `crates/adapter-markup/tests/it/components.rs`: each row of R2; every edge case of the spec on places, code, nesting, attributes, empty lines, headings with anchors, tables, lists, links, and footnotes; a value that is an address or media; an address that leads nowhere now (R5); the bounds of R10 at and beyond each, and a whole that breaks a limit of bodies; ranges of `data-model.md` `KeptUse`; uses with their line and column. In `crates/adapter-markup/tests/it/examples.rs`, the CommonMark and GitHub suites give the same bytes with components declared (SC-008)
- [X] T014 [P] [US1] Write `crates/adapter-markup/tests/it/random_components.rs` with few bodies, and `random_components_timing.rs` beside it with a million (SC-005): random components, values, and places; no value adds markup or an address that the rules refuse, every inside is there, and equal input gives equal bytes
- [X] T015 [P] [US1] Extend the suite `crates/testkit/src/conformance/index_store.rs` and `crates/application/tests/it/{index_codec,stored_content,index_rebuild,serving_start,content_list}.rs`: uses of stored content, damaged ones, schema 14, another digest of components makes the index anew at the start, and commands refuse such an index
- [X] T016 [P] [US1] Write `crates/whisper/tests/it/component_pages.rs`: the independent test, on item pages with a theme and on built-in pages; a default for a value left out; found by the search and in an excerpt through the inside and the form (FR-025); a scheduled item before and at its moment; hidden items to which values and insides lead, byte for byte against a site without them (FR-008, FR-027); a renamed item; `content render`
- [X] T017 [P] [US1] Write `crates/whisper/tests/it/components_timing.rs` for SC-006, and the benchmark `rendering/components` in `crates/whisper/tests/benchmarks/rendering.rs`

### Implementation

- [X] T018 [US1] Change `ContentMarkup` in `crates/application/src/markup.rs` by contracts/library-api.md, with `data-model.md` `FoundUse` and `UseProblem`, and `KeptUse` with `RenderedContent.uses` in `crates/domain/src/html.rs`; bring its callers in `crates/application/src/{content/check,content/links,index/rendered,visibility/render}.rs` and the fake `crates/testkit/src/fakes/markup.rs` along (T012)
- [X] T019 [US1] Read, pair, and replace tags in `crates/adapter-markup/src/components.rs`, with `markdown.rs`, `tags.rs`, `finish.rs`, `limits.rs`, `sanitize.rs`, and `lib.rs` beside it, in the order of R3; bodies without such tags take the present path (R2, R3, R8, R10, T013, T014)
- [X] T020 [US1] Keep uses with `data-model.md` `StoredContent`, `IndexBuild.components`, and `IndexBuild.not_shown`, in `crates/application/src/index/{ports,codec,rebuild,rendered}.rs`, `crates/application/src/visibility/list.rs`, `crates/adapter-index/src/{layout,reader,rebuild}.rs`, and `crates/testkit/src/fakes/index_store.rs`; schema 14 (R8, R9, T015)
- [X] T021 [US1] Give every use of `SiteRules` the site's components: `crates/application/src/serving/{start,view}.rs`, from the plugins that are loaded, and by `site_components` in `crates/whisper/src/{validate,rebuild_index,content_render,content_list,address_resolve,redirect_list,taxonomy_list,type_list,theme_render,search,menu_show,region_show}.rs` and `crates/whisper/src/extension/test.rs`. Where `SiteRules::of` is made anew in `crates/application/src/{menus/left_out,regions/not_shown,search,themes/check,index/history/past}.rs`, pass them on if the rules decide whether an index fits or how a body is read (R6, T016)
- [X] T022 [US1] Run T014 and T017 and the benchmarks before more is built on it, and compare with T001 (SC-005 to SC-007), also the time to index 10,000 posts with five components each the memory of an idle server, and how long the million bodies of T014 take: they use every core, and must not lengthen the CI loop of about 15 minutes. Make the code faster if a target is missed. Record the figures in `specs/036-content-components/progress.md`

**Checkpoint**: components work in content.

---

## Phase 4: User Story 2 - Learn of a mistake before visitors do (Priority: P1)

**Goal**: Each mistake is told at its place, and costs visitors only the component.

**Independent Test**: A body with one mistake of each sort, checked and served.

### Tests

- [X] T023 [P] [US2] Write `crates/application/tests/it/component_review.rs`: every row of *Problems of uses* in contracts/configuration.md but those of patterns and `missing-component`, and the notice `inside-not-formatted`, each with file, line, column, what is allowed, and the nearest name (SC-004); several in one body; none of them in `invalid`
- [X] T024 [P] [US2] Write `crates/whisper/tests/it/component_mistakes.rs`: `whisper validate` in words and in JSON, status 78; a server with the same content starts, with a new index and with one that is there, shows each inside and no name, value, or sign of a component, and warns once at each start with the same numbers, by contracts/whisper-cli.md; `rebuild-index` succeeds and says the number

### Implementation

- [X] T025 [US2] Keep `data-model.md` `CheckedContent.uses` apart from `invalid` in `crates/application/src/content/check.rs`, and implement `review` in `crates/application/src/components/review.rs`, with the codes in `crates/application/src/configuration/problem.rs` and `crates/application/src/extensions/review.rs` (R6, T023)
- [X] T026 [US2] Report it in `crates/whisper/src/{validate,rebuild_index}.rs`, warn in `crates/application/src/serving/start.rs` and `crates/whisper/src/serve.rs`, and add `components` to the span `whisper.content.render` in `crates/application/src/visibility/render.rs` (T024)

**Checkpoint**: no mistake reaches visitors.

---

## Phase 5: User Story 3 - Content outlives its plugins and its tools (Priority: P1)

**Goal**: Without the plugin, all that authors wrote is still there.

**Independent Test**: Read the same files with common Markdown tools; then serve the site without the plugin.

### Tests

- [X] T027 [P] [US3] Write `crates/whisper/tests/it/component_gone.rs`: 200 items with components of a plugin that is taken away, not trusted, or damaged, each answered with 200 and without a name or value (SC-003); back again, without a change of content; the same after a new version without one component or with other values (User Story 5, scenario 4)
- [X] T028 [P] [US3] Extend `crates/application/tests/it/component_review.rs` for `missing-component`: once for each component, the number of items, the first places, the reason of a refused plugin, a misspelt plugin with the nearest name; the site stays valid
- [X] T029 [P] [US3] Extend `crates/adapter-markup/tests/it/components.rs`: the example site's post, shown by plain CommonMark with HTML passed on and with HTML left out, has every word of every inside, formatted (SC-002)

### Implementation

- [X] T030 [US3] Implement `missing-component` in `crates/application/src/components/review.rs`, and correct whatever T027 and T029 find in `crates/application/src/components/site.rs` and `crates/adapter-markup/src/components.rs` (R6, T028)

**Checkpoint**: content does not depend on a plugin.

---

## Phase 6: User Story 4 - Write once, show in many places (Priority: P2)

**Goal**: A pattern is one file, shown wherever it is used.

**Independent Test**: A pattern in three items, changed once, and one that uses another pattern.

### Tests

- [X] T031 [P] [US4] Write `crates/application/tests/it/pattern_check.rs`: files and names by *Patterns* in contracts/configuration.md, `pattern-front-matter`, other files in the folder, a wrong body, `unknown-pattern`, `pattern-loop` with the way, `unused-pattern`, a link of a pattern that leads nowhere; and extend `crates/application/tests/it/former_addresses.rs`: patterns in earlier commits are no items
- [X] T032 [P] [US4] Extend the suites `crates/testkit/src/conformance/{markup,index_store}.rs` for patterns: `ContentIndex::pattern`, `IndexRebuild::put_pattern`, their part of the digest, addresses answered for the document they are written in, footnotes and headings of a pattern shown twice, components in patterns, 4 deep and 5, and ten that each use ten
- [X] T033 [P] [US4] Write `crates/whisper/tests/it/pattern_pages.rs`: a pattern in items at each depth with links that lead right; one changed in one commit for 1,000 items (SC-009); no address, listing, feed entry, or search result of its own, but found through its items; a link in it to a hidden item; missing and looping ones left out for visitors; `whisper validate` with `checked 3 patterns`; a signer who may not change `content/patterns/`

### Implementation

- [X] T034 [US4] Read and check patterns, `data-model.md` `PatternName` and `CheckedContent.patterns`, in `crates/domain/src/content/pattern.rs` and `crates/application/src/content/{patterns,check,links}.rs`, and leave them out in `crates/application/src/index/history/past.rs` (R7, T031)
- [X] T035 [US4] Show patterns in `crates/adapter-markup/src/components.rs`, keep them in `crates/application/src/index/{ports,rebuild}.rs`, `crates/adapter-index/src/`, and `crates/testkit/src/fakes/{markup,index_store}.rs`, and use them in `crates/application/src/visibility/render.rs` (R3, R7, T032, T033)
- [X] T036 [US4] Report the problems and notices of patterns in `crates/application/src/components/review.rs` and `crates/whisper/src/validate.rs` (T031, T033)

**Checkpoint**: patterns work with and without plugins.

---

## Phase 7: User Story 5 - Provide a component (Priority: P2)

**Goal**: The author of a plugin declares and tests a component without code, and owners see it.

**Independent Test**: A new plugin project in each language of the SDK with one component; tests of the plugin show it.

### Tests

- [X] T037 [P] [US5] Extend `crates/adapter-config/tests/it/test_file.rs` and `crates/application/tests/it/extension_trial.rs` for contracts/sdk.md: `component`, `expect.html`, `expect.problems`, a test with both `component` and steps, made-up addresses, and the difference when one fails
- [X] T038 [P] [US5] Write `crates/whisper/tests/it/component_provide.rs`: both starters with their component, built, tested, installed, and used on a site; a plugin with components and no handler runs no code and needs no grant (FR-013, FR-015); components in the reports of `extension validate`, `install`, and the start, in words and in JSON; a mistake in a form at its place; and extend `crates/whisper/tests/it/starter.rs` where it lists the starters' files
- [X] T039 [P] [US5] Write `crates/application/tests/it/component_list.rs` and `crates/whisper/tests/it/component_command.rs` for every row of *`whisper component list`* in contracts/whisper-cli.md, in words and in JSON against its schema; every example that it prints is valid in a body

### Implementation

- [X] T040 [US5] Run `component` tests in `crates/application/src/extensions/trial.rs` and `crates/application/src/extensions/trial/component.rs`, read them in `crates/adapter-config/src/test_file.rs` and `crates/adapter-config/src/test_file/`, and report them in `crates/whisper/src/extension/test.rs`, with `docs/schemas/extension-test.schema.json` (R11, T037)
- [X] T041 [US5] Give both plugin starters the component `notice` and its test in `crates/whisper/starters/{rust,assemblyscript}/`, and list new files in `crates/whisper/src/extension/new.rs` and `crates/application/src/extensions/starter.rs` (T038)
- [X] T042 [US5] List components in `crates/whisper/src/extension/{report,validate,install}.rs`, `crates/whisper/src/serve.rs`, and `docs/schemas/{extension-report,serve}.schema.json` (T038)
- [X] T043 [US5] Implement `list` in `crates/application/src/components/list.rs`, and `whisper component list` in `crates/whisper/src/{component_list,cli,main}.rs`, with `docs/schemas/component-list.schema.json` (T039)

**Checkpoint**: anybody can provide components.

---

## Phase 8: User Story 6 - A theme gives a component its look (Priority: P3)

**Goal**: A small template of a theme takes the place of the plain form.

**Independent Test**: One theme with a form of its own for a component, one without, and a change between them.

### Tests

- [X] T044 [P] [US6] Write `crates/application/tests/it/component_theme.rs` for `themes::compose` and contracts/host-interface.md: values of each type, a missing one, `inside`, `html`, components in components with a form for the outer, the inner, both, and none; a form that fails costs one component and gives the present warning; without uses or templates nothing is copied; excerpts stay
- [X] T045 [P] [US6] Write `crates/whisper/tests/it/component_themes.rs`: a theme with a form, one without, and there and back without a change of content; a child that adds one and one that overrides its parent's; feeds, also of a theme, and built-in pages with the plain form (FR-024), also after the theme fails; a form that uses too much work; `theme render`; the notice `component-form-not-used`

### Implementation

- [X] T046 [US6] Implement `compose` in `crates/application/src/themes/compose.rs`, and use it for each item's `body` in `crates/application/src/themes/{answer,facts}.rs` (R8, T044)
- [X] T047 [US6] Report `component-form-not-used` in `crates/application/src/themes/check.rs` and `crates/whisper/src/validate.rs`, and use `compose` in `crates/whisper/src/theme_render.rs` (T045)
- [X] T048 [US6] Extend `crates/whisper/tests/it/components_timing.rs` with a theme that has a form for each component, and compare with T022 (SC-006). Record the figures in `specs/036-content-components/progress.md`

**Checkpoint**: all stories work.

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T049 [P] Write `crates/whisper/tests/it/components_docs.rs`: the examples for authors, for plugins, and for themes, taken from the guide's text
- [X] T050 Write `docs/guide/components.md` for authors (using, empty lines, values, patterns), for authors of plugins (declaring, the plain form, tests), for authors of themes, and for those who know WordPress (FR-030), and its row in `docs/README.md` (T049)
- [X] T051 [P] Update `docs/guide/{content,extensions,themes,child-themes,usage,policy}.md` and the starters' `README.md`, with every new code, command, and version, and `docs/changelog.md`, with the reserved name `patterns` and the new index
- [X] T052 [P] Update `docs/arc42/{05_building_block_view,06_runtime_view,08_crosscutting_concepts,10_quality_requirements,12_glossary}.md`
- [X] T053 [P] Record AD-145 to AD-148 in `docs/arc42/09_architecture_decisions.md`, and R-44 and TD-65 in `docs/arc42/11_risks_and_technical_debt.md`
- [X] T054 Regenerate the diagrams with `cargo make generate-diagrams` and check them with `cargo make check-diagrams`, if the model or a flow in `docs/arc42/` changed (neither did)
- [X] T055 Read every public item that is new or changed for its documentation (XV.7), and every message for what a person can do next, in `crates/{domain,application,adapter-markup,whisper}/src/`
- [X] T056 Check each requirement and success criterion against the table below, and correct what is missing in `specs/036-content-components/tasks.md`
- [X] T057 Try the feature by hand with `whisper serve` on a new site, with `WHISPER_SETTINGS` and `HOME` in a temporary folder: provide, use, and misspell a component by `docs/guide/components.md`
- [X] T058 Run steps 1 to 5 of `specs/036-content-components/quickstart.md`
- [X] T059 Show the example site's post in Pandoc and in GitHub's reading of Markdown (step 7 of quickstart.md), with nothing in it of the user or the project, and record it in `specs/036-content-components/progress.md`
- [X] T060 Ask the user who can do step 8 of quickstart.md (SC-001) and look at the post in an editor (step 7), and record in `specs/036-content-components/progress.md` what was done and what was not
- [X] T061 Check that `cargo xtask default-theme check` still passes with the default theme in `crates/whisper/default-theme/` unchanged
- [X] T062 Run step 6 of quickstart.md and the benchmarks, compare with T001, and record the figures in `specs/036-content-components/progress.md`
- [X] T063 Run the fast local checks from a clean coverage state: `cargo llvm-cov clean --workspace`, then `cargo xtask check --except timing benchmarks`

---

## Dependencies & Execution Order

- Phase 1 → Phase 2 → US1 → everything else. T002 comes before T038 and before anything that depends on its answer.
- In phase 2: T007 and T008 before T009; T009 before T010; T010 before T011.
- In US1: T018 before T019 and T020; T021 after both; T022 last.
- **US2** needs US1. **US3** needs US2 (T025). **US4** needs US2 for its problems. **US5** and **US6** need US1, and not each other or US4.
- T028 and T023 change the same file, as T013 and T029 do: in the order of their numbers.
- T049 fails until T050. T056 to T063 come last, in their order.

## Coverage of the Spec

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T013, T016, T033 | T018, T019, T035 |
| FR-002 | T013 | T009, T019 |
| FR-003 | T012, T013 | T019 |
| FR-004 | T013 | T019 |
| FR-005 | T003, T023 | T007, T009 |
| FR-006 | T012, T013 | T019 |
| FR-007 | T003, T005 | T007 |
| FR-008 | T013, T016 | T019 |
| FR-009 | T004, T014 | T008, T019 |
| FR-010 | T023, T024 | T025, T026 |
| FR-011 | T012, T024 | T019, T025 |
| FR-012 | T006, T027, T028 | T011, T030 |
| FR-013 | T003, T005, T038 | T009, T010 |
| FR-014 | T004 | T008 |
| FR-015 | T002, T038 | T010 |
| FR-016 | T038, T039 | T042, T043 |
| FR-017 | T037, T038 | T040, T041 |
| FR-018 | T003, T039 | T009 |
| FR-019 | T031, T033 | T034, T035 |
| FR-020 | T031, T032, T033 | T034, T035 |
| FR-021 | T031, T033 | T034, T035 |
| FR-022 | T031, T033 | T035, T036 |
| FR-023 | T044, T045 | T046, T047 |
| FR-024 | T016, T045 | T020, T046 |
| FR-025 | T016, T033, T044 | T020 |
| FR-026 | T013, T032 | T019, T035 |
| FR-027 | T016, T033 | T019, T035 |
| FR-028 | T003, T012, T015 | T009, T020 |
| FR-029 | T013, T023, T032 | T019, T025, T035 |
| FR-030 | T049 | T050, T051 |
| SC-001 | T060, by hand | T050 |
| SC-002 | T029, T059, T060 | T019 |
| SC-003 | T027 | T030 |
| SC-004 | T023, T031 | T025, T036 |
| SC-005 | T014, T022, T062 | T008, T019 |
| SC-006 | T017, T022, T048, T062 | T020, T046 |
| SC-007 | T001, T022, T062 | T019, T021 |
| SC-008 | T013 | T019 |
| SC-009 | T033 | T035 |

## Parallel Examples

- Foundation: T003 to T006 together. US1: T012 to T017. US2: T023 and T024.
- US3: T027 to T029. US4: T031 to T033. US5: T037 to T039. US6: T044 and T045. Polish: T049, T051 to T053.

## Implementation Strategy

1. **MVP**: phases 1 to 3: a site shows components in their plain form.
2. **Safe for every site**: US2 and US3. **More for authors**: US4. **For plugins and themes**: US5 and US6.
3. Speed is measured at T022, before most is built on it.
4. Everything goes into one pull request, as the feature is finished in one commit and one CI run.
