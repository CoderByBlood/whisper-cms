# Implementation Plan: Performance Benchmark Suite

**Branch**: `017-performance-benchmarks` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/017-performance-benchmarks/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Twelve benchmarks live in a test program of `whisper` (research R3). The gate counts the instructions each
executes, with Valgrind, less those of its set-up (R1): in the trial, counts differed by under 0.05 % between runs.
The new guardrail `benchmarks` of `cargo xtask check` measures the working tree and the commit it started from
in one run (R4), and fails on a rise over 5 % that `benchmark-explanations.toml` does not explain (R6). CI runs
it on Linux as a required check (R7). `cargo xtask benchmarks` gives times on every desktop platform.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only
(Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: no new crate. A new tool, for the gate only and on Linux only: Valgrind 3.22 or later.

**Storage**: none.

**Testing**:
- `xtask`: contract tests of each pure function with every refusal and verdict; the command and guardrail with a
  scripted `ToolRunner`, for each way to fail and each platform; 100 % coverage.
- The benchmark program: its contract, tested by running it; each benchmark runs once as an ordinary test on
  every platform.
- End to end with real Valgrind: quickstart.md, in the Linux container and in CI.

**Target Platform**: development machines. Times on macOS, Windows, and Linux; the gate on Linux.

**Project Type**: `xtask` (tooling), tests of `whisper`, CI.

**Performance Goals**: the CI job under 15 minutes (SC-003); one benchmark locally under 2 minutes (SC-004).

**Constraints**: works offline once built; no write access in CI; no `unsafe`.

**Scale/Scope**: 12 benchmarks, two sites of 500 items.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Performance. Safety keeps its precedence: a regression it needs is explained and merged. |
| 2 | Evidence that new abstractions are zero-cost | VIII | No abstraction in the product. This feature provides the evidence for others (VIII.4). |
| 3 | Crates added or changed, circle of each, edges inward | I | None added. Changed: `xtask` (outside the circles), tests of `whisper`. No new edge. |
| 4 | New `dyn` uses | II | None; a benchmark's work is a function pointer. |
| 5 | New dependencies | III | No crate. Valgrind is a separate program, GPL-2.0, neither linked nor shipped. |
| 6 | Data stores | IV | None. |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Nothing changes. |
| 9 | Trust boundaries and capabilities | IX | None changes. The gate runs the code of a pull request, as the other checks do, with `contents: read` and no secrets. |
| 10 | Content/configuration only through Git; schemas validated | X | No site data. The explanations file is checked strictly. |
| 11 | Deterministic, no global mutable state | XI | Yes: fixed input and dates; the verdict does not use time. |
| 12 | Administration local-first | XII | Not affected. |
| 13 | Tracing, typed errors, containment | XIII | Benchmarks join the tests XIII.1 asks for. |
| 14 | New `unsafe` | XIV | None; this ruled out Valgrind's client requests (R1). |
| 15 | Pure logic, no panics, documented | XV | Parsing, comparing, and rendering are pure; running tools is at the edge. |
| 16 | Contracts and their tests | XVI | contracts/. No new port: `ToolRunner` exists. Benchmarks live in `tests/`. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes, for `xtask`. The benchmark program is test code. |
| 18 | Platforms and how each is built and tested | XVIII | Each benchmark runs as a test on macOS, Windows, and Linux. The gate is Linux only, as `timing` is in CI; the code it measures is shared. |
| 19 | Within core scope | Scope | Development tooling; nothing ships. |
| 20 | Quality targets affected | Targets | Request latency and rebuild time get a guard on every change. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** no unexplained regression in the benchmark suite. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, timing on Linux, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 08.3 (how performance is verified, and that policy decisions are measured now); 09 (AD-063 "Performance is gated on instructions, compared with the commit a change starts from"); 10.5 (benchmarking); 11 (R-04 mitigation; TD-32: what instructions do not show); 12 (glossary). No diagram changes. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| Parsing, comparing, and rendering; `benchmarks_command`; `GuardrailName::Benchmarks` | xtask | types, fns | contracts/xtask-lib.md |
| Guardrail, `cargo xtask benchmarks`, `benchmark-explanations.toml`, CI job | xtask | CLI, file, workflow | contracts/xtask-cli.md |
| The benchmark program | whisper (tests) | program | contracts/benchmark-program.md |

## Dependency Register

No crate is added.

## Data Store Register

No data store is added or changed.

## Dispatch and Unsafe Register

No `dyn` and no `unsafe`.

## Project Structure

### Documentation (this feature)

```text
specs/017-performance-benchmarks/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── benchmark-program.md
│   ├── xtask-cli.md
│   └── xtask-lib.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── whisper/
│   ├── Cargo.toml (test target `benchmarks`, harness = false)
│   ├── tests/benchmarks/main.rs, sites.rs, {ingestion,resolution,rendering,policy}.rs (new)
│   └── tests/benchmarks/contract.rs (new: the program's contract, which it tests of itself)
└── xtask/
    ├── src/benchmarks.rs and src/benchmarks/{describe,explain,compare,measure}.rs (new)
    ├── src/{lib,main,report,tools}.rs
    └── tests/it/benchmarks.rs (new); check, cli, report (extended)
benchmark-explanations.toml (new, without entries)
.github/workflows/ci.yml, .github/required-checks.toml
docs/contributing/engineering-standards.md, docs/changelog.md, docs/arc42/08, 09, 10, 11, 12
```

**Structure Decision**: the benchmarks go where every adapter may already be used together, the tests of the
composition root; the gate goes with the other guardrails.

## Complexity Tracking

No violations.

**Spec wording changed by this plan**, to be approved with it:

1. FR-003: a benchmark that does too little work to be measured precisely is refused (research R1).
2. User Story 1: no longer says that small rises which add up are caught. One under the tolerance is not; the
   timing tests' fixed limits are what stops those (research R2).
