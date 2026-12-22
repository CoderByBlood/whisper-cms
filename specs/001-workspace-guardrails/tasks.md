---

description: "Tasks for feature 001: workspace skeleton and local guardrails"
---

# Tasks: Workspace Skeleton and Local Guardrails

**Input**: Design documents from `/specs/001-workspace-guardrails/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story. The `xtask` framework that every guardrail plugs
into is foundational; each story then adds the guardrails and configuration it is about.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- Crates: `crates/domain`, `crates/application`, `crates/testkit`, `crates/whisper`, `crates/xtask`.
- Tests live in each crate's `tests/` directory; no `#[cfg(test)]` in `src/`. Test helpers that are
  not `#[test]` functions must not use `unwrap`, `expect`, `panic!`, or indexing.
- Tools, lints, and versions follow `docs/contributing/engineering-standards.md` as refined by research.md.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The workspace, toolchain, and lint configuration every crate inherits

- [X] T001 Create the workspace manifest `Cargo.toml`: members `crates/*`, resolver 3, `[workspace.package]` (version 0.1.0, edition 2024, `rust-version = "1.100"`, licence Apache-2.0, `publish = false`), `[workspace.dependencies]` with the versions in plan.md's Dependency Register, and `[workspace.lints]` with every lint in the engineering standards' lint table plus `clippy::allow_attributes` and `warnings = "deny"` (research R9)
- [X] T002 [P] Create `rust-toolchain.toml` pinning 1.100.1 with components `rustfmt`, `clippy`, `llvm-tools-preview` (research R2)
- [X] T003 [P] Create `rustfmt.toml` (style edition 2024, max width 100)
- [X] T004 [P] Create `clippy.toml` setting `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`, and `allow-indexing-slicing-in-tests` to `true`
- [X] T005 [P] Add the alias `xtask = "run --package xtask --"` to `.cargo/config.toml`, keeping the existing diagram aliases
- [X] T006 [P] Confirm `.gitignore` ignores `/target` and coverage output but not `Cargo.lock`, and adjust `.gitignore` if needed
- [X] T007 [P] Create `crates/domain/Cargo.toml` and `crates/domain/src/lib.rs` with crate documentation only and `[lints] workspace = true`
- [X] T008 [P] Create `crates/application/Cargo.toml` and `crates/application/src/lib.rs` with crate documentation only and `[lints] workspace = true`
- [X] T009 [P] Create `crates/testkit/Cargo.toml` and `crates/testkit/src/lib.rs`, `crates/testkit/src/fakes/mod.rs`, `crates/testkit/src/conformance/mod.rs`, each documenting what later features add there (FR-013)
- [X] T010 Run `cargo build --workspace` and confirm it builds with the pinned toolchain and no warnings, and commit the generated `Cargo.lock`

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The `xtask` framework: reporting, the tool runner, workspace loading, the CLI, and the
external-tool guardrails. Every story's guardrails plug into it.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

### Contract tests (write first; they must fail before implementation)

- [X] T011 [P] Contract tests for `Report`, `GuardrailResult`, `Outcome`, and `Finding` (passed/failed/not-applicable aggregation, `Report::passed`, rendering per contracts/xtask-cli.md, every guardrail listed by name) in `crates/xtask/tests/report.rs`; cites data-model.md `Guardrail result.name`, `Guardrail result.status`, `Finding.rule`, `Finding.location`, `Finding.message`
- [X] T012 [P] Contract tests for `ToolRunner` via `ProcessRunner`: a command that exists returns its status and output; a missing program returns `ToolError::NotFound` in `crates/xtask/tests/runner.rs`
- [X] T013 [P] Contract tests for `check` with a fake `ToolRunner` defined in `crates/xtask/tests/check.rs`: runs only `--only` selections, never stops after a failure, a missing tool fails the guardrail with an install command, a too-old tool version fails with the required version, a non-zero tool exit fails with the tool's output, `miri` is not applicable with no `[[unsafe]]` entries, and `miri` fails, saying the Miri run is not yet implemented, when an `[[unsafe]]` entry exists
- [X] T014 [P] CLI contract tests in `crates/xtask/tests/cli.rs` running the built `xtask` binary: `--help` and `--version` exit 0; unknown option or unknown `--only` name exits 2; `check --only toolchain --workspace <fixture>` exits 0 and prints a `PASS` line (covers `main` and the real runner)

### Implementation

- [X] T015 Create `crates/xtask/Cargo.toml` (dependencies from the Dependency Register, `[lints] workspace = true`) and `crates/xtask/src/lib.rs` exposing the public API of contracts/xtask-lib.md
- [X] T016 [P] Implement `GuardrailName`, `Finding`, `Outcome`, `GuardrailResult`, and `Report` with rendering in `crates/xtask/src/report.rs` per contracts/xtask-cli.md, implementing data-model.md `Guardrail result.name`, `Guardrail result.status`, `Guardrail result.findings`, `Guardrail result.duration`, `Finding.rule`, `Finding.location`, and `Finding.message`
- [X] T017 [P] Implement `ToolRunner`, `ToolOutput`, `ToolError`, and `ProcessRunner` in `crates/xtask/src/runner.rs`
- [X] T018 [P] Implement workspace loading (`SourceFile` for every `.rs` under `crates/`, `ConfigFile` for `Cargo.toml` files, `.cargo/config.toml`, `Makefile.toml`; paths workspace-relative with `/` separators) in `crates/xtask/src/workspace.rs`
- [X] T019 Implement the external-tool guardrails in `crates/xtask/src/tools.rs`: `toolchain` (active `rustc` equals the pin), `fmt` (`cargo fmt --all --check`), `clippy` (`cargo clippy --workspace --all-targets --locked`), `tests` (`cargo llvm-cov --workspace --all-targets --no-report`), `doctests` (`cargo test --workspace --doc`), `coverage` (`cargo llvm-cov report` with `--fail-under-lines/regions/functions 100`), `deny` (`cargo deny check`), `audit` (`cargo audit`), each checking the tool's presence and minimum version first (research R3, R7, R12)
- [X] T020 Implement `check` (runs selected guardrails in contract order, times each, collects every result) in `crates/xtask/src/lib.rs`, and the clap CLI with `check [--only <guardrail>...] [--workspace <path>]` in `crates/xtask/src/main.rs` per contracts/xtask-cli.md
- [X] T021 Create the minimal fixture workspace used by T014 in `crates/xtask/tests/fixtures/minimal/`, with a `rust-toolchain.toml` pinning the same release as the repository's so the `toolchain` guardrail passes there

**Checkpoint**: `cargo xtask check --only toolchain fmt clippy` runs and reports; foundation ready

---

## Phase 3: User Story 1 — Build the skeleton and pass the full local check (Priority: P1) 🎯 MVP

**Goal**: The `whisper` binary with its command line, and a passing `cargo xtask check` on an
unmodified checkout.

**Independent Test**: Fresh clone → `cargo build --workspace`, `whisper --help`, `whisper --version`,
and `whisper frobnicate` (exit 2) behave as quickstart §1 describes, and
`cargo xtask check --only toolchain fmt clippy tests doctests coverage` passes. The full check,
with every guardrail, passes once all stories are done (T049).

### Contract tests for User Story 1 (MANDATORY) ⚠️

- [X] T022 [P] [US1] CLI contract tests in `crates/whisper/tests/cli.rs` for every row of contracts/whisper-cli.md, running the built binary

### Implementation for User Story 1

- [X] T023 [US1] Create `crates/whisper/Cargo.toml` and `crates/whisper/src/main.rs`: clap parser with name, description, version from the package, an empty subcommand enum, and usage errors with exit status 2 per contracts/whisper-cli.md
- [X] T024 [US1] Run `cargo xtask check --only toolchain fmt clippy tests doctests coverage` and fix every finding until it passes (`deny` and `audit` need `deny.toml` from T039)

**Checkpoint**: User Story 1 works on its own; the skeleton builds and its check passes

---

## Phase 4: User Story 2 — Architecture violations are caught (Priority: P2)

**Goal**: The in-process guardrails: dependency graph, `dyn`/`unsafe` allowlist, and source rules
for test modules and target-specific code.

**Independent Test**: The contract tests below fail for each fixture violation and pass on the
clean fixture; quickstart §2 cases 1–7 and 9–10 fail `cargo xtask check` on a scratch branch.

### Contract tests for User Story 2 (MANDATORY) ⚠️

- [X] T025 [P] [US2] Fixture workspaces in `crates/xtask/tests/fixtures/`, each with one violation and only path dependencies (a local package named `tokio`, and one that depends on a local `hyper`, stand in for banned crates so `cargo metadata --offline` works): `domain-depends-on-application`, `application-depends-on-testkit`, `binary-depends-on-testkit`, `core-depends-on-banned`, `core-reaches-banned-transitively`, `depends-on-xtask`, `adapter-depends-on-adapter`, plus `clean`
- [X] T026 [P] [US2] Contract tests for `dependency_graph_findings` in `crates/xtask/tests/dependency_graph.rs`: each fixture yields exactly its finding, naming the edge and kind or the banned crate and full path; `clean` yields none; dev-dependencies on `testkit` are allowed. Also `parse_banned_list`: duplicate names, an unknown category, and invalid TOML are findings
- [X] T027 [P] [US2] Contract tests for `parse_allowlist` and `allowlist_findings` in `crates/xtask/tests/allowlist.rs` using in-memory `SourceFile`s: unlisted `dyn`, matched `dyn` (whitespace-normalized, several uses in one file), stale `[[dyn]]`, unlisted `unsafe` block/fn/impl/trait/extern, `unsafe` covered by `crate::module` (file and directory module), stale `[[unsafe]]`, missing or empty fields, `plan` file that does not exist, invalid TOML; cites data-model.md `Allowlist.[[dyn]]` and `Allowlist.[[unsafe]]` fields
- [X] T028 [P] [US2] Contract tests for `source_rule_findings` (test-module and target-specific rules) in `crates/xtask/tests/source_rules.rs`: `cfg(test)` in `src/` including nested in `any`/`all`/`not` and in `cfg_attr`; `cfg(test)` in `tests/` allowed; `target_os`, `target_family`, `target_arch`, `unix`, `windows` in `cfg`, `cfg_attr`, and `cfg!` inside `domain` and `application` fail with file and line; the same outside the core is allowed; an unparsable file is a finding, not a panic

### Implementation for User Story 2

- [X] T029 [P] [US2] Create `crates/xtask/banned-core-crates.toml` with the initial list from research R6, per data-model.md `Banned core crate list.[[crate]].name` and `.category`
- [X] T030 [US2] Implement `parse_banned_list` (data-model.md `Banned core crate list.[[crate]].name` unique, `.category` from its enum) and the layout rules (data-model.md `Workspace layout`) and `dependency_graph_findings` with transitive banned-crate paths over normal and build dependencies, and the `dependency-graph` guardrail running `cargo metadata`, in `crates/xtask/src/dependency_graph.rs`
- [X] T031 [US2] Implement `parse_allowlist` and `allowlist_findings` with `syn` and `proc-macro2` span locations, the `allowlist` guardrail, and the `miri` rule (not applicable with no `[[unsafe]]` entries, failed otherwise until a Miri run exists, research R11) in `crates/xtask/src/allowlist.rs`, per contracts/allowlist-format.md, implementing data-model.md `Allowlist.[[dyn]].path`, `Allowlist.[[dyn]].trait_object`, `Allowlist.[[dyn]].reason`, `Allowlist.[[dyn]].plan`, `Allowlist.[[unsafe]].crate`, `Allowlist.[[unsafe]].module`, `Allowlist.[[unsafe]].reason`, and `Allowlist.[[unsafe]].plan`
- [X] T032 [US2] Implement the test-module and target-specific rules of `source_rule_findings` and the `source-rules` guardrail in `crates/xtask/src/source_rules.rs` (research R5)
- [X] T033 [P] [US2] Create the empty `allowlist.toml` with a header comment pointing to contracts/allowlist-format.md
- [X] T034 [US2] Run `cargo xtask check` with every guardrail except `deny` and `audit` (configured in US4); fix findings until it passes

**Checkpoint**: Architecture violations are caught by tested guardrails

---

## Phase 5: User Story 3 — Code-quality violations are caught (Priority: P3)

**Goal**: The lint table and formatting rules catch every code-quality violation, with panicking
constructs allowed only in `#[test]` functions.

**Independent Test**: Quickstart §2 cases 11–17 fail or pass as listed.

### Contract tests for User Story 3 (MANDATORY) ⚠️

- [X] T035 [P] [US3] Extend `crates/xtask/tests/check.rs` with fake-runner cases showing that `clippy` and `fmt` failures are reported with the tool's file and line output

### Implementation for User Story 3

- [X] T036 [US3] Verify quickstart §2 cases 11–17 by hand on a scratch branch, and adjust the lint table in `Cargo.toml` or `clippy.toml` where a case does not behave as specified
- [X] T037 [US3] Record the final lint table (including `clippy::allow_attributes` and `warnings`) in the Lints section of `docs/contributing/engineering-standards.md`

**Checkpoint**: Code-quality violations are caught

---

## Phase 6: User Story 4 — Dependency policy violations are caught (Priority: P4)

**Goal**: `cargo-deny` and `cargo-audit` enforce the dependency policy.

**Independent Test**: Quickstart §2 cases 18–20 and 22 fail as listed.

### Contract tests for User Story 4 (MANDATORY) ⚠️

- [X] T038 [P] [US4] Extend `crates/xtask/tests/check.rs` with fake-runner cases: `deny` and `audit` failures report the tool output; an advisory-database fetch failure is a failure that says the database could not be updated

### Implementation for User Story 4

- [X] T039 [US4] Create `deny.toml` per research R7: advisories (vulnerable, unmaintained, unsound, yanked denied; ignores need reason and expiry), the licence allowlist from `docs/contributing/engineering-standards.md`, `multiple-versions = "deny"`, `wildcards = "deny"`, crates.io as the only source
- [X] T040 [US4] Run `cargo xtask check --only deny audit` until it passes, then verify quickstart §2 cases 18–20 and 22 by hand on a scratch branch

**Checkpoint**: Dependency policy violations are caught

---

## Phase 7: User Story 5 — Incomplete coverage is caught (Priority: P5)

**Goal**: 100 % coverage is enforced and coverage exclusions are rejected.

**Independent Test**: Quickstart §2 cases 8 and 21 fail; quickstart §3 shows 100 %.

### Contract tests for User Story 5 (MANDATORY) ⚠️

- [X] T041 [P] [US5] Extend `crates/xtask/tests/source_rules.rs`: `#[coverage(off)]`, `#[no_coverage]`, and `cfg_attr(..., coverage(off))` anywhere under `crates/` fail; `ignore-filename-regex` in a `Cargo.toml`, `.cargo/config.toml`, or `Makefile.toml` fails; the same text inside a string literal in Rust source does not
- [X] T042 [P] [US5] Extend `crates/xtask/tests/check.rs` with fake-runner cases: a coverage report below 100 % on any of lines, regions, or functions fails and includes the uncovered locations

### Implementation for User Story 5

- [X] T043 [US5] Implement the coverage-exclusion rules in `crates/xtask/src/source_rules.rs` (research R5)
- [X] T044 [US5] Run `cargo xtask check --only tests coverage`; add contract tests for any uncovered public behavior and remove any code no contract reaches (Principle XVII.2) until all three metrics are 100 %

**Checkpoint**: All five stories work; the full check passes

---

## Phase 8: Verification & Cross-Cutting Concerns

**Purpose**: Documentation and the gates this feature switches on

- [X] T045 [P] Update `docs/contributing/engineering-standards.md`: tool versions (research R2, R3, R7), the local command `cargo xtask check`, the `xtask` row in the layout table, the allowlist example's `trait_object` field, and mobile targets added by feature 02
- [X] T046 [P] Update `docs/arc42/05_building_block_view.md` (crate table: `xtask` as development tooling), `docs/arc42/08_crosscutting_concepts.md` §8.14 (the local check), and add AD-041 "Run local guardrails from an `xtask` crate" to `docs/arc42/09_architecture_decisions.md` with its index row
- [X] T047 [P] Document installing the guardrail tools and running `cargo xtask check` in `CONTRIBUTING.md` and the README's workflow section (FR-015)
- [X] T048 Run quickstart.md §1–§3 in full, including the timed full check (SC-005), and record the results in `specs/001-workspace-guardrails/progress.md`
- [X] T049 Run `cargo xtask check` on a clean checkout: every guardrail passes except `miri` (not applicable), coverage is 100 %, and no guardrail is missing from the output (SC-004, SC-006)

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: none
- **Foundational (Phase 2)**: after Setup; blocks every story
- **US1–US5 (Phases 3–7)**: after Foundational. US1 first (MVP). US2–US5 are independent of each
  other; US5's T044 runs last because it measures everyone's coverage
- **Verification (Phase 8)**: after all stories

### Within Each Phase

- Contract tests before implementation, and failing before implementation starts
- T019 before T020 (the orchestrator calls the guardrails); T025 before T026; T029 before T030

### Parallel Opportunities

- Setup: T002–T009 together
- Foundational: T011–T014 together, then T016–T018 together
- US2: T025–T029 and T033 together
- Once Foundational is done, US2, US3, US4, and US5's tests can proceed in parallel

## Parallel Example: User Story 2

```bash
Task: "Fixture workspaces in crates/xtask/tests/fixtures/"
Task: "Contract tests for parse_allowlist and allowlist_findings in crates/xtask/tests/allowlist.rs"
Task: "Contract tests for source_rule_findings in crates/xtask/tests/source_rules.rs"
Task: "Create crates/xtask/banned-core-crates.toml"
```

## Implementation Strategy

### MVP First (User Story 1)

1. Setup → Foundational → US1
2. Validate: the skeleton builds, `whisper` behaves per its contract, and `cargo xtask check` runs
   the external-tool guardrails

### Incremental Delivery

1. US2 adds the architecture guardrails, US3 confirms the code-quality rules, US4 the dependency
   policy, US5 coverage
2. Each story ends with `cargo xtask check` passing, so the workspace never sits in a failing state

## Notes

- `ToolRunner`'s fake is internal to `xtask`'s tests, not `testkit`: it is not an application port
- Tests never reference private items; a refactor that keeps contracts intact must not change tests
- Commit after each task or logical group
