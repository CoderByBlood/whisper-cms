---

description: "Tasks for feature 089: Repairs to pages and feeds"
---

# Tasks: Repairs to Pages and Feeds

**Input**: Design documents from `/specs/089-page-feed-repairs/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story. P1: US1 to US3; P2: US4 to US6.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Limits**: if a timing test or a benchmark fails, the code is made faster. A limit, tolerance, amount, or number of readers or rounds is changed only after asking the user, with the numbers.
- **Time in tests**: measured only in modules `*_timing`, one at a time, in a release build.
- **Same results**: the present tests of the guard, of cleaning, of feeds, and of the index pass unchanged, but where a contract of this feature says otherwise. A test that has to change is named in progress.md with the reason.
- **Citing rules**: as `data-model.md` `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new dependency of the product, `dyn`, or `unsafe`.** An index of an older schema is made anew; no code reads it.

---

## Phase 1: Setup

- [X] T001 Show what passing timing tests print: `success-output = "final"` in the profile `timing` of `.config/nextest.toml`, and print the seconds of both sites in `taxonomies_are_quick` in `crates/whisper/tests/it/index_timing.rs`; nothing else in the two files changes (R13)
- [X] T002 Record the base on the commit before, in a release build, each measured five times in turn: `feeds_timing::feeds_that_a_plugin_adds_to_are_answered_within_the_bound`, the seconds and the ratio of `index_timing::ten_thousand_posts_are_rebuilt_and_looked_up_within_the_bounds`, and compiling a hundred templates in `crates/adapter-templates/tests/it/templates_timing.rs`. Write the figures into `specs/089-page-feed-repairs/research.md`, new section R15
- [X] T003 Keep every page of the default theme, of the example themes, and of the guide's examples, as the commit before writes them, outside the repository, with a script that writes them again and compares; describe it in `specs/089-page-feed-repairs/quickstart.md`, item 8
- [X] T004 [P] Remove `crates/xtask/tests/it/doc_engine.rs` and its line in `crates/xtask/tests/it/main.rs`; no document but `docs/features.md`, where it is part of this feature's description, mentions the check (FR-022)

---

## Phase 2: Foundational

**Purpose**: What the tests of several stories need

- [X] T005 Move `crates/adapter-markup/tests/it/tree.rs` to `crates/testkit/src/tree.rs`, with `html5ever` as a dependency of `testkit` in `crates/testkit/Cargo.toml`; the tests of `adapter-markup` use it from there, and `cargo xtask check --only dependency-graph deny source-rules` passes
- [X] T006 [P] Contract tests of the names of HTMX in `crates/domain/tests/it/html.rs`: every name of [library-api.md](contracts/library-api.md) with and without `data-`, names that only look like them (`hx-only`, `data-on`, `hx-valsx`), and `AttributeName::parse` for those with code and those with an address
- [X] T007 `HtmxUse` and `htmx_use` in `crates/domain/src/html/names.rs`, used by `AttributeName::parse` (data-model.md, `HtmxUse`; R7)

**Checkpoint**: No behavior of a theme or a page has changed yet

---

## Phase 3: User Story 1 - A value never becomes code (Priority: P1) 🎯 MVP

**Goal**: The guard reads a template as browsers read its page, and refuses what they could read in two ways

**Independent Test**: `cargo nextest run -p adapter-templates`, with the table of all cases and the rough random templates

### Contract tests for User Story 1 (MANDATORY) ⚠️

- [X] T008 [P] [US1] A table of all 26 cases of R1 with code, line, column, and advice in the new `crates/adapter-templates/tests/it/gaps.rs`; those that every engine must refuse also in `crates/testkit/src/conformance/template_engine.rs`
- [X] T009 [US1] A table of what stays possible in `crates/adapter-templates/tests/it/gaps.rs`: each line of *What stays possible* in [templates.md](contracts/templates.md), and the edge cases of spec.md, with the page that each gives
- [X] T010 [P] [US1] Names in branches in `crates/adapter-templates/tests/it/language.rs`: `if` with and without `else`, `for`, `with`, and `block` that begin or end inside a name, with and without a value, and a name split several times (FR-001, FR-002)
- [X] T011 [US1] `super()` in `crates/adapter-templates/tests/it/language.rs`: nested in the same and in another place, over three levels, in a block that the layout does not have, and in a child theme with `parent:` (FR-003)
- [X] T012 [P] [US1] The four states of an address and all their transitions in `crates/adapter-templates/tests/it/escaping.rs`: values, letters, references in every notation, branches that join each pair of states, spaces and line breaks in a scheme, and `srcset` (data-model.md, *State of the guard*, address; FR-006)
- [X] T013 [US1] `<meta>` in `crates/adapter-templates/tests/it/escaping.rs`: `http-equiv` before and after `content`, as a value, in capitals, with another known word, in a branch; and `name="description"` (FR-007)
- [X] T014 [US1] `random_templates::rough(seed)` in `crates/testkit/src/random_templates.rs`, with its doctest and its own tests in `crates/testkit/tests/it/`: pieces, markers, and the count of accepted templates (R14)
- [X] T015 [US1] `crates/adapter-templates/tests/it/rough.rs`: 10,000 rough templates against the tree of `testkit`, where each marker must be in a harmless place, and at least a tenth is accepted; 100,000 more in `crates/adapter-templates/tests/it/templates_timing.rs`, beside the present million (SC-002)

### Implementation for User Story 1

- [X] T016 [US1] Names: `crates/adapter-templates/src/analyse.rs` normalizes only at what shows or branches, and `crates/adapter-templates/src/html.rs` gets *a name ended here* with its problem (data-model.md, *State of the guard*, place in the HTML; R2)
- [X] T017 [US1] `super()` in `crates/adapter-templates/src/analyse.rs`: compared with the layout's block at every depth (R3)
- [X] T018 [US1] The three states of a script in `crates/adapter-templates/src/html.rs` (data-model.md, *State of the guard*, script; R4)
- [X] T019 [US1] Drawings, formulas, and choices in `crates/adapter-templates/src/html.rs`: open elements, *uncertain* with its cause and line, and the end of the part (data-model.md, *State of the guard*, drawing and uncertain; R5)
- [X] T020 [US1] Addresses in `crates/adapter-templates/src/html.rs` and `crates/adapter-templates/src/escape.rs`: start, open, settled, forbidden, also for each address of `srcset`; `{{ base }}&amp;x` stays (data-model.md, *State of the guard*, address; R6)
- [X] T021 [US1] Refreshes in `crates/adapter-templates/src/html.rs` (data-model.md, *State of the guard*, `<meta>`; R7)
- [X] T022 [US1] If T015 finds a template that is read otherwise, add it to the table of T008, repair the guard, and note it in R1; repeat with other seeds until 1,000,000 templates in a release build find none
- [X] T023 [US1] Compile a hundred templates again as in T002: at most a tenth longer (SC-007). Write the figure into R15

**Checkpoint**: All present tests of templates, themes, and components pass, and the pages of T003 are the same (SC-003)

---

## Phase 4: User Story 2 - A theme with HTMX is as safe as any other (Priority: P1)

**Goal**: The guard knows which attributes HTMX runs and which hold an address

**Independent Test**: Each attribute in a template, with and without `data-`, in small letters and capitals

### Contract tests for User Story 2 (MANDATORY) ⚠️

- [X] T024 [P] [US2] Each name of the contract in a template in the new `crates/adapter-templates/tests/it/htmx.rs`: with a value that is code, with addresses that are good and bad, in two parts, `hx-push-url="true"`, and without a value (FR-009 to FR-011)
- [X] T025 [P] [US2] `[html]` with `hx-vals` and `data-hx-on--load` in `crates/application/tests/it/html_config.rs`: refused with file, line, and reason; `hx-target` is permitted (FR-013)

### Implementation for User Story 2

- [X] T026 [US2] `holds` in `crates/adapter-templates/src/html.rs` asks `domain::html::htmx_use`, with the advice of [templates.md](contracts/templates.md)

**Checkpoint**: US1 and US2 together keep the promise of the guard

---

## Phase 5: User Story 3 - Cleaned HTML is read as browsers read it (Priority: P1)

**Goal**: Nothing hides a tag from the first look at HTML

**Independent Test**: `cargo nextest run -p adapter-markup`

### Contract tests for User Story 3 (MANDATORY) ⚠️

- [X] T027 [P] [US3] In `crates/adapter-markup/tests/it/attacks.rs`: a tag with too many attributes after each end of a comment (`-->`, `--!>`, `<!-->`, `<!--->`, and `<!--!>`, which is none), after `</"<!-- >`, after a script with a script in a comment, and after `</stylesheet>` in a `<style>`; each is refused as without what is before it, in content and in an insertion (FR-014, FR-015)
- [X] T028 [P] [US3] A comment that never ends: refused in `crates/testkit/src/conformance/insertion_markup.rs`; in content as before, in `crates/adapter-markup/tests/it/markdown.rs`; and in `crates/whisper/tests/it/proposals_hostile.rs` the page is the same as without the insertion (FR-016)
- [X] T029 [P] [US3] A property in `crates/adapter-markup/tests/it/agreement.rs`: random HTML of dangerous pieces with tags of over 100 attributes is never let through when the tokenizer of `html5ever` finds such a tag (R8)
- [X] T030 [P] [US3] The three attacks of R8 as patterns in `crates/adapter-markup/tests/it/complexity_timing.rs` (FR-017)

### Implementation for User Story 3

- [X] T031 [US3] `scan`, `content_end`, and the open comment in `crates/adapter-markup/src/tags.rs` (data-model.md, `Scan`; R8). The other readers of HTML in `crates/domain/src/html/` get cleaned HTML without comments, and `crates/domain/src/component/form/read.rs` refuses every comment, so they stay (FR-014)
- [X] T032 [US3] `snippet` in `crates/adapter-markup/src/insertion.rs` refuses an open comment

**Checkpoint**: The HTML of the published examples is the same, as `crates/adapter-markup/tests/it/schema_version.rs` checks

---

## Phase 6: User Story 4 - An update also repairs what was cleaned before (Priority: P2)

**Goal**: An index is used only by the version that built it

**Independent Test**: A start with an index of another program builds it once and says why; the next start uses it

### Contract tests for User Story 4 (MANDATORY) ⚠️

- [X] T033 [P] [US4] The record with `IndexBuild.program` in `crates/application/tests/it/index_codec.rs` and in the suite `crates/testkit/src/conformance/index_store.rs`, which `adapter-index` and the fake run (data-model.md, `IndexBuild.program`)
- [X] T034 [P] [US4] `ListError::OtherProgram` before every other difference, for content, terms, types, search, and regions, in `crates/application/tests/it/{content_list,taxonomy_list,type_list,search_page,region_review}.rs`
- [X] T035 [P] [US4] `IndexUse::Renewed` in `crates/application/tests/it/serving_start.rs`: an index of an older and a newer program, of another schema, none, a damaged one, and one of the same program; a start that was stopped in between builds again (FR-018)
- [X] T036 [P] [US4] `crates/application/tests/it/index_update.rs`: an index of another program is never brought up to date from its records
- [X] T037 [P] [US4] `crates/whisper/tests/it/index_renewed.rs`, new: the report as text and JSON, the second start, `whisper content list`, and a swap (SC-004; [templates.md](contracts/templates.md), *A start after an update*)

### Implementation for User Story 4

- [X] T038 [US4] `PROGRAM`, `IndexBuild.program` (data-model.md, `IndexBuild.program`), schema version 20, and the record in `crates/application/src/index/{ports,codec,rebuild}.rs`; every place that makes an `IndexBuild` in tests and in `testkit`; the version in `crates/adapter-markup/tests/it/schema_version.rs`
- [X] T039 [US4] `ListError::OtherProgram` in `same_build` in `crates/application/src/visibility/list.rs`, and what terms and types make of it (R9)
- [X] T040 [US4] `IndexUse::Renewed` (data-model.md, `IndexUse`) in `crates/application/src/serving/start.rs`, and its words in `crates/whisper/src/{announce,choose,swap}.rs`

**Checkpoint**: All tests of starts, swaps, and live content pass

---

## Phase 7: User Story 5 - A feed of a large manual costs little (Priority: P2)

**Goal**: A feed reads the full text only of its entries

**Independent Test**: The fake counts the full texts that it gives

### Contract tests for User Story 5 (MANDATORY) ⚠️

- [X] T041 [US5] The fake in `crates/testkit/src/fakes/index_store.rs` counts full texts; tests in `crates/application/tests/it/feed_entries.rs`: content with parents, by date, and both together read as many as they show; hidden and undated ones and equal dates as before (FR-019)
- [X] T042 [US5] A property in `crates/application/tests/it/feed_entries.rs`: for random sites with several kinds, the entries are those of a plain comparison of all items
- [X] T043 [P] [US5] The feed of 10,000 pages with parents for 50 readers in `crates/whisper/tests/it/feeds_timing.rs`, with the limit of 50 ms (SC-005)

### Implementation for User Story 5

- [X] T044 [US5] `Visitors::entries` in `crates/application/src/visibility.rs` (R10). If T043 is over its limit, keep the ids and dates as R10 says

**Checkpoint**: `crates/whisper/tests/it/random_feeds.rs` and the tests of feeds pass unchanged

---

## Phase 8: User Story 6 - Two speeds keep a margin (Priority: P2)

**Goal**: At most 40 ms and 16 % on CI

**Independent Test**: The two timing tests, unchanged, five times in turn with the base of T002

### Contract tests for User Story 6 (MANDATORY) ⚠️

- [X] T045 [P] [US6] See that present tests would notice a change of what is given, and add what is missing: escaping of every special character at the start, in the middle, and at the end in `crates/adapter-templates/tests/it/escaping.rs`; the check of what was added against the check of the whole feed in `crates/adapter-markup/tests/it/random_feed_answers.rs`; names of terms and those above them, and the order of archives with equal dates and sticky items, in `crates/testkit/src/conformance/{index_search,index_store}.rs`

### Implementation for User Story 6

Each measure is measured as in T002 before the next one begins. One that saves nothing is taken back, and R15 says so.

- [X] T046 [US6] Feeds: read an item once and hand its text on without a copy, in `crates/application/src/feeds/make.rs` and `crates/adapter-index/src/lists.rs` (R11, 1)
- [X] T047 [US6] Feeds: escaping in one pass in `crates/adapter-templates/src/escape.rs` and `escape_xml` in `crates/domain/src/feed/values.rs` (R11, 2)
- [X] T048 [US6] Feeds: check again only what was added, in `crates/application/src/feeds/insert.rs` and `crates/adapter-markup/src/feed/`, without a rule less (R11, 3 and 4)
- [X] T049 [US6] Index: the names of a term once, in `crates/application/src/index/words.rs` (R12, 1)
- [X] T050 [US6] Index: the keys of a term once, and entries without copies, in `crates/adapter-index/src/{rebuild,layout}.rs` (R12, 2)
- [X] T051 [US6] Index: shorter keys of archives in `crates/adapter-index/src/{layout,lists}.rs`, only if T049 and T050 do not reach 7 % here (R12, 3)
- [X] T052 [US6] Measure both again five times in turn with the base, and write the figures into R15 with what they let expect of CI. If the added time or the time of a feed has not fallen, stop and show the user the numbers

**Checkpoint**: The tests that compare feeds and indexes byte for byte pass, and no limit, amount, or round of a test has changed (FR-021)

---

## Phase 9: Verification & Cross-Cutting Concerns

- [X] T053 [P] `docs/guide/templates.md`: the new rules and advice, HTMX, what stays possible, that other frameworks are not known; `docs/guide/themes.md` and `docs/guide/configuration.md`: `[html]` and HTMX; `docs/guide/usage.md`: a start after an update. The tests of the guide's examples cover the new ones (FR-012)
- [X] T054 [P] `docs/changelog.md`: what is refused now, and what to write instead; the longer first start
- [X] T055 [P] `docs/arc42/`: 05, 06, and 08 for the guard, the index, and feeds; 09 with AD-188 and AD-189, and AD-085 pointing to the first; 11 with R-28 and the new debt about JSON in `hx-vals`
- [X] T056 Compare the pages of T003, those of the guide's examples included (SC-003), and do quickstart.md 1 to 8; open the cases of T008 that the guard now accepts or shows harmlessly in Chromium
- [X] T057 Remove code that no contract reaches (Principle XVII), and read the whole change once for limits that were changed by mistake (FR-021)
- [X] T058 `cargo llvm-cov clean --workspace`, then `cargo xtask check --except timing benchmarks`; then in a release build, one at a time, the timing tests of quickstart.md 6. Write into R15 how many seconds the new tests of T015, T029, T030, and T043 take; if they add more than 30 s to a job of CI, make them quicker without a smaller amount

---

## Dependencies & Execution Order

- **Setup** first; T002 and T003 before any change of behavior.
- **Foundational**: T005 before T015 and T029; T006 before T007; T007 before T025 and T026.
- **US1**: tests T008 to T015, then T016 to T021 one after the other, as they change the same files; then T022 and T023.
- **US2** after US1, as `holds` and addresses are then in their new form.
- **US3**, **US4**, and **US5** depend on no other story. T038 comes before T039 and T040, and after T031, so that the schema version is raised once.
- **US6** after US1 (escaping), US4 (schema version), and US5 (`entries`).
- **Verification** last.

## Requirements and Tasks

| Requirement | Tests | Implementation |
| --- | --- | --- |
| FR-001, FR-002 | T008 to T010 | T016 |
| FR-003 | T008, T011 | T017 |
| FR-004 | T008 | T018 |
| FR-005 | T008, T009, T015 | T019 |
| FR-006 | T008, T012 | T020 |
| FR-007 | T008, T013 | T021 |
| FR-008 | T014, T015 | T016 to T022 |
| FR-009 to FR-011 | T006, T024 | T007, T026 |
| FR-012 | T008, T010, T024 | T016 to T021, T026, T053 |
| FR-013 | T006, T025 | T007 |
| FR-014, FR-015 | T027, T029 | T031 |
| FR-016 | T028 | T031, T032 |
| FR-017 | T029, T030 | T031 |
| FR-018 | T033 to T037 | T038 to T040 |
| FR-019 | T041, T042 | T044 |
| FR-020 | T045, T052 | T046 to T051 |
| FR-021 | T057 | T001 |
| FR-022 | – | T004 |
| SC-001 | T008, T012, T013, T024 | – |
| SC-002 | T015, T022 | – |
| SC-003 | T003, T056 | – |
| SC-004 | T037 | – |
| SC-005 | T041, T043 | T044 |
| SC-006 | T001, T002, T052, and the five runs on the pull request before the merge | T046 to T051 |
| SC-007 | T002, T023 | – |

## Parallel Examples

- US1: T008, T010, and T012 together, each followed by the one after it, which changes the same file.
- US3: T027 to T030. US4: T033 to T037. Verification: T053 to T055.

## Implementation Strategy

1. **MVP**: US1 and US2, which keep the promise of the guard; US3 beside them.
2. US4 makes sure that the repairs of cleaning reach every site.
3. US5 and US6 last, measured against T002.
4. Everything goes into one pull request, with the two commits that are on the branch already.
5. **Condition for the merge** (SC-006): five runs of the timing part on the pull request, one after the other, show at most 40 ms and 16 %. If one does not, the user gets the numbers before anything else happens.
