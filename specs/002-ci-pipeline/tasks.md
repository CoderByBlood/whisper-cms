---

description: "Tasks for feature 002: continuous integration pipeline"
---

# Tasks: Continuous Integration Pipeline

**Input**: Design documents from `/specs/002-ci-pipeline/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US6 in spec.md). Workspace settings and the
new guardrail name are foundational; each story then adds its `xtask` contracts and workflow parts.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- Only `crates/xtask` changes among crates. Tests live in `crates/xtask/tests/`; fixtures in
  `crates/xtask/tests/fixtures/`; no `#[cfg(test)]` in `src/`. Test helpers that are not `#[test]`
  functions must not use `unwrap`, `expect`, `panic!`, or indexing.
- External tools (`cargo`, `gh`, `cargo mutants`) are always reached through `ToolRunner`; tests use
  the fake runner from `crates/xtask/tests/support/`.
- Generic functions stay branch-free; decisions live in non-generic functions (feature 01 coverage
  lesson).

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Configuration every story reads

- [X] T001 Add `serde_json = "1"` to `[workspace.dependencies]` in `Cargo.toml` and to `[dependencies]` in `crates/xtask/Cargo.toml`; confirm `cargo deny check` passes (plan Dependency Register)
- [X] T002 [P] Add `targets = ["aarch64-linux-android", "x86_64-linux-android", "aarch64-apple-ios", "aarch64-apple-ios-sim", "x86_64-apple-ios"]` to `rust-toolchain.toml` and update its comment (research R5)
- [X] T003 [P] Add `[workspace.metadata.xtask]` with `admin-client-crates = ["domain", "application"]` and `miri-toolchain` (a dated nightly that ships Miri on Linux, macOS, and Windows; record the date and how it was checked in research.md R6) to `Cargo.toml` (data-model.md `admin-client-crates`, `miri-toolchain`)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Settings parsing and the new guardrail name, used by US3 and US4

- [X] T004 [P] Contract tests for `parse_settings` and `toolchain_targets` in `crates/xtask/tests/settings.rs`: missing table → defaults; both keys read; a non-list `admin-client-crates` and a non-string `miri-toolchain` → errors naming the key; `targets` present, absent, and malformed (contracts/xtask-lib.md "Workspace settings")
- [X] T005 Implement `XtaskSettings`, `parse_settings`, `toolchain_targets` in `crates/xtask/src/settings.rs` and export them from `crates/xtask/src/lib.rs`
- [X] T006 Extend `crates/xtask/tests/report.rs` and `crates/xtask/tests/cli.rs` for `GuardrailName::Mobile`: `ALL` has 13 names in the order of contracts/xtask-cli.md, `as_str` is `mobile`, `--only mobile` is accepted
- [X] T007 Add `Mobile` to `GuardrailName` and `ALL` in `crates/xtask/src/report.rs`, and dispatch it in `crates/xtask/src/lib.rs` to a placeholder that T023 replaces (a temporary N/A "not implemented" is not allowed past T023)

**Checkpoint**: `cargo xtask check` passes with 13 guardrails reported

---

## Phase 3: User Story 1 - Every pull request is checked on every desktop platform (Priority: P1) 🎯 MVP

**Goal**: `cargo xtask check` runs on fresh macOS, Windows, and Linux runners for every pull request,
with pinned actions enforced

**Independent Test**: quickstart §3; a misformatted file fails the matching check

- [X] T008 [P] [US1] Contract tests for the `pinned-action` rule in `crates/xtask/tests/source_rules.rs`: `uses: owner/repo@<40 hex>` passes; a tag, a branch, a 39-character hash, and a missing `@` are findings naming the file and line; `./local` and `docker://` are ignored; both `.github/workflows/*.yml` and `.github/actions/**/action.yml` are scanned; files elsewhere are not (contracts/xtask-cli.md `source-rules`)
- [X] T009 [US1] Implement `pinned-action` in `crates/xtask/src/source_rules.rs` (line-based scan of `uses:` values; no YAML dependency)
- [X] T010 [US1] Create `.github/workflows/ci.yml` per contracts/workflows.md: triggers, `permissions: contents: read`, concurrency, matrix job `check` named `check (${{ matrix.platform }})` over linux/macos/windows with `fail-fast: false` and a 45-minute timeout; steps checkout (`persist-credentials: false`), rust-cache (`save-if` on `main`), install-action with exact tool versions, conditional Miri toolchain install when `allowlist.toml` contains `[[unsafe]]`, and `cargo xtask check`; every `uses:` pinned to the commits in research.md R3
- [X] T011 [US1] Run `cargo xtask check --only source-rules` against the new workflow and confirm it passes; confirm a deliberately unpinned copy fails, then remove it

**Checkpoint**: the workflow is ready to run on this feature's pull request (validated in T047)

---

## Phase 4: User Story 2 - Coverage is merged across platforms (Priority: P2)

**Goal**: one merged measurement of lines, regions, and functions, checked at 100 %

**Independent Test**: quickstart §1 export/merge commands; an uncovered region in one export and
covered in another passes; uncovered in all fails and is listed

- [X] T012 [P] [US2] Add fixtures (built inline in `crates/xtask/tests/coverage.rs`): a small `llvm-cov` JSON export with code, gap, skipped, expansion, and branch regions; two instantiations of one generic function; files inside and outside `crates/*/src/`; and a Windows-style variant with `C:\…\` paths
- [X] T013 [P] [US2] Contract tests for `export_from_llvm_json`, `export_to_json`, `export_from_json` in `crates/xtask/tests/coverage.rs`: only code regions of `crates/*/src/` files kept; paths relative with `/` on both fixtures; counts of the same span summed across instantiations; first region of each function marked `function_entry`; round trip; unknown `format` and invalid JSON rejected (data-model.md `CoverageExport.format`, `CoverageRegion.path`, `CoverageRegion.count`, `CoverageRegion.function_entry`)
- [X] T014 [P] [US2] Contract tests for `merge_coverage` and `MergedCoverage` in `crates/xtask/tests/coverage.rs`: a region covered on one platform only counts as covered; functions and lines follow the data-model.md merge rules (region starting on the line; innermost spanning region otherwise); `complete` only when all three metrics are full; `uncovered` sorted `path:line:column`; `render` shows `lines a/b p %` per metric; empty input is complete with zero totals
- [X] T015 [US2] Implement the export and merge in `crates/xtask/src/coverage.rs` with `serde_json`, and export them from `crates/xtask/src/lib.rs`
- [X] T016 [US2] CLI tests in `crates/xtask/tests/cli.rs` for `coverage export` (fake runner returning the fixture JSON; output file written; tool failure → exit 1 with the "run `cargo xtask check` first" hint) and `coverage merge` (complete → 0; incomplete → 1 listing locations; unreadable file or unknown format → 1; no files → usage error 2)
- [X] T017 [US2] Add the `coverage export|merge` subcommands to `crates/xtask/src/main.rs` and a runner-taking entry point in `crates/xtask/src/lib.rs` (contracts/xtask-cli.md)
- [X] T018 [US2] Extend `.github/workflows/ci.yml`: after the check, `cargo xtask coverage export --output coverage-${{ matrix.platform }}.json` and upload artifact `coverage-${{ matrix.platform }}`; add job `coverage` (`needs: check`, `if: always()`, first step fails unless `needs.check.result == 'success'`, then checkout, download artifacts, `cargo xtask coverage merge`) per contracts/workflows.md
- [X] T019 [US2] Run quickstart §1's export and merge locally and confirm 100 % on all three metrics

**Checkpoint**: merged coverage computed locally from one platform; CI wiring ready

---

## Phase 5: User Story 3 - Admin-client crates build for every mobile platform (Priority: P3)

**Goal**: the `mobile` guardrail builds `admin-client-crates` for every pinned target

**Independent Test**: quickstart §2 rows 1–2

- [X] T020 [P] [US3] Add fixture workspaces (scratch workspaces built by `crates/xtask/tests/mobile.rs`): `mobile-targets` (toolchain file with two targets, metadata naming two crates), `mobile-no-targets`, and `mobile-unknown-crate` (metadata naming a non-member), each with a committed `Cargo.lock`
- [X] T021 [P] [US3] Contract tests for the `mobile` guardrail in `crates/xtask/tests/mobile.rs` through `check` with a fake runner: one `cargo build --lib --locked --target <t> -p <crate>…` per target; all succeed → Passed; one target fails → Failed naming that target with the compiler output; no targets → N/A with reason; unknown or empty `admin-client-crates` → Failed naming the key or crate; malformed metadata → Failed naming the key (data-model.md `admin-client-crates`)
- [X] T022 [US3] Implement the `mobile` guardrail in `crates/xtask/src/mobile.rs` (pure decision function plus a branch-free generic runner wrapper)
- [X] T023 [US3] Replace the T007 placeholder dispatch with `mobile::guardrail` in `crates/xtask/src/lib.rs`
- [X] T024 [US3] Run `cargo xtask check --only mobile` on the real workspace (all five targets build) and quickstart §2 rows 1–2, reverting each change

**Checkpoint**: 13 guardrails, `mobile` passing locally on macOS

---

## Phase 6: User Story 4 - Allowlisted `unsafe` code runs under Miri (Priority: P4)

**Goal**: the `miri` guardrail runs each allowlisted crate under the pinned nightly

**Independent Test**: quickstart §2 row 4; fake-runner tests for every outcome

- [X] T025 [P] [US4] Add fixture workspaces (scratch workspaces built by `crates/xtask/tests/miri.rs`) `miri-entries` (two `[[unsafe]]` entries for one crate and one for another, `miri-toolchain` set) and `miri-no-toolchain` (an entry, no key) in `crates/xtask/tests/fixtures/`
- [X] T026 [P] [US4] Contract tests in `crates/xtask/tests/miri.rs`: no entries → N/A (unchanged); entries → `cargo +<toolchain> miri --version` then one `miri test --locked -p <crate>` per distinct crate; all pass → Passed; one fails → Failed naming the crate with Miri's output; version check fails → Failed with `rustup toolchain install <toolchain> --component miri`; missing or malformed `miri-toolchain` → Failed naming the key (data-model.md `miri-toolchain`; contracts/xtask-cli.md `miri`)
- [X] T027 [US4] Implement the guardrail in `crates/xtask/src/miri.rs`, moving the current N/A logic out of `crates/xtask/src/lib.rs`
- [X] T028 [US4] Update `crates/xtask/tests/check.rs` expectations for the `miri` guardrail where its failure text changed

**Checkpoint**: `miri` N/A on the real workspace; every other outcome tested

---

## Phase 7: User Story 5 - Scheduled audits and mutation testing watch `main` (Priority: P5)

**Goal**: daily audit and weekly mutants, each keeping one tracking issue

**Independent Test**: quickstart §5; fake-runner tests for each issue transition

- [X] T029 [P] [US5] Add fixtures (inline and scratch files in `crates/xtask/tests/scheduled.rs`): `missed.txt` and `timeout.txt` samples from cargo-mutants 27.1.0, and `gh issue list --json number,createdAt` responses with zero, one, and two open issues
- [X] T030 [P] [US5] Contract tests for `mutant_findings`, `ScheduledJob::label`/`title`, and `issue_action` in `crates/xtask/tests/scheduled.rs`: one finding per missed or timed-out line with file:line location; every row of the tracking-issue state table in data-model.md, including the oldest of two open issues being updated and the body listing every finding and the run URL
- [X] T031 [P] [US5] Contract tests for `run_scheduled` and `sync_issue` in `crates/xtask/tests/scheduled.rs` with a fake runner: audit findings come from the `deny` and `audit` guardrails; mutants exit 0/2/3 are results and other statuses `Err`; `sync_issue` lists issues with `gh issue list --label <label> --state open` and issues exactly the `gh` calls for open, update (edit body + comment), close (comment + close); a `gh` failure is `Err`
- [X] T032 [US5] Implement `crates/xtask/src/scheduled.rs` (pure `issue_action` and `mutant_findings`; branch-free generic wrappers) and export from `crates/xtask/src/lib.rs`
- [X] T033 [US5] CLI tests in `crates/xtask/tests/cli.rs` for `scheduled audit|mutants --dry-run` (prints the planned action, calls no `gh`, exit 0 when clean and 1 with findings) and an unknown job (exit 2)
- [X] T034 [US5] Add the `scheduled` subcommand with `--run-url`, `--dry-run`, `--workspace` to `crates/xtask/src/main.rs`
- [X] T035 [US5] Create `.github/workflows/scheduled.yml` per contracts/workflows.md: two crons, `workflow_dispatch` input `job`, per-job `if` on repository and on the matching schedule or input, `permissions: { contents: read, issues: write }`, `GH_TOKEN: ${{ github.token }}`, pinned actions, cargo-mutants 27.1.0 install, `mutants.out` upload; confirm `source-rules` passes
- [X] T036 [US5] Run quickstart §5's dry runs locally

**Checkpoint**: both jobs runnable by hand; issue logic fully tested

---

## Phase 8: User Story 6 - The checks are required on `main` (Priority: P6)

**Goal**: the required-check list lives in the repository and a maintainer applies it

**Independent Test**: quickstart §6 dry run; fake-runner tests

- [X] T037 [P] [US6] Create `.github/required-checks.toml` per data-model.md (`repository`, `ruleset = "protect main"`, `integration-id = 15368`, the four checks)
- [X] T038 [P] [US6] Add fixtures (inline in `crates/xtask/tests/required_checks.rs`): the "protect main" ruleset JSON as the API returns it (with and without a `required_status_checks` rule), a ruleset list, and check-runs responses with all and with some checks reported
- [X] T039 [P] [US6] Contract tests in `crates/xtask/tests/required_checks.rs`: `parse_required_checks` accepts the file and rejects empty `checks`, duplicates, and a missing key (data-model.md `RequiredChecks.repository`, `RequiredChecks.ruleset`, `RequiredChecks.integration-id`, `RequiredChecks.checks`); `ruleset_with_checks` adds or replaces only the `required_status_checks` rule, keeps every other rule, condition, and bypass actor, and drops read-only fields; `unreported_checks` lists exactly the missing names; `apply_required_checks` with a fake runner finds the ruleset by name, writes with `gh api -X PUT … --input <file>` unless `dry_run`, and returns unreported checks; ruleset not found and `gh` failure are `Err`
- [X] T040 [US6] Implement `crates/xtask/src/required_checks.rs` and export from `crates/xtask/src/lib.rs`
- [X] T041 [US6] CLI tests in `crates/xtask/tests/cli.rs` for `required-checks show|apply --dry-run --file <fixture>` with exit statuses per contracts/xtask-cli.md
- [X] T042 [US6] Add the `required-checks` subcommand to `crates/xtask/src/main.rs`; run `cargo xtask required-checks apply --dry-run` against the real repository and review the ruleset it would write (no write)

**Checkpoint**: ready for a maintainer to apply after merge

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T043 [P] Update `docs/contributing/engineering-standards.md`: CI section and runner table (every desktop runs the full check; mobile builds on every host), tool versions (cargo-mutants 27.1.0, Miri nightly), toolchain targets, required checks and how to apply them, `pinned-action` rule
- [X] T044 [P] Update `CONTRIBUTING.md`: what each CI check does, reproducing a failing check locally, starting scheduled jobs by hand, applying required checks (FR-012)
- [X] T045 [P] Update arc42: `docs/arc42/07_deployment_view.md` (CI runners), `docs/arc42/08_crosscutting_concepts.md` 8.14 (CI, merged coverage, mobile, Miri), `docs/arc42/09_architecture_decisions.md` (new 9.43 AD-042 "Merge coverage by source region across platforms", index row, AD-039 consequence)
- [X] T046 Update `specs/002-ci-pipeline/contracts/` if implementation refined any signature, and run the full `cargo xtask check` locally (12 PASS, `miri` N/A, coverage 100 %)
- [X] T047 Push the branch, open the pull request (only when the user says so), and verify quickstart §3–4 on GitHub: all four checks pass on the branch; a throwaway draft pull request with an untested function fails `check (*)` and `coverage` (SC-001–SC-004), every result within 30 minutes (SC-003), and a quick second push cancelling the first run (FR-009); fix any test or path failure that appears only on Windows or macOS (for example `\` separators in expected output) in the code or tests, never by skipping a platform; record results in `specs/002-ci-pipeline/progress.md`
- [X] T048 Record in `specs/002-ci-pipeline/progress.md` that applying the required checks (quickstart §6) is a maintainer step after merge, since GitHub can require only checks that have reported on `main`; the feature delivers the list and the command (FR-008), and the PR description says so

---

## Dependencies & Execution Order

- Setup (T001–T003) → Foundational (T004–T007) → stories.
- US1 (T008–T011) needs only Setup. US2 extends `ci.yml` from US1. US3 needs Foundational (T005,
  T007). US4 needs T005. US5 and US6 are independent of US2–US4. US5's workflow follows US1's pin
  rule.
- Polish after all stories; T047 only on the user's go-ahead to push; T048 last.

## Parallel Opportunities

- T002, T003; T004 with T006; test-writing tasks marked [P] within each story (different files).
- US3, US4, US5, US6 can proceed in parallel after Foundational, except edits to `lib.rs` and
  `main.rs`, which are sequential.

## Implementation Strategy

MVP is US1: the same check on all three desktop platforms. Then merged coverage (US2), mobile
builds (US3), Miri (US4), scheduled jobs (US5), and required checks (US6), each leaving the local
check green.
