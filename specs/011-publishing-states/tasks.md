---

description: "Tasks for feature 011: Publishing states and scheduling"
---

# Tasks: Publishing States and Scheduling

**Input**: Design documents from `/specs/011-publishing-states/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US5 in spec.md): US1 and US2 (P1), US3 and
US4 (P2), US5 (P3). The statuses, the visibility rule, the index changes, and the fake are
foundational, because every story needs them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module (one test binary per crate), or doctests;
  no `#[cfg(test)]` in `src/`. Tests that capture telemetry with `testkit::telemetry::capture` are
  in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry
  an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included (`source-rules`).
- **Coverage:** every platform reaches 100 % on its own; a `?` whose error only one platform's tests
  can cause is written with combinators; in generic code, one instantiation runs every path; run
  `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

No setup: the feature adds no crate, dependency, or store (plan, Constitution Check rows 3, 5, 6).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The four statuses, the visibility rule, the index's `visible_from` and new queries,
and the fake and conformance suite that every story builds on

- [X] T001 [P] Write contract tests in `crates/domain/tests/it/content_values.rs` for `data-model.md` `ContentStatus` (the four names, `as_str`, a refused name listing the allowed values, the mapping to `policy::Status`), `Post::new` and `Page::new` (`InvalidValue::StatusNeedsDate` for each status that needs a date, and none for the others).
- [X] T002 Implement `data-model.md` `ContentStatus`, `Post::new`, and `Page::new` (T001) in `crates/domain/src/content/item.rs` and `crates/domain/src/configuration/invalid.rs` (research R6): add `Scheduled` and `Private`, remove `Status { later }`'s field, replace `PublishedWithoutDate` with `StatusNeedsDate { status }`, make `Page::new` fallible; update every caller (`crates/adapter-config/src/content.rs`, `crates/testkit/src/content.rs`, `crates/application/src/index/codec.rs`) until T001 and the workspace's existing tests pass.
- [X] T003 [P] Extend the defect catalogue `crates/adapter-config/tests/it/content_defects.rs` and `crates/application/tests/it/content_validate.rs`: `scheduled` and `private` are accepted; an unknown status is an `invalid-value` problem listing the four; a scheduled post or page, or a private post, without `date` is a `missing-setting` problem on `date` that names the status (research R6); `crates/application/tests/it/content_docs.rs` keeps docs/guide/content.md's field tables equal to the schema.
- [X] T004 Implement T003's problems and help in `crates/application/src/content/validate.rs` and the field summaries in `crates/application/src/content/schema.rs` and docs/guide/content.md, until T003 passes.
- [X] T005 [P] Write `crates/domain/tests/it/visibility.rs` (and add it to `crates/domain/tests/it/main.rs`) for `data-model.md` `VisibleFrom` and `Sticky`: `of` for every status, kind, and date; `at` at the exact instant, one nanosecond before, and after; `later` as a property (associative, commutative, `Always` is the identity, `Never` absorbs, `From` takes the later instant) and equal to `max` under `Ord`; `instant` (SC-001).
- [X] T006 Implement `data-model.md` `VisibleFrom` and `Sticky` in `crates/domain/src/content/visibility.rs` (declared and exported in `crates/domain/src/content.rs`) until T005 passes.
- [X] T007 Add `data-model.md` `IndexedItem.visible_from`, `INDEX_SCHEMA_VERSION` = 2, and the methods `ContentIndex::visible_posts` and `ContentIndex::next_change` (contracts/library-api.md) to `crates/application/src/index/ports.rs`.
- [X] T008 [P] Extend `crates/application/tests/it/index_codec.rs`: `visible_from` round-trips for every variant; a record whose `visible_from` disagrees with its item's own status and date decodes to `IndexError::Damaged` (research R7); the existing property tests generate `visible_from` too.
- [X] T009 Encode and decode `data-model.md` `IndexedItem.visible_from` in `crates/application/src/index/codec.rs` until T008 passes.
- [X] T010 [P] Extend `crates/application/tests/it/index_rebuild.rs`: `rebuild_index` puts each item with the `visible_from` of research R1, including a page under a draft page (`Never`), a page under a later-scheduled page (the later instant), and a published page without a date under a top page that has one.
- [X] T011 Implement T010 in `crates/application/src/index/rebuild.rs`: work out every item's `data-model.md` `IndexedItem.visible_from` from the checked content set, parents before children, with a pure helper, until T010 passes.
- [X] T012 [P] Extend `crates/testkit/src/content.rs` `sample_indexed_items()` with an item of every status, sticky and plain posts, scheduled posts and pages, and a page under a draft page; extend the conformance suite `crates/testkit/src/conformance/index_store.rs` with the rules of contracts/library-api.md `ContentIndex::visible_posts` and `ContentIndex::next_change`, each checked against a reference computed from `get` over every item, for the samples and for generated items and moments (each `Sticky` filter, the exact instant, consecutive pages without repeats or gaps, `Never` items in no answer, while `get` and `posts_newest_first` still return every item whatever its status, FR-011).
- [X] T013 Implement the two methods in `FakeIndexStore` (`crates/testkit/src/fakes/index_store.rs`) and run the suite against it and against new broken fakes that each break one rule (one ignores the moment, one mixes sticky posts into `Sticky::Not`, one counts the moment itself as "after" in `next_change`) in `crates/testkit/tests/it/index_conformance.rs`, until the fake passes and every broken fake fails.
- [X] T014 Implement the three tables of research R4 and the two queries in `crates/adapter-index/src/tables.rs`, `crates/adapter-index/src/rebuild.rs`, and `crates/adapter-index/src/reader.rs`, until the suite passes in `crates/adapter-index/tests/it/conformance.rs`; extend `crates/adapter-index/tests/it/files.rs` so that an index written with schema version 1 is reported `Stale`.

**Checkpoint**: every item carries its `visible_from`, and both index implementations answer the
new queries alike.

---

## Phase 3: User Story 1 - Visitors see only what is live (Priority: P1) 🎯 MVP

**Goal**: Drafts, and pages under hidden pages, are in no visitor listing and answered as missing.

**Independent Test**: Build an index of draft and published items with `FakeIndexStore` and check
every `Visitors` query at a moment (spec US1 scenarios 1–4).

### Contract tests for User Story 1 (MANDATORY) ⚠️

- [X] T015 [P] [US1] Write `crates/application/tests/it/visibility.rs` (and add it to `crates/application/tests/it/main.rs`) for contracts/library-api.md `Visitors::posts`, `post_by_slug`, `page_by_slug`, and `children`: exactly the visible posts newest first; a draft's slug answered exactly as an unknown slug (SC-004); a published page under a draft page hidden from lookup and from `children`. That `RedbIndex` answers the underlying queries alike is checked by the conformance suite (T014), not here: `application` never depends on an adapter.

### Implementation for User Story 1

- [X] T016 [US1] Implement `Visitors::new`, `moment`, `posts`, `post_by_slug`, `page_by_slug`, and `children` in `crates/application/src/visibility.rs` (research R5) until T015 passes.

**Checkpoint**: later features have the visitor lookups.

---

## Phase 4: User Story 2 - Scheduling a post for later (Priority: P1)

**Goal**: Scheduled items, and published items dated in the future, appear at their instant, and
the next change can be asked for; answers are reproducible.

**Independent Test**: Ask `Visitors` one nanosecond before, at, and after a scheduled instant, and
ask for the next change (spec US2 scenarios 1–5).

### Contract tests for User Story 2 (MANDATORY) ⚠️

- [X] T017 [P] [US2] Extend `crates/application/tests/it/visibility.rs`: a scheduled post and a future-dated published post hidden one nanosecond before their instant and visible at and after it, in date order among the others; several items scheduled for one instant appear together; `Visitors::next_change` gives the earliest later instant or `None`; repeated queries at one moment give identical answers (a property, SC-002).
- [X] T018 [P] [US2] Extend `crates/whisper/tests/it/validate_content.rs`: `whisper validate` reports a scheduled post without `date` as `missing-setting` naming the status, and accepts a scheduled post whose date has passed (FR-003).
- [X] T019 [P] [US2] Extend `crates/application/tests/it/index_snapshot.rs` for `snapshot`: it includes `visible_posts` (each `Sticky` filter) and `next_change` at every item's `From` instant and one nanosecond before it, and differs when one item's date changes.

### Implementation for User Story 2

- [X] T020 [US2] Implement `Visitors::next_change` in `crates/application/src/visibility.rs` until T017 passes, and fix whatever T018 finds.
- [X] T021 [US2] Extend `snapshot` in `crates/application/src/index/snapshot.rs` until T019 passes, then run `crates/whisper/tests/it/index_equivalence.rs` (the merge gate) and fix any difference between starting states.

**Checkpoint**: scheduling works and the equivalence gate covers it.

---

## Phase 5: User Story 3 - Private items (Priority: P2)

**Goal**: Private posts and pages are never seen by visitors, and private posts need a date.

**Independent Test**: Build an index with private items and check every `Visitors` query, and
validate a private post without a date (spec US3 scenarios 1–3).

### Contract tests for User Story 3 (MANDATORY) ⚠️

- [X] T022 [P] [US3] Extend `crates/application/tests/it/visibility.rs`: a private post and a private page, and a page under a private page, are in no listing, no `children`, and no `next_change`, and are answered as missing at every moment.
- [X] T023 [P] [US3] Extend `crates/whisper/tests/it/validate_content.rs`: a private post without `date` is reported as `missing-setting` naming the status; a private page without one is valid.

### Implementation for User Story 3

- [X] T024 [US3] Fix anything T022 and T023 find in `crates/domain/src/content/visibility.rs`, `crates/application/src/visibility.rs`, or `crates/adapter-config/src/content.rs` until they pass.

**Checkpoint**: every status behaves as data-model.md `ContentStatus` says.

---

## Phase 6: User Story 4 - Sticky posts stay on top (Priority: P2)

**Goal**: The latest-posts listing puts visible sticky posts first, with exact paging.

**Independent Test**: List sticky and plain posts through `Visitors::latest_posts` and page through
them (spec US4 scenarios 1–3).

### Contract tests for User Story 4 (MANDATORY) ⚠️

- [X] T025 [P] [US4] Extend `crates/application/tests/it/visibility.rs` for contracts/library-api.md `Visitors::latest_posts`: sticky posts first, newest first, then the others newest first; a sticky draft or a sticky post scheduled for later is not listed; as a property over generated posts, offsets, and limits, consecutive pages concatenate to the whole listing with no repeat or gap, including pages that straddle the last sticky post (FR-009, SC-005); `Visitors::posts` keeps plain date order.

### Implementation for User Story 4

- [X] T026 [US4] Implement `Visitors::latest_posts` in `crates/application/src/visibility.rs` (research R5) until T025 passes.

**Checkpoint**: every visitor query of FR-007 and FR-008 exists.

---

## Phase 7: User Story 5 - Checking what is live (Priority: P3)

**Goal**: `whisper content list` shows every item's status and visibility at a moment, and the
next change.

**Independent Test**: Run the command at fixed moments on a site with every status and compare its
output (spec US5 scenarios 1–4).

### Contract tests for User Story 5 (MANDATORY) ⚠️

- [X] T027 [P] [US5] Write `crates/application/tests/it/content_list.rs` (and add it to `main.rs`) for contracts/library-api.md `list_content`: data-model.md `ContentListing` fields for a sample index at a moment (posts newest first, pages depth first by slug, `visible`, `next_change`); `ListError::OtherCommit`, `ListError::OtherTimeZone`, and `ListError::Index` for a missing, stale, and damaged index.
- [X] T028 [P] [US5] Extend `crates/application/tests/index_telemetry.rs` (a capture binary of its own): `list_content` runs in the span `whisper.content.list` with `commit`, `moment`, `posts`, and `pages`, and records no title, body, or path (research R9).
- [X] T029 [P] [US5] Write `crates/whisper/tests/it/content_list.rs` (and add it to `main.rs`) for contracts/whisper-cli.md: human and JSON output on a site with every status at fixed `--at` moments, before, at, and after a scheduled instant; each `--at` form, and a local time without an offset read in the site's time zone; a moment that cannot be read (2); each refusal with its reason, message, fix, and exit status (no repository 66, nothing checked out, no index, stale, damaged, other commit, other time zone 65, in use 75, invalid settings 78) (SC-006).

### Implementation for User Story 5

- [X] T030 [US5] Implement `list_content`, `data-model.md` `ContentListing` (with `ListedItem`) and `ListError` in `crates/application/src/visibility/list.rs` (the span in a non-generic helper) until T027 and T028 pass.
- [X] T031 [US5] Implement `whisper content list` in `crates/whisper/src/content_list.rs`, `crates/whisper/src/cli.rs` (a `content` subcommand group with `list`), and `crates/whisper/src/main.rs`, reading `Timestamp::now()` only when `--at` is absent (research R2, R8), until T029 passes.

**Checkpoint**: the feature is usable from the command line.

---

## Phase 8: Verification & Cross-Cutting Concerns

- [X] T032 [P] Extend `crates/whisper/tests/it/index_timing.rs`: 10,000 posts, a third of them drafts or scheduled for later, and the first 20 of `Visitors::latest_posts` within SC-003's bound without debug assertions, and within ten times it otherwise.
- [X] T033 [P] Update `docs/guide/content.md` (the four statuses, their date rules, the visibility rule, sticky posts, removing "belong to later releases"), `docs/guide/usage.md` (`whisper content list`, its exit statuses), `docs/contributing/observability.md` (the span), `docs/changelog.md`, and `README.md` (FR-015).
- [X] T034 [P] Update `docs/arc42/` as plan row 22 lists: 05, 06, 08, 09 (AD-052 and its index row), 11 (TD-24), and 12; run `cargo make check-diagrams`.
- [X] T035 Run every section of `specs/011-publishing-states/quickstart.md` on macOS and record the results in `specs/011-publishing-states/progress.md` Notes.
- [X] T036 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Foundational (T001–T014)** first: T001–T002 before T005–T006 (the rule needs the statuses);
  T007 before T008–T014; T012–T013 before T014.
- **US1 (T015–T016)** needs the foundation.
- **US2 (T017–T021)**, **US3 (T022–T024)**, and **US4 (T025–T026)** need US1's `Visitors`, and are
  independent of each other apart from sharing `crates/application/tests/it/visibility.rs` and
  `crates/application/src/visibility.rs` (so their tasks on those files run one after another).
- **US5 (T027–T031)** needs the foundation only; `list_content` does not use `Visitors`.
- **Verification (T032–T036)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: Foundational

```text
T001 statuses    ┐
T003 problems    ├─ in parallel (different files), then T002, T004, T006 in order
T005 visibility  ┘
T008 codec       ┐
T010 rebuild     ├─ in parallel after T007, then T009, T011, T013, T014
T012 suite       ┘
```

User Story 2: T017, T018, and T019 in parallel. User Story 5: T027, T028, and T029 in parallel.

## Implementation Strategy

1. Foundational and US1: visitors see only live items (MVP).
2. US2: scheduling, with the equivalence gate extended.
3. US3 and US4: private items and sticky posts.
4. US5: the command.
5. Verification, then the full guardrail run on macOS, Linux, and Windows clippy.
