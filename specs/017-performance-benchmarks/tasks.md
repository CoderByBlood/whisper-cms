---

description: "Tasks for feature 017: Performance benchmark suite"
---

# Tasks: Performance Benchmark Suite

**Input**: Design documents from `/specs/017-performance-benchmarks/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US4 in spec.md): US1 and US2 (P1), US3 and US4
(P2). The benchmark program is foundational: every story runs it.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no
  `#[cfg(test)]` in `src/`. The benchmark program is the test target `crates/whisper/tests/benchmarks/`.
- **Tests of the gate** script a `ToolRunner`; none needs Valgrind, so they run on every platform.
- **Coverage:** every platform reaches 100 % on its own; error paths have fixed tests; generic functions over
  `ToolRunner` stay thin, with decisions in functions without generics.
- **Citing rules:** cite them as `data-model.md` `Type.field`, or as research R-numbers; the rule lives there.

---

## Phase 1: Setup (Shared Infrastructure)

- [X] T001 Declare the test target `benchmarks` (`path = "tests/benchmarks/main.rs"`, `harness = false`) in `crates/whisper/Cargo.toml`, with a `crates/whisper/tests/benchmarks/main.rs` that answers `--list`, and check that `cargo nextest list` in both profiles and `cargo test -p whisper` accept it.
- [X] T002 [P] Create `benchmark-explanations.toml` in the repository root: no entries, and a comment with the format of contracts/xtask-cli.md.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the benchmark program, which every story runs

- [X] T003 Write `crates/whisper/tests/benchmarks/contract.rs` (new), tests that the program runs of itself, for contracts/benchmark-program.md, on the program itself: `--list` with and without `--ignored`, names with `--exact`, `--describe`, `--prepare` then `--work` with 0 and 1 rounds and `--time`, exit 2 for an unknown benchmark and argument, and exit 1 with a message for a folder that was not prepared.
- [X] T004 Implement the options, and `data-model.md` `Benchmark.name`, `Benchmark.rounds`, `Benchmark.tolerance`, `Benchmark.site`, and `Benchmark.work`, in `crates/whisper/tests/benchmarks/main.rs`, with `Metrics` that keep nothing, until T003 passes with the benchmarks of T006 to T009.
- [X] T005 Write the two sites of research R8, with fixed dates and contents, in `crates/whisper/tests/benchmarks/sites.rs` (new), made through `testkit::git::Git`, indexed by `rebuild_index`, and the same in each prepared folder.
- [X] T006 [P] Write the `ingestion` benchmarks of data-model.md in `crates/whisper/tests/benchmarks/ingestion.rs` (new), each checking the counts of its result (FR-002).
- [X] T007 [P] Write the `resolution` benchmarks of data-model.md in `crates/whisper/tests/benchmarks/resolution.rs` (new), each checking its resolution.
- [X] T008 [P] Write the `rendering` benchmarks of data-model.md in `crates/whisper/tests/benchmarks/rendering.rs` (new), each checking its outline and a part of its HTML.
- [X] T009 [P] Write the `policy` benchmarks of data-model.md in `crates/whisper/tests/benchmarks/policy.rs` (new), with the default roles, each checking its decision.
- [X] T010 Set each benchmark's rounds from its count under Valgrind in the Linux container, so that it does at least 40 million instructions (research R1) and stays under ten seconds there.

**Checkpoint**: `cargo nextest run -p whisper` runs every benchmark once.

---

## Phase 3: User Story 1 - A change that makes a hot path slower cannot merge unnoticed (Priority: P1) 🎯 MVP

**Goal**: the gate compares the change with its base and fails on a rise over the tolerance.

**Independent Test**: quickstart §2.

- [X] T011 [P] [US1] Write `crates/xtask/tests/it/benchmarks.rs` (new) for `parse_descriptions` (every refusal of `data-model.md` `BenchmarkDescription`), `instructions` (with and without separators, missing, not a number), and `compare` without explanations: every verdict of data-model.md, rises just under, at, and over the tolerance, a tolerance of its own, a rise of 12 % at the highest tolerance (SC-001), and a missing benchmark.
- [X] T012 [US1] Implement T011, with `data-model.md` `BenchmarkDescription.name`, `BenchmarkDescription.rounds`, and `BenchmarkDescription.tolerance`, `Measurement.name`, `Measurement.cost`, `Measurement.time`, `Verdict`, and `Comparison`, in `crates/xtask/src/benchmarks/{describe,compare}.rs` (new), exported from `crates/xtask/src/lib.rs`.
- [X] T013 [US1] Extend `crates/xtask/tests/it/benchmarks.rs` for `Comparison::render`: the table of contracts/xtask-cli.md, the advice for each failure, and costs alone without a base.
- [X] T014 [US1] Implement T013 in `crates/xtask/src/benchmarks/compare.rs` until it passes.
- [X] T015 [US1] Extend `crates/xtask/tests/it/benchmarks.rs` and `crates/xtask/tests/it/check.rs` for the guardrail with a scripted `ToolRunner`: its place in the order; `N/A` on macOS and Windows; the commands of research R4 and R5 in their order, the base's build without `RUSTUP_TOOLCHAIN`; `origin/main`, then `main`, then neither; `HEAD` as the base with and without changes; a base without the program; too little work; Valgrind missing and too old; a failure of each step; and the worktree removed after each.
- [X] T016 [US1] Implement T015 in `crates/xtask/src/benchmarks.rs` and `crates/xtask/src/benchmarks/measure.rs` (new), refusing too little work as `data-model.md` `Measurement.cost` says, with `GuardrailName::Benchmarks` in `crates/xtask/src/{report,lib}.rs` and the version check in `crates/xtask/src/tools.rs`.
- [X] T017 [US1] Add the job `benchmarks (linux)` of contracts/xtask-cli.md to `.github/workflows/ci.yml`, leave the guardrail out of the `check` jobs, and list it in `.github/required-checks.toml`.

**Checkpoint**: quickstart §2 passes in the Linux container.

---

## Phase 4: User Story 2 - A regression that is worth it can be explained (Priority: P1)

**Goal**: an entry added by the change lets a named regression pass.

**Independent Test**: quickstart §3.

- [X] T018 [P] [US2] Extend `crates/xtask/tests/it/benchmarks.rs` for `parse_explanations` (every refusal of `data-model.md` `Explanation`), `new_explanations` (an equal entry of the base does not count, a changed one does), and `compare` with explanations: a rise under, at, and over `allow`; an old entry; an unknown benchmark; one given twice; `allow` for a removed and `removed` for a present one; one that is not needed.
- [X] T019 [US2] Implement T018, with `data-model.md` `Explanation.benchmark`, `Explanation.allow`, `Explanation.removed`, and `Explanation.reason`, in `crates/xtask/src/benchmarks/explain.rs` (new) and `crates/xtask/src/benchmarks/compare.rs`.
- [X] T020 [US2] Extend the guardrail's tests in `crates/xtask/tests/it/benchmarks.rs` for a base without `benchmark-explanations.toml`, a missing and an invalid file, and a base whose file cannot be read; then read both files in `crates/xtask/src/benchmarks.rs` until they pass.

**Checkpoint**: both P1 stories work.

---

## Phase 5: User Story 3 - A contributor measures before pushing (Priority: P2)

**Goal**: one command gives times on every platform, and the comparison with any commit on Linux.

**Independent Test**: quickstart §1.

- [X] T021 [P] [US3] Extend `crates/xtask/tests/it/benchmarks.rs` and `crates/xtask/tests/it/cli.rs` for `benchmarks_command` and `cargo xtask benchmarks`: all, a benchmark, a group, an unknown name (exit 2, with the list); times on each platform; `--base` on Linux, with names; `--base` elsewhere (exit 1, saying why); an unknown revision; a failing build.
- [X] T022 [US3] Implement T021 in `crates/xtask/src/benchmarks.rs` and `crates/xtask/src/main.rs`.

**Checkpoint**: quickstart §1 passes on macOS.

---

## Phase 6: User Story 4 - A later feature adds its own benchmark (Priority: P2)

**Goal**: adding a benchmark changes one file, and the gate covers it.

**Independent Test**: quickstart §4.

- [X] T023 [US4] Extend `crates/whisper/tests/benchmarks/contract.rs` with the rules each registered benchmark keeps (`data-model.md` `Benchmark.name` unique and of its form, `Benchmark.rounds`, `Benchmark.tolerance` with its reason), so that a wrong registration fails the ordinary tests, and correct what fails in `crates/whisper/tests/benchmarks/`.
- [X] T024 [US4] Add, run, and take out again a trial benchmark in `crates/whisper/tests/benchmarks/policy.rs`, following contracts/benchmark-program.md only; correct the contract where it was not enough.

**Checkpoint**: every story works on its own.

---

## Phase 7: Verification & Cross-Cutting Concerns

- [X] T025 [P] Update `docs/contributing/engineering-standards.md` (Local check, Tests and coverage, Continuous integration: the suite, the gate, tolerances, explanations, adding a benchmark, Valgrind's version; FR-016) and `docs/changelog.md`.
- [X] T026 [P] Update `docs/arc42/` sections 08, 09 (AD-063), 10, 11 (R-04, TD-32), and 12 as plan row 22 lists, and run `cargo make check-diagrams`.
- [X] T027 Run every section of `specs/017-performance-benchmarks/quickstart.md`, §1 on macOS and the rest in the Linux container, and record the results and how long the gate takes in `specs/017-performance-benchmarks/progress.md` Notes.
- [X] T028 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- Setup → Foundational → US1 → US2 → US3 → US4 → Verification.
- T004 and T005 come before T006 to T009, and T003 passes only after them. US2 needs `compare`; US3 needs the
  measuring of US1; US4 needs only the Foundational phase.
- Within a story, each test task comes before the task that implements it.

### Parallel Opportunities

- Setup: T002. Foundational: T006 to T009. Verification: T025 and T026.
- T011 can be written beside the Foundational phase; T018 and T021 beside T017.

## Implementation Strategy

1. **MVP**: Setup, Foundational, and US1: the gate, without a way to explain.
2. US2 makes it fit to be required; the two P1 stories ship together.
3. US3 and US4 make it pleasant to use and to extend.
4. Nothing is merged before Phase 7 passes. The owner applies the required check once its job has reported.
