---

description: "Tasks for feature 010: Content ingestion and index"
---

# Tasks: Content Ingestion and Index

**Input**: Design documents from `/specs/010-content-index/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US3 in spec.md): US1 and US2 (P1), US3 (P2).
The index ports, the codec, the new crate, and the fakes are foundational, because both P1 stories
need them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US3)

## Path Conventions

- **Where tests live:** each crate's `tests/` directory or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry
  an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included (`source-rules`); a path
  that only one platform can reach is tested in an adapter crate, on that platform.
- **Coverage:** every platform reaches 100 % on its own; in generic code, one instantiation runs
  every path, and `tracing` spans and events live in non-generic helpers; run
  `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The new crate, its dependency, and the guardrails

- [x] T001 Add `redb` 5.0 to `[workspace.dependencies]` in the root `Cargo.toml`; create `crates/adapter-index/` (`Cargo.toml` with `application`, `domain`, `redb`, `thiserror`, `tracing`; dev-dependencies `testkit`, `tempfile`, `proptest`; workspace lints; `src/lib.rs` with crate docs) and add it to `whisper`'s dependencies (plan Dependency Register, research R1).
- [x] T002 Run `cargo xtask check --only deny`, `--only audit`, `--only dependency-graph`, `--only allowlist`, and `--only mobile` until they pass (`adapter-index` must be classified as an adapter by the dependency-graph guardrail; no `deny.toml` change expected), and add the dependency note on `redb` to `docs/contributing/engineering-standards.md`.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The domain additions, the index ports and codec, and their fakes and conformance suites

- [x] T003 [P] Write contract tests in `crates/domain/tests/` for `data-model.md` `configuration::SiteDirectory.index` (beside `repository()`, never inside it) and `repository::UncommittedChange` (order, `Display`).
- [x] T004 Implement T003 in `crates/domain/src/configuration/settings.rs` and `crates/domain/src/repository/uncommitted.rs` until T003 passes.
- [x] T005 Define the ports `IndexStore`, `IndexRebuild`, and `ContentIndex` and the types `IndexedItem`, `IndexBuild`, `IndexError`, `INDEX_SCHEMA_VERSION` (contracts/library-api.md; data-model.md `index::IndexedItem`, `index::IndexBuild`, `index::IndexError`) in `crates/application/src/index.rs` and `crates/application/src/index/ports.rs`.
- [x] T006 [P] Write `crates/application/tests/index_codec.rs`: `decode_item(encode_item(x)) == Ok(x)` for the sample items and as a property over generated items with arbitrary bodies; truncated, altered, and arbitrary bytes give `IndexError::Damaged` or a valid item, never a panic (research R8, SC-005).
- [x] T007 Implement `encode_item` and `decode_item` in `crates/application/src/index/codec.rs`, decoding through the `domain` constructors, until T006 passes.
- [x] T008 [P] Extend `crates/testkit/src/content.rs` with `sample_indexed_items()` (contracts/library-api.md testkit), and write the conformance suite `crates/testkit/src/conformance/index_store.rs` (every rule of contracts/library-api.md `IndexStore`, `IndexRebuild`, `ContentIndex`: `Missing` before the first build, round trip, each query's order, atomic replace, abort on drop and on a failed `put`, a reader keeps its snapshot during a rebuild, `InUse` for a second rebuild, equal snapshots for any insertion order).
- [x] T009 Write `FakeIndexStore` in `crates/testkit/src/fakes/index_store.rs` (in memory; can fail `put` after N items) and run the suite against it, and against fakes that break each rule, in `crates/testkit/tests/index_conformance.rs`, until both pass.

**Checkpoint**: the index contract exists, with a fake that meets it.

---

## Phase 3: User Story 1 - Build the content index from the repository (Priority: P1) 🎯 MVP

**Goal**: `whisper rebuild-index` builds the index from the verified, checked-out commit, refusing
anything invalid or uncommitted.

**Independent Test**: build an index for a site with posts and pages and read every item back.

### Contract tests for User Story 1 (MANDATORY) ⚠️

- [x] T010 [P] [US1] Extend the `site_repository` conformance suite in `crates/testkit/src/conformance/repository.rs` (`check_uncommitted`) and `FakeRepository` for `SiteRepository::uncommitted` (contracts/library-api.md: changed, missing, added, sorted, only under the given paths, names starting with `.` ignored), run against the fake.
- [x] T011 [P] [US1] Write `crates/adapter-git/tests/uncommitted.rs`: the extended suite against `adapter-git` on real repositories, plus an empty working copy, nested folders, and a file given as a path.
- [x] T012 [P] [US1] Write `crates/application/tests/index_commit_content.rs`: `CommitContent` (data-model.md `index::CommitContent`) passes the `content_files` conformance suite of feature 09 over `FakeRepository`, maps links and submodules, and honours the read limit.
- [x] T013 [P] [US1] Write `crates/application/tests/index_rebuild.rs` with fakes: every precondition of research R4 in order, each giving its `RebuildError` (data-model.md `index::RebuildError`) and leaving the index unchanged; invalid content gives `Invalid` with the problems of `check_content` and an unchanged index (FR-016); success writes every item with its body in identity order and commits the `IndexBuild` (FR-001, FR-008); a failing `put` leaves the previous index.
- [x] T014 [P] [US1] Write `crates/application/tests/index_telemetry.rs`: span `whisper.index.rebuild` with each outcome, `whisper.index.items` by kind, and `whisper.index.rebuild.duration`, with no paths, titles, slugs, bodies, or commits in fields or labels (research R12, FR-014).
- [x] T015 [P] [US1] Write `crates/adapter-index/tests/conformance.rs`: the `index_store` suite against `RedbIndex` in a temporary folder.
- [x] T016 [P] [US1] Write `crates/adapter-index/tests/files.rs`: a missing folder is created; an unwritable folder gives `Unwritable`; a damaged file and a file of another format are replaced by a rebuild and reported by `open` as `Damaged`; a second `RedbIndex` on the same folder, in another process, gives `InUse` (research R2, R3).
- [x] T017 [P] [US1] Write `crates/whisper/tests/rebuild_index.rs` (contracts/whisper-cli.md): success in human and JSON form; each refusal with its exit status and message; the instance options and variables of `whisper validate`; the report of `whisper validate` on invalid content.

### Implementation for User Story 1

- [x] T018 [US1] Add `uncommitted` to the `SiteRepository` port in `crates/application/src/repository/ports.rs` and implement it in `crates/adapter-git/src/working_copy.rs` and `crates/adapter-git/src/lib.rs` (research R5) until T010 and T011 pass.
- [x] T019 [US1] Implement `CommitContent` in `crates/application/src/index/commit_content.rs` until T012 passes.
- [x] T020 [US1] Implement `rebuild_index`, `Rebuilt`, and `RebuildError` in `crates/application/src/index/rebuild.rs` (research R4, R6), with its span in a non-generic helper and `INDEX_ITEMS` and `INDEX_REBUILD_DURATION` in `crates/application/src/telemetry/catalogue.rs`, until T013 and T014 pass.
- [x] T021 [US1] Implement `RedbIndex` in `crates/adapter-index/src/{store,rebuild,reader,tables}.rs` (research R1–R3, R7) until T015 and T016 pass.
- [x] T022 [US1] Implement `whisper rebuild-index` in `crates/whisper/src/rebuild_index.rs`, `crates/whisper/src/cli.rs`, and `crates/whisper/src/main.rs`, reusing the checks and reports of `whisper validate` (contracts/whisper-cli.md, research R13), until T017 passes.

**Checkpoint**: an administrator can build the index, and every refusal leaves it as it was.

---

## Phase 4: User Story 2 - Query content through the index (Priority: P1)

**Goal**: the queries later features build on, the same for any engine.

**Independent Test**: build an index from known items and check each query's answer.

### Contract tests for User Story 2 (MANDATORY) ⚠️

- [x] T023 [P] [US2] Write `crates/application/tests/index_queries.rs` with `FakeIndexStore`: `get`, `post_by_slug`, `page_by_slug` (top and nested), `posts_newest_first` (ties, undated posts last, `offset` and `limit` at and past the end), `children` by slug, `ancestors` nearest first and empty for a top or unknown page (FR-007, acceptance scenarios of US2).
- [x] T024 [P] [US2] Extend `crates/whisper/tests/rebuild_index.rs` with a site whose index is then opened through `RedbIndex` and queried, end to end.

### Implementation for User Story 2

- [x] T025 [US2] Implement `ancestors` in `crates/application/src/index/snapshot.rs`, and complete any query of `RedbIndex` and `FakeIndexStore` that T023 and T024 find wrong, until they pass.

**Checkpoint**: content can be read through the index.

---

## Phase 5: User Story 3 - Trust that a rebuild is always equivalent (Priority: P2)

**Goal**: the index-rebuild equivalence merge gate (FR-010, FR-011).

**Independent Test**: build the index from one commit in several ways and compare snapshots.

### Contract tests for User Story 3 (MANDATORY) ⚠️

- [x] T026 [P] [US3] Write `crates/application/tests/index_snapshot.rs`: `snapshot` (data-model.md `index::IndexSnapshot`) holds every query's answer; equal stores give equal snapshots; a change to any field, body, slug, date, or parent of any item gives a different one.
- [x] T027 [P] [US3] Write `crates/whisper/tests/index_equivalence.rs`, the merge gate (research R10): from one commit, starting from nothing, an index of an older commit, an index of another schema version, a damaged file, and a deleted folder, and with items put in reverse and shuffled order, every snapshot equals the fresh build's; `open` on a stale index reports it must be rebuilt (acceptance scenarios of US3).
- [x] T028 [P] [US3] Write `crates/whisper/tests/index_interrupt.rs` (research R11, SC-004): `whisper rebuild-index` on a large site is killed after a range of delays, and each time the index opens and its snapshot equals the old or the new build.

### Implementation for User Story 3

- [x] T029 [US3] Implement `snapshot` and `IndexSnapshot` in `crates/application/src/index/snapshot.rs`, and fix anything T027 and T028 find in `RedbIndex` or `rebuild_index`, until T026–T028 pass.

**Checkpoint**: all user stories work, and the merge gate is on.

---

## Phase 6: Verification & Cross-Cutting Concerns

- [x] T030 [P] Write `crates/whisper/tests/index_timing.rs`: 10,000 posts of 10 KB rebuilt within SC-001's bound and 1,000 lookups each within SC-002's, without debug assertions, and within ten times the bounds otherwise.
- [x] T031 [P] Update `docs/guide/usage.md` (`whisper rebuild-index`, its exit statuses), `docs/contributing/observability.md` (the span and two instruments), `docs/changelog.md`, and `README.md`.
- [x] T032 [P] Update `docs/arc42/` as plan row 22 lists: 05, 06, 07, 08, 09 (AD-051 and its index row), 11 (TD-23, R-25), and 12; regenerate diagrams if the model changed and run `cargo make check-diagrams`.
- [x] T033 Run every section of `specs/010-content-index/quickstart.md` on macOS and record the results in `specs/010-content-index/progress.md` Notes.
- [x] T034 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Setup (T001–T002)** → **Foundational (T003–T009)** → user stories.
- **US1 (T010–T022)** first: the index is built.
- **US2 (T023–T025)** needs US1's `RedbIndex` and `whisper rebuild-index` for T024; T023 needs only
  the foundation.
- **US3 (T026–T029)** needs US1 and US2.
- **Verification (T030–T034)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: User Story 1

```text
T010 suite    ┐
T011 git      │
T012 commit   │
T013 rebuild  ├─ in parallel (different files), then T018–T022 in order
T014 telemetry│
T015 redb     │
T016 files    │
T017 CLI      ┘
```

User Story 2: T023 and T024 in parallel. User Story 3: T026–T028 in parallel.

## Implementation Strategy

1. Setup, Foundational, and US1: the index can be built (MVP).
2. US2: content can be queried.
3. US3: the equivalence merge gate.
4. Verification, then the full guardrail run on macOS, Linux, and Windows clippy.
