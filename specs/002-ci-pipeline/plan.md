# Implementation Plan: Continuous Integration Pipeline

**Branch**: `002-ci-pipeline` | **Date**: 2026-12-16 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/002-ci-pipeline/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command. It is the WhisperCMS project override of the Spec Kit core template and follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Run `cargo xtask check` unchanged on fresh GitHub-hosted macOS, Windows, and Linux runners for
every pull request and push to `main`, then merge the three platforms' coverage and check the
100 % threshold on the merged result. Everything CI needs beyond the check becomes a contract-tested
`xtask` subcommand, so the workflows only call commands: `coverage export` and `coverage merge`,
`scheduled audit|mutants` (with tracking issues), and `required-checks apply|show` (which updates
the existing "protect main" ruleset). Two guardrails are added or completed and run locally too:
`mobile` builds the admin-client crates for the Android and iOS targets pinned in
`rust-toolchain.toml`, and `miri` runs allowlisted `unsafe` crates under a pinned nightly. A new
`pinned-action` source rule requires every third-party action to be pinned to a commit.

## Technical Context

**Language/Version**: Rust 1.100.1 pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. Workflows in GitHub Actions YAML.

**Primary Dependencies**: `serde_json` 1 added to `xtask` (already in the lock file through `cargo_metadata`); existing `clap`, `serde`, `toml`. External tools: `cargo-llvm-cov` 0.9.4, `cargo-deny` 0.22.3, `cargo-audit` 0.23.0, `cargo-mutants` 27.1.0 (scheduled job only), `gh` (runners and maintainers), Miri on a pinned nightly (only when an `[[unsafe]]` entry exists).

**Storage**: N/A. Files only: `rust-toolchain.toml`, `[workspace.metadata.xtask]`, `.github/required-checks.toml`, coverage exports (CI artifacts).

**Testing**: Contract tests in `crates/xtask/tests/` with the fake `ToolRunner` for every external tool (`cargo`, `gh`, `cargo mutants`), JSON fixtures for llvm-cov and GitHub API responses, and fixture workspaces; 100 % line/region/function coverage, no exclusions. The workflows are validated by running them on this feature's pull request (quickstart §3–4).

**Target Platform**: CI on macOS, Windows, Linux. The `mobile` guardrail builds `domain` and `application` for `aarch64-linux-android`, `x86_64-linux-android`, `aarch64-apple-ios`, `aarch64-apple-ios-sim`, `x86_64-apple-ios` on every desktop host.

**Project Type**: Tooling crate `xtask` (outside the circles; depends on no workspace crate) plus repository configuration.

**Performance Goals**: Every pull request result within 30 minutes (SC-003); the local check stays under 5 minutes after the first build (feature 01 SC-005), the `mobile` guardrail adding about 30 s.

**Constraints**: CI calls the same command as local use (FR-002); no secrets; third-party actions pinned to commits; least permissions; no logic in workflow shell beyond calling `xtask`.

**Scale/Scope**: 2 workflows, 4 required checks, 5 mobile targets, ~2 000 lines in `xtask`.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety and DX: makes every merge gate enforced on every platform. No effect on higher priorities. |
| 2 | Evidence that new abstractions are zero-cost | VIII | N/A: development tooling only, not in the product. |
| 3 | Crates added or changed, circle of each, edges inward | I | `xtask` changed (tooling, no workspace dependencies, nobody depends on it). No other crate changes. `[workspace.metadata.xtask]` is metadata, not an edge. |
| 4 | New `dyn` uses | II | None. `ToolRunner` stays generic. |
| 5 | New dependencies | III | `serde_json` (Dependency Register). |
| 6 | Data stores | IV | N/A. |
| 7 | Extension write paths | V | N/A. |
| 8 | No model on the request path | VI | Yes: no request path exists. |
| 9 | Trust boundaries and capabilities | IX | CI jobs get `contents: read`; only the scheduled jobs get `issues: write`; pull requests from forks get no secrets and none are used; actions pinned to commits; `persist-credentials: false`; the cache is written only from `main`. Changing repository settings needs a maintainer's own administrator rights, never a stored token. |
| 10 | Content/configuration only through Git | X | N/A. |
| 11 | Deterministic, no global mutable state | XI | Yes: the merge sorts its output; no global state. |
| 12 | Administration local-first | XII | N/A. |
| 13 | Tracing, typed errors, containment | XIII | Yes: every failure is a finding or an `Err` with a message naming the file, key, or tool; tools are contained behind `ToolRunner`. Tracing N/A for a command-line tool, as in feature 01. |
| 14 | New `unsafe` | XIV | None. The `miri` guardrail now enforces XIV.5 for future entries. |
| 15 | Pure logic, no panics, documented | XV | Yes: decisions (`merge_coverage`, `issue_action`, `ruleset_with_checks`, `unreported_checks`) are pure functions; I/O stays at the edges; workspace lint table applies. |
| 16 | Contracts and their tests | XVI | `contracts/xtask-lib.md`, `contracts/xtask-cli.md`, `contracts/workflows.md`; each library contract has tests in `crates/xtask/tests/`; the CLI is tested through `assert`-style process tests as in feature 01. No new port, so no `testkit` change. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. This feature also delivers XVII.4: coverage merged across the platform matrix. |
| 18 | Platforms and how each is built and tested | XVIII | `xtask` and the whole workspace are built and tested on macOS, Windows, Linux in CI; `domain` and `application` built for Android, iOS, iPadOS (XVIII.5). |
| 19 | Within core scope | Scope | Yes: project infrastructure. |
| 20 | Quality targets affected | Targets | Coverage (merged 100 %), unsafe code (Miri), dependency hygiene (daily audit); verified by quickstart §1–6. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on as required CI checks:** fmt, clippy, tests on every desktop platform including the dependency-graph test, merged coverage, `#[cfg(test)]` and target-cfg rules, `dyn`/`unsafe` allowlists, dependency policy, arc42 updated in this change. **Implemented but N/A:** undefined-behavior check (no `unsafe` entries yet). **Still not applicable:** model-free request-path invariant tests (18), model-disabled suite (68), index-rebuild equivalence (17), benchmarks (10), mobile tests on devices/simulators (41). The defect-link gate is a review rule, unchanged. |
| 22 | arc42 sections and diagrams | Docs | 07 (deployment: CI runners), 08.14 (Local Check → also CI, merged coverage), 09: new AD-042 "Merge coverage by source region across platforms" and an AD-039 consequence update; no diagram changes. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `GuardrailName::Mobile`, `ALL` (13) | xtask | public enum | Run order in `contracts/xtask-cli.md` |
| `parse_settings`, `toolchain_targets`, `XtaskSettings` | xtask | public fn | Settings and targets; errors name the key |
| `mobile` guardrail | xtask | CLI | Builds admin-client crates per target; N/A without targets |
| `miri` guardrail (completed) | xtask | CLI | Runs Miri per allowlisted crate; install hint when missing |
| `pinned-action` source rule | xtask | CLI | Unpinned `uses:` is a finding with file and line |
| `export_from_llvm_json`, `export_to_json`, `export_from_json`, `merge_coverage`, `MergedCoverage` | xtask | public fn | data-model.md coverage rules |
| `coverage export`, `coverage merge` | xtask | CLI | Exit 1 below 100 % or on bad input |
| `ScheduledJob`, `run_scheduled`, `mutant_findings`, `issue_action`, `sync_issue` | xtask | public fn | data-model.md tracking-issue state table |
| `scheduled audit\|mutants` | xtask | CLI | Exit 1 on findings or tool failure; `--dry-run` |
| `RequiredChecks`, `parse_required_checks`, `ruleset_with_checks`, `unreported_checks`, `apply_required_checks` | xtask | public fn | Keeps every other ruleset rule; reports unreported checks |
| `required-checks apply\|show` | xtask | CLI | Exit 1 on `gh` failure or missing ruleset |
| `ci.yml`, `scheduled.yml` | repository | workflow | `contracts/workflows.md` |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `serde_json` 1 | xtask | Read llvm-cov JSON and GitHub API responses; write exports and the ruleset | The standard Rust JSON crate, actively maintained, MIT/Apache-2.0, no open advisories; already in the lock file (1.0.157) through `cargo_metadata`, so the graph gains only a direct edge. Tooling only, never in a product binary. |

## Project Structure

### Documentation (this feature)

```text
specs/002-ci-pipeline/
├── plan.md, research.md, data-model.md, quickstart.md, progress.md
├── contracts/ (xtask-cli.md, xtask-lib.md, workflows.md)
└── tasks.md   (from /speckit-tasks)
```

### Source Code (repository root)

```text
.github/
├── workflows/ci.yml            # check matrix + coverage merge
├── workflows/scheduled.yml     # daily audit, weekly mutants
└── required-checks.toml        # required checks on main
Cargo.toml                      # + serde_json workspace dep, [workspace.metadata.xtask]
rust-toolchain.toml             # + targets (5 mobile targets)
crates/xtask/
├── src/
│   ├── settings.rs             # XtaskSettings, toolchain_targets
│   ├── mobile.rs               # mobile guardrail
│   ├── miri.rs                 # miri guardrail (moved out of lib.rs)
│   ├── coverage.rs             # export, merge
│   ├── scheduled.rs            # scheduled jobs, tracking issues
│   ├── required_checks.rs      # ruleset update
│   ├── source_rules.rs         # + pinned-action
│   ├── report.rs, lib.rs, main.rs  # + Mobile, new subcommands
└── tests/
    ├── settings.rs, mobile.rs, miri.rs, coverage.rs, scheduled.rs, required_checks.rs
    ├── source_rules.rs, check.rs, cli.rs   # extended
    └── fixtures/ (llvm-cov JSON, GitHub API JSON, workspaces with metadata/workflows)
docs/contributing/engineering-standards.md, CONTRIBUTING.md, docs/arc42/07, 08, 09
```

**Structure Decision**: Only `xtask` changes among crates; it keeps no workspace dependencies. No
new dependency edges between workspace crates.

## Complexity Tracking

None.

## Post-design Constitution Check

Re-evaluated after Phase 1: every row still holds. The design moves all decisions into pure,
tested functions in `xtask` (XV, XVI) and leaves the workflows as declarative calls. Open item
carried into implementation: choose and record the Miri nightly date (research R6).
