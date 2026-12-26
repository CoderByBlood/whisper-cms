---

description: "Tasks for feature 032: Default theme and template hierarchy"
---

# Tasks: Default Theme and Template Hierarchy

**Input**: Design documents from `/specs/032-default-theme/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story, in their order. P1: US1 to US4; P2: US5 and US6. The hierarchy itself is in the foundation, as the default theme of US1 is built on it.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **CI**: no job is added, no time limit raised, and nextest's configuration stays as it is.
- **Coverage**: 100 % on every platform on its own; the two deviations of plan.md, Complexity Tracking, are the only code not measured.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new crate of ours, `dyn`, or `unsafe`.** The only new direct dependency is `idna`.
- **The signing key**: the private half of the project's key is only with the user. Until T080 a throwaway key signs, whose private half is kept outside the repository.

---

## Phase 1: Setup

- [X] T001 Measure the benchmarks and `crates/whisper/tests/it/{serve_timing,theme_timing,index_timing}.rs` in a release build on the commit where the branch starts, as the base for T023, T041, and T083. Record the figures in `specs/032-default-theme/progress.md`
- [X] T002 [P] Add `idna` 1.1 to `Cargo.toml` and `crates/domain/Cargo.toml` (plan.md, Dependency Register). `Cargo.lock` gets no new package, and `cargo deny check` passes
- [X] T003 [P] Pin `axe-core` 4.14.1 in `crates/whisper/tests/fixtures/sdk/assemblyscript/package.json` and its lock file. `npm audit --audit-level=low` passes there (R14)

---

## Phase 2: Foundational

**Purpose**: The names of templates, the answer that asks for them, and the manifest that says so.

### Tests

- [X] T004 [P] Write `crates/domain/tests/it/theme_hierarchy.rs` for the table of spec.md and *Names* of contracts/host-interface.md: each row; terms below others; slugs in other scripts (R5); names that are too long or too deep; an item, term, or author named like a word of the hierarchy; two items with one name (R6); and the properties that no name repeats, none leaves `templates/`, and equal steps give equal names
- [X] T005 [P] Extend `crates/domain/tests/it/theme_answer.rs` for *An answer* of contracts/host-interface.md: `hierarchy` alone, with `template`, as `false`, for a feed, and at an address of the theme's own
- [X] T006 [P] Extend `crates/domain/tests/it/{extension_manifest,extension_project}.rs` and `crates/application/tests/it/{extension_manifest,extension_build,extension_docs}.rs` for `[templates] hierarchy` of contracts/configuration.md in the manifest and in the settings of both languages, `plugin-templates`, and `incompatible-host`
- [X] T007 [P] Extend `crates/application/tests/it/theme_answer.rs`: the first name that the theme has is rendered; `index` alone shows every page; nothing fits, so the built-in page is shown and the failure counts; an answer that asks without the manifest's word is refused; a theme that names its template works as before; a proposed status takes the names of *not found*
- [X] T008 [P] Extend `crates/whisper/tests/it/theme_parity.rs` and its two fixtures `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/theme-parity/` with `Answer::hierarchy` of contracts/sdk.md

### Implementation

- [X] T009 Implement `data-model.md` `theme::hierarchy::Step` and `theme::hierarchy::names` in `crates/domain/src/theme/hierarchy.rs`, pure and total (T004)
- [X] T010 Implement `data-model.md` `ThemeAnswer::Page.template` in `crates/domain/src/theme/answer.rs` (T005)
- [X] T011 Implement `data-model.md` `extension::Templates.hierarchy` in `crates/domain/src/extension/{manifest,project}.rs`, host interface 0.3.9 in `crates/domain/src/extension/version.rs`, and reading, writing, and problems in `crates/application/src/extensions/{manifest,build}.rs` and `crates/adapter-toolchain/src/{cargo,assemblyscript}.rs` (T006)
- [X] T012 Implement the choice in `crates/application/src/themes/answer.rs`: `data-model.md` `themes::Chosen.template` and `themes::Chosen.tried`, from compiled names only (FR-021), and the step, never a slug, in the span of the answer (T007)
- [X] T013 Implement `Answer::hierarchy` in `crates/sdk/src/answer.rs` and `sdk/assemblyscript/assembly/answer.ts` (T008)

**Checkpoint**: a theme in either language is shown by the names of its files.

---

## Phase 3: User Story 1 - A new site looks finished (Priority: P1)

**Goal**: The default theme, in the binary, in every new site, and in others by one command.

**Independent Test**: Make a site with `whisper init`, add content of every kind, and visit every kind of address.

### Tests

- [X] T014 [P] [US1] Make the test site in `crates/whisper/starters/theme/tests/site/`: every kind of content and archive, the hard cases of spec.md, *Edge Cases* (long title, no picture, 100 tags, wide table, code, right-to-left text), and a third page of posts. Extend `crates/whisper/starters/theme/tests/pages.toml` to ask for every page kind
- [X] T015 [P] [US1] Write `crates/whisper/tests/it/default_theme_pages.rs`: each page kind has its heading and what FR-005 lists; undeclared surprises of other sites (FR-008); no address of another site; at most 50 KB for the front page with what it loads (SC-004); without the grant the page is whole; with the theme broken or removed the built-in pages are shown; the same bytes on a site below a path but for addresses
- [X] T016 [P] [US1] Write the three checks of R11 in `crates/whisper/tests/it/default_theme_package.rs`: signature, files, and pages against both starters built now
- [X] T017 [P] [US1] Write the suite `crates/testkit/src/conformance/theme_setting_file.rs` and the fake `crates/testkit/src/fakes/theme_setting_file.rs` for the port of contracts/library-api.md, run in `crates/testkit/tests/it/configuration_conformance.rs` and `crates/adapter-config/tests/it/conformance.rs`: one line added, every other byte kept, comments and line ends too, a file that names a theme, and one without `[site]` as a table of its own
- [X] T018 [P] [US1] Write `crates/application/tests/it/add_theme.rs` and extend `crates/application/tests/it/init.rs` with fakes: each row of `whisper theme add` in contracts/whisper-cli.md; only what is missing is written (R13); a failure at each step leaves everything as it was
- [X] T019 [P] [US1] Write `crates/whisper/tests/it/theme_add.rs` and extend `crates/whisper/tests/it/{init,cli}.rs`: real folders, human and JSON output, `--no-theme`, no network, and a new site that passes `whisper validate` and serves with the theme once its files are committed and signed
- [X] T020 [P] [US1] Write `crates/whisper/tests/it/default_theme_timing.rs` for SC-002
- [X] T021 [P] [US1] Write `crates/xtask/tests/it/default_theme.rs` for `build` and `check` of contracts/whisper-cli.md; `check` fails while `publisher.pub` is marked as the throwaway key

### Implementation

- [X] T022 [US1] Write the templates and assets of contracts/sdk.md, *The default theme*, in `crates/whisper/starters/theme/`, with `parts/words.html` (R16), and the handler with `fallback` alone in `crates/whisper/starters/{rust-theme,assemblyscript-theme}/`. Update the lists of files in `crates/whisper/src/extension/new.rs` and `crates/application/src/extensions/starter.rs` (T014, T015)
- [X] T023 [US1] Run T020 and the benchmarks on T022 before more is built on it (R17). Make the code faster if a target is missed. Record the figures in `specs/032-default-theme/progress.md`
- [X] T024 [US1] Implement `cargo xtask default-theme build` and `check` in `crates/xtask/src/default_theme.rs` and `crates/xtask/src/commands.rs` (R10, T021)
- [X] T025 [US1] Build the package into `crates/whisper/default-theme/`, sign it with a throwaway key, and put its public half into `crates/whisper/default-theme/publisher.pub`, with the comment `throwaway` (R11, T016)
- [X] T026 [US1] Implement `Embedded` of contracts/library-api.md in `crates/whisper/src/extension/embedded.rs`, and run the suite `package_files` against it in `crates/whisper/tests/it/default_theme_package.rs`
- [X] T027 [US1] Declare the port `ThemeSettingFile` in `crates/application/src/configuration/ports.rs`, and implement it in `crates/adapter-config/src/theme_setting.rs` (T017)
- [X] T028 [US1] Implement `configuration::add_theme` in `crates/application/src/configuration/add_theme.rs` with `data-model.md` `configuration::ThemeAdded`, and use it in `crates/application/src/configuration/init.rs` (R12, R13, T018)
- [X] T029 [US1] Implement `whisper theme add` in `crates/whisper/src/theme_add.rs` and `--no-theme` in `crates/whisper/src/{cli,init}.rs`, with everything that they name and how to take it back (T019)

**Checkpoint**: a new site has the default theme.

---

## Phase 4: User Story 2 - The owner chooses the front page (Priority: P1)

**Goal**: A page at the home address, and the posts at another, for every theme and none.

**Independent Test**: The table of contracts/http.md, with the default theme, another one, and none.

### Tests

- [X] T030 [P] [US2] Extend `crates/domain/tests/it/addresses.rs` for `Addresses` with `data-model.md` `address::InForce`: the page, the listing with and without a posts page, numbered pages, dates and feeds that stay
- [X] T031 [P] [US2] Write `crates/application/tests/it/front_page_config.rs` for the four cases of `site.toml` in contracts/configuration.md, and extend `crates/application/tests/it/{index_codec,configuration_docs}.rs` for the setting in the build record, `same_site`, and the schema
- [X] T032 [P] [US2] Extend the model of `crates/testkit/src/resolution.rs` and `crates/testkit/src/resolution/former.rs` with the setting, and write `crates/application/tests/it/front_page.rs`: the table of contracts/http.md, empty listings, pages below the front page, former addresses in each direction, a theme's own address and a redirect that collide with the posts page's numbered pages, and links in content before and after the front page appears (R2)
- [X] T033 [P] [US2] Extend `crates/application/tests/it/theme_facts.rs` for `found.front`, `found.posts_page`, and `found.kind` of contracts/host-interface.md
- [X] T034 [P] [US2] Write `crates/whisper/tests/it/front_page.rs`: the table over HTTP with the default theme, a theme made before this feature (FR-015), and none; a hidden front page gives the same bytes as no setting (FR-013, SC-008); `whisper address resolve` and `whisper validate`

### Implementation

- [X] T035 [US2] Implement `data-model.md` `address::FrontPage.page` and `address::FrontPage.posts` in `crates/domain/src/address/front.rs` and `structure.rs`, and `data-model.md` `address::InForce` and `Addresses.front` in `crates/domain/src/address/site.rs` (T030)
- [X] T036 [US2] Implement reading, problems, warnings, and schema of `[front_page]` in `crates/application/src/configuration/front_page.rs` and `schema.rs`, and checks against content in `crates/application/src/content/{addresses,validate}.rs`; schema 13 and the build record in `crates/application/src/index/{codec,ports}.rs` (T031)
- [X] T037 [US2] Implement `Visitors::addresses` and what is in force in `crates/application/src/visibility/resolve.rs`, and use it at every place in `crates/application/src/{serving,themes,feeds,visibility}/` that took addresses from the build record; keep the home address found without posts (T032)
- [X] T038 [US2] Implement former addresses of the posts' listing in `crates/application/src/index/history.rs` and links to the front page in `crates/application/src/index/{rebuild,rendered}.rs` (T032)
- [X] T039 [US2] Implement the facts in `crates/application/src/themes/facts.rs` and what the built-in pages need in `crates/whisper/pages/` (T033, T034)
- [X] T040 [US2] Show the title of the posts page, and its text on the first page, in the theme of `crates/whisper/starters/`, with `crates/whisper/starters/theme/tests/front-page.toml` and a second small site, as a test file shows one site
- [X] T041 [US2] Run the benchmarks: a site without the setting is within the tolerance (SC-010). Record the figures in `specs/032-default-theme/progress.md`

**Checkpoint**: TD-28 is resolved.

---

## Phase 5: User Story 3 - Another look for one part, by adding a file (Priority: P1)

**Goal**: Authors work with file names alone, are told of mistakes, and editors choose offered templates.

**Independent Test**: In a new starter project, add and remove one template for each step of the table.

### Tests

- [X] T042 [P] [US3] Extend `crates/domain/tests/it/theme_hierarchy.rs` for `never` of contracts/library-api.md, and `crates/application/tests/it/theme_check.rs` for each case of the manifest in contracts/configuration.md, with spelling mistakes in the first part, and with templates that must not be reported
- [X] T043 [P] [US3] Extend `crates/domain/tests/it/extension_manifest.rs` for the limits of `data-model.md` `theme::Offers`, and `crates/application/tests/it/theme_answer.rs` for a chosen template: before every name, after `front-page`, not offered, for another kind, and gone after a change of theme
- [X] T044 [P] [US3] Extend `crates/application/tests/it/{content_validate,content_docs,index_codec}.rs` and `crates/whisper/tests/it/validate_content.rs` for `template` in an item's file: each case of contracts/configuration.md, for every kind
- [X] T045 [P] [US3] Write `crates/testkit/src/plain_hierarchy.rs`, a plain reading of the table that shares no code with `domain`, and `crates/application/tests/it/{random_hierarchy,random_hierarchy_timing}.rs`: random sites, themes, and requests, 10,000 of them in the release build (SC-006)
- [X] T046 [P] [US3] Write `crates/whisper/tests/it/hierarchy.rs`: in a starter project, one template added and removed for each step of the table, without a change of code; `whisper theme names`; `X-Whisper-Template` in development only (FR-020), and cut off at its limit; `expect.tried` in both test libraries

### Implementation

- [X] T047 [US3] Implement `never` in `crates/domain/src/theme/hierarchy.rs`, and the problems and warnings in `crates/application/src/themes/check.rs` and `crates/application/src/extensions/templates.rs` (T042)
- [X] T048 [US3] Implement `data-model.md` `theme::Offers` with `Offer.name` and `Offer.kinds` in `crates/domain/src/theme/offers.rs`, and `data-model.md` `extension::Templates.offers` in the manifest, the settings of both languages, and the choice in `crates/application/src/themes/answer.rs` (T043)
- [X] T049 [US3] Implement `data-model.md` `content::Details.template` in `crates/domain/src/content/item.rs`, `crates/application/src/content/{fields,schema,validate,write}.rs`, and `crates/application/src/index/codec.rs`, and the warning against the active theme in `crates/whisper/src/validate.rs` (T044)
- [X] T050 [US3] Implement `whisper theme names` in `crates/whisper/src/theme_names.rs`, the header in `crates/application/src/proposals/trace.rs`, and `expect.tried` in `crates/adapter-config/src/test_file.rs`, `crates/application/src/extensions/trial.rs`, and `crates/sdk-test/src/test.rs` (T046)
- [X] T051 [US3] Add the offered template `landing` to `crates/whisper/starters/theme/templates/` and the settings of both starters, with a page of the test site that uses it (FR-037)

**Checkpoint**: the hierarchy works by file names, and says why.

---

## Phase 6: User Story 4 - Everybody can use the site (Priority: P1)

**Goal**: WCAG 2.2 AA, checked by machine locally and in CI, and by hand as the guide lists.

**Independent Test**: `cargo xtask check --only accessibility`.

### Tests

- [X] T052 [P] [US4] Write `crates/xtask/tests/it/accessibility.rs`: the cache folder on each system; one download for many runs, against a local server; a wrong SHA-256 is refused and nothing is kept; `WHISPER_CHROMIUM`; none to fetch fails with what to install; not applicable on Windows; a planted fault, a page wider than its frame, and a browser that does not end each fail
- [X] T053 [P] [US4] Write `crates/whisper/tests/it/accessibility.rs` without a browser, for every page of the test site: language and marked English words (FR-027), landmarks, one first heading and no gap below it, names of links, fields, and pictures, links that look alike told apart, skip link first, no switch without scripts, nothing that moves by itself; and contrast of every pair of colours in the style, light, dark, and with more contrast (FR-028)

### Implementation

- [X] T054 [US4] Implement the pinned Chromium in `crates/xtask/src/chromium.rs`: build, SHA-256 for each system, cache folder, unpacking to a temporary name and renaming, so that a stopped download leaves nothing half done (R14, T052)
- [X] T055 [US4] Implement the guardrail `accessibility` in `crates/xtask/src/accessibility.rs` and `crates/xtask/src/commands.rs`: the pages of the test site as the server gives them, 320 and 1,280 pixels, light and dark, `axe-core`, at most 60 seconds, `--no-sandbox` only where needed (T052). It first runs `npm ci` where `axe-core` is pinned, as the `tests` guardrail does
- [X] T056 [US4] Mend the templates and styles in `crates/whisper/starters/theme/` until T053 and T055 report nothing. Remember the choice of light or dark in `assets/mode.js`, print legibly, and keep wide content in its own scrolling place that the keyboard reaches
- [X] T057 [US4] Run the guardrail in CI: Linux only, within the present `guardrails` job, with the cache folder of Chromium in the build cache, in `.github/workflows/platform.yml` and `.github/actions/check/action.yml` (R14). No job is added

**Checkpoint**: every page passes, on this machine in Chromium.

---

## Phase 7: User Story 5 - Find more of the site (Priority: P2)

**Goal**: Neighbours, pages above and below, listings, page links, and feeds.

**Independent Test**: From the front page, reach every visible item and a feed by links alone.

### Tests

- [X] T058 [P] [US5] Extend `crates/testkit/src/conformance/index_store.rs` for `around` of contracts/library-api.md: first, last, equal dates, hidden and scheduled neighbours, sticky posts, unknown items, kinds with parents, several segments; and a property test against a sorted list in `crates/adapter-index/tests/it/around.rs`
- [X] T059 [P] [US5] Extend `crates/domain/tests/it/theme_lookup.rs` and `crates/application/tests/it/{theme_lookups,theme_facts}.rs` for the three lookups and `found.first` and `found.last` of contracts/host-interface.md, with their refusals and with hidden items
- [X] T060 [P] [US5] Extend `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/theme-parity/` and `crates/whisper/tests/it/theme_parity.rs` with the calls of contracts/sdk.md
- [X] T061 [P] [US5] Write `crates/whisper/tests/it/default_theme_links.rs`: every link of every page leads to a page; every visible item is reached, with and without a front page setting (SC-007); page links on the first, a middle, and the last page; no link to a search or a feed that is off (FR-024); 404 and 410 (FR-025); a hidden neighbour changes no byte (SC-008)

### Implementation

- [X] T062 [US5] Implement `ContentIndex::around` with `data-model.md` `index::Around` in `crates/application/src/index/ports.rs`, `crates/adapter-index/src/{reader,lists}.rs`, and `crates/testkit/src/fakes/index_store.rs`: two steps in the list by date (T058)
- [X] T063 [US5] Implement `data-model.md` `theme::Lookup.Around`, `theme::Lookup.Listings`, and `Selection::Below` in `crates/domain/src/theme/lookup.rs` and `crates/application/src/themes/lookup.rs`, and the addresses of the first and last page in `crates/application/src/themes/facts.rs` (T059)
- [X] T064 [US5] Implement the calls in `crates/sdk/src/theme/` and `sdk/assemblyscript/assembly/{site,theme}.ts` (T060)
- [X] T065 [US5] Use them in the handlers and templates of `crates/whisper/starters/`: page links, neighbours, parents, pages below, the footer of R9, feeds, search (T061). Run T020 again, as each page now asks more, and T053 and T055

**Checkpoint**: nobody meets a dead end.

---

## Phase 8: User Story 6 - Start a theme from the default one (Priority: P2)

**Goal**: The starter is the default theme.

**Independent Test**: A new project in each language, built unchanged, shows the pages of the default theme.

### Tests

- [X] T066 [P] [US6] Extend `crates/whisper/tests/it/{starter,theme_starter}.rs` and `crates/application/tests/it/extension_starter.rs`: a project in each language passes its own tests, asks for every page kind and every step of the hierarchy, and gives the pages of the default theme, byte for byte, but for its name (FR-029, FR-030, SC-009)
- [X] T067 [P] [US6] Write `crates/whisper/tests/it/default_theme_docs.rs`, which runs the examples of `docs/guide/default-theme.md` and the hierarchy in `docs/guide/themes.md`, and compares the table there with `domain`

### Implementation

- [X] T068 [US6] Complete `crates/whisper/starters/theme/tests/pages.toml` and both starters' own tests for every step of the hierarchy (T066)
- [X] T069 [US6] Write `docs/guide/default-theme.md` for owners: a new site, a site that exists, a new version, front page, trust and how to take it back, a lost key (R-40), and the list of checks by hand with who, when, and with what (FR-026)
- [X] T070 [US6] Update `docs/guide/{themes,templates}.md` for authors: the table, names from WordPress, other scripts, terms below others, offers, `theme names`, lookups, facts, and what is new for who changed the former starter (FR-031, T067)

**Checkpoint**: all stories work.

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T071 [P] Update `docs/guide/{configuration,content,policy,extensions,usage}.md`, `docs/changelog.md`, and `docs/schemas/`
- [X] T072 [P] Update `docs/contributing/engineering-standards.md`: the guardrail `accessibility`, Chromium's cache folder and how to change the build, `WHISPER_CHROMIUM`, `cargo xtask default-theme`, and what has to be signed again when. No rule is weakened
- [X] T073 [P] Update `docs/arc42/09_architecture_decisions.md` with AD-130 to AD-134, their rows in the summary table, and a note at AD-075
- [X] T074 [P] Update `docs/arc42/11_risks_and_technical_debt.md`: R-40, TD-60, TD-61, and TD-28 as resolved
- [X] T075 [P] Update `docs/arc42/` 03, 05, 06 (§6.3, §6.9), 08 (§8.2, §8.7, §8.13, §8.14), 10, and 12. Regenerate the diagrams if the model changed
- [X] T076 Run quickstart.md 1 to 5. Record what was found in `specs/032-default-theme/progress.md`
- [X] T077 Reach 100 % coverage with `cargo llvm-cov clean --workspace` and `cargo xtask check --except timing benchmarks`, through contract tests in the crates' `tests/it/`
- [X] T078 Check each item of spec.md, FR-001 to FR-037 and SC-001 to SC-010, against the tests named below. List in `specs/032-default-theme/progress.md` what only people can check: quickstart.md 6 to 8
- [X] T079 Build the finished package with `cargo xtask default-theme build` into `crates/whisper/default-theme/`, and give the user the one command that signs it
- [X] T080 **By the user**: sign `crates/whisper/default-theme/files.sha256` with the project's own key, and put its public half into `crates/whisper/default-theme/publisher.pub`. Then T016 and `cargo xtask default-theme check` pass, which no throwaway key does
- [X] T081 [P] Look in the change for private halves of keys, in `crates/whisper/default-theme/` and everywhere else: there are none
- [X] T082 Measure how long the Linux `guardrails` job would take with `accessibility`, in the Linux container of this machine, and record it in `specs/032-default-theme/progress.md` (R17)
- [X] T083 Run `default_theme_timing`, `random_hierarchy_timing`, `serve_timing`, and `theme_timing` in a release build, one after another, and compare with T001 in `specs/032-default-theme/progress.md`

---

## Dependencies

- Phase 1 → Phase 2 → everything else.
- **US1** needs only the foundation. **US2** and **US3** need the foundation; T040 and T051 also need T022.
- **US4** needs T022. It runs again after US5, as that changes templates: T065 is done when T053 and T055 still report nothing.
- **US5** needs T022; T061 with a front page setting needs US2.
- **US6** needs US1 to US5, as the starter is finished with them.
- After each change of templates, styles, or manifest: `cargo xtask default-theme build` and the throwaway key, until T080.
- T079 needs every change of the theme. T080 needs T079 and the user. T077 is repeated after T080, as the package has changed.

## Coverage of the Spec

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001, FR-005, FR-008 | T014, T015 | T022 |
| FR-002 | T016 | T025, T026 |
| FR-003 | T019 | T029 |
| FR-004 | T018, T019 | T028 |
| FR-006 | T015, T052, T053 | T022, T055, T056 |
| FR-007 | T053 | T056 |
| FR-009 | T031 | T035, T036 |
| FR-010, FR-011, FR-012, FR-013 | T030, T032, T034 | T037, T038 |
| FR-014 | T031, T034 | T036 |
| FR-015 | T033, T034 | T039 |
| FR-016, FR-018 | T004, T007, T045 | T009, T012 |
| FR-017 | T007, T046 | T012 |
| FR-019 | T042 | T047 |
| FR-020 | T046 | T050 |
| FR-021 | T004, T007 | T009, T012 |
| FR-022 | T059, T061 | T063, T065 |
| FR-023 | T058, T059 | T062, T063 |
| FR-024, FR-025 | T061 | T065 |
| FR-026 | T052, T053, by hand | T055, T056, T057, T069 |
| FR-027, FR-028 | T053 | T022, T056 |
| FR-029, FR-030 | T016, T066 | T024, T068 |
| FR-031 | T067 | T069, T070 |
| FR-032 | T018, T019 | T028, T029 |
| FR-033 | T017, T018, T019 | T027, T028, T029 |
| FR-034 | T016, T019 | T028 |
| FR-035, FR-036 | T043, T044 | T048, T049 |
| FR-037 | T046 | T051 |
| SC-001, SC-005 | by hand, quickstart.md 6 and 7 | T069, T070 |
| SC-002 | T020 | T023 |
| SC-003 | T052, T053, by hand | T055, T056 |
| SC-004 | T015 | T022 |
| SC-006 | T045 | T009 |
| SC-007 | T061 | T065 |
| SC-008 | T034, T058, T061 | T037, T062 |
| SC-009 | T016, T066 | T022, T068 |
| SC-010 | T041, T083 | T037 |

## Parallel Examples

- Foundation: T004 to T008 together. US1: T014 to T021. US2: T030 to T034. US3: T042 to T046.
- US4: T052 and T053. US5: T058 to T061. US6: T066 and T067. Polish: T071 to T075.

## Implementation Strategy

1. **MVP**: phases 1 to 3: a new site has the default theme.
2. **Owners and authors**: US2 and US3. **Everybody**: US4. **Finished**: US5 and US6.
3. Speed is measured at T023, before most is built on the theme.
4. Everything goes into one pull request, as the feature is finished in one commit and one CI run. T080 comes before it.
