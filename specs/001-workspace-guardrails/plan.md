# Implementation Plan: Workspace Skeleton and Local Guardrails

**Branch**: `001-workspace-guardrails` | **Date**: 2026-12-16 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/001-workspace-guardrails/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow. It is the WhisperCMS project override of the Spec Kit core template and follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Create the Cargo workspace (`domain`, `application`, `testkit`, the `whisper` binary) and an `xtask`
development-tooling crate whose `cargo xtask check` runs every local guardrail: toolchain, format,
lints, tests, doctests, 100 % coverage, dependency graph, `dyn`/`unsafe` allowlist, source rules,
dependency policy, audit, and Miri (not applicable until the first `unsafe` entry). `xtask` is
written as a tested functional core over a `ToolRunner` port, so the guardrails meet the same
standards as product code. See [research.md](research.md).

## Technical Context

**Language/Version**: Rust 1.100.1 (pinned in `rust-toolchain.toml`), edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: `clap` (both binaries); `cargo_metadata`, `syn`, `proc-macro2`, `toml`, `serde` (`xtask` only). External tools: `cargo-llvm-cov` 0.9, `cargo-deny` 0.22, `cargo-audit` 0.23. See the Dependency Register.

**Storage**: N/A

**Testing**: Contract tests in each crate's `tests/` directory and doctests (Principle XVI); 100 % line/region/function coverage, no exclusions (Principle XVII), measured locally on one platform in this feature and merged across platforms from feature 02; fixture workspaces for the `xtask` checks

**Target Platform**: Development on macOS, Windows, and Linux. `domain` and `application` stay platform-independent; building them for mobile targets starts in feature 02.

**Project Type**: `domain` (domain), `application` (application), `testkit` (test kit), `whisper` (binary), `xtask` (development tooling, outside the circles)

**Performance Goals**: Full local check under 5 minutes after the first build (SC-005)

**Constraints**: Portable across the three desktop platforms; no silent skips; works offline except for advisory updates

**Scale/Scope**: Five crates; ~12 guardrails; no product behavior yet

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

Checked before research and re-checked after design: no change.

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority (must be none or mitigated) | VII | Safety and DX — enforces Safety rules from the first change; no effect on any higher priority |
| 2 | Evidence that new abstractions are zero-cost | VIII | N/A — the only abstraction, `ToolRunner`, is in development tooling and statically dispatched |
| 3 | Crates added or changed, the circle of each, and that every dependency edge points inward | I | `domain`, `application`, `testkit`, `whisper` in their circles; `xtask` outside the circles (Complexity Tracking). No edges between workspace crates yet; the dependency-graph test enforces the layout table |
| 4 | Every new `dyn` use and why static dispatch is impossible | II | None |
| 5 | Every new dependency with its reason, or justification for writing it ourselves | III | Dependency Register |
| 6 | Every new data store or engine change: classification, engine and rationale, owner crate, backup or rebuild | IV | N/A |
| 7 | Extension write paths go only through change proposals; the approval policies that decide them; proposals no policy covers wait for a human | V | N/A — no extensions |
| 8 | Request-path use cases take no model-gateway port and request-path host interfaces expose no model operation; no model call or wait on the request path | VI | Yes — no request path exists |
| 9 | Trust boundaries and capabilities touched; extensions stay sandboxed and policy-checked | IX | None touched |
| 10 | Content/configuration changes persist only through Git; schemas validated | X | N/A |
| 11 | Startup and delivery remain deterministic; no global mutable state | XI | Yes — no global state; `xtask` results depend only on the workspace and tool outputs |
| 12 | Administration remains local-first and offline-capable | XII | N/A |
| 13 | Tracing, typed errors, and containment for new code paths | XIII | Yes for typed errors (`ToolError`, findings instead of panics); tracing arrives in feature 03 and is N/A for development tooling |
| 14 | Every new `unsafe` use and why no safe alternative exists | XIV | None; `unsafe_code` forbidden in every crate |
| 15 | Domain/application logic pure; no `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!`/`unimplemented!`/unchecked indexing; illegal states unrepresentable; public items documented | XV | Yes — enforced by the lint table this feature adds |
| 16 | Contracts added or changed, and the contract tests that cover them; each new port has a fake and a conformance suite in `testkit` | XVI | Contracts table; no application port yet. `ToolRunner` is internal to `xtask`, so its fake lives in `xtask`'s tests, not in `testkit` |
| 17 | 100 % coverage reachable through contracts alone; no exclusions | XVII | Yes — CLI tests run the binaries; `xtask` checks are tested through their public functions with fixtures |
| 18 | Platforms each changed component runs on, and how each is built and tested in CI | XVIII | Desktop development platforms, run locally by `cargo xtask check`; CI matrix and mobile builds in feature 02 |
| 19 | Within core scope (not on the out-of-core-scope list), or justified as a core primitive | Scope | Yes |
| 20 | Quality targets affected and how each is verified | Targets | Unsafe code (0): lint + allowlist guardrail. Coverage (100 %): coverage guardrail. Check time < 5 min: timed in quickstart |
| 21 | Merge gates this feature adds or switches on, and gates still not applicable (with the feature that will introduce each) | Gates | **On:** fmt and clippy; tests (local, one platform); coverage 100 % (local); no `#[cfg(test)]` in `src/`; `dyn`/`unsafe` allowlist; dependency policy and audit; dependency-graph test. **Not yet:** tests on every platform and merged coverage (02); Miri (first `[[unsafe]]` entry); benchmarks (17); index-rebuild equivalence (10); request-path invariants (18); model-disabled suite (68). The defect-fix and arc42 gates apply as always |
| 22 | `docs/arc42/` sections and diagrams to update | Docs | 05 (crate table: `xtask` row), 08.14 (local check), 09 (AD-041 `xtask` for guardrails); `docs/contributing/engineering-standards.md` (versions, lint additions, allowlist format, local command, layout row). No diagram changes |

## Contracts

| Contract | Crate | Kind (port trait / public fn / CLI / HTTP) | Documented behavior and errors |
|----------|-------|--------------------------------------------|--------------------------------|
| `whisper` command line | whisper | CLI | [contracts/whisper-cli.md](contracts/whisper-cli.md) |
| `cargo xtask check` | xtask | CLI | [contracts/xtask-cli.md](contracts/xtask-cli.md) |
| `allowlist.toml` | xtask | file format | [contracts/allowlist-format.md](contracts/allowlist-format.md) |
| `check`, `parse_banned_list`, `dependency_graph_findings`, `parse_allowlist`, `allowlist_findings`, `source_rule_findings`, `Report`, `ToolRunner`, `ProcessRunner` | xtask | public fn / trait | [contracts/xtask-lib.md](contracts/xtask-lib.md) |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `clap` 4.6 (`derive`) | whisper, xtask | Command-line parsing, help, version, usage errors | De-facto standard, actively maintained, MIT OR Apache-2.0, no open advisories |
| `cargo_metadata` 0.23 | xtask | Resolved dependency graph | Official-format parser maintained by the Rust tooling community; MIT |
| `syn` 3 (`full`, `visit`, `parsing`) | xtask | Parse Rust sources for `dyn`, `unsafe`, `cfg`, coverage attributes | The standard Rust parser; MIT OR Apache-2.0 |
| `proc-macro2` 1 (`span-locations`) | xtask | Line numbers for findings | Companion to `syn`; MIT OR Apache-2.0 |
| `toml` 1.2, `serde` 1 (`derive`) | xtask | Parse `allowlist.toml` and the banned list | Standard; MIT OR Apache-2.0 |

None of these is used by `domain`, `application`, or `testkit`. The set has no duplicate versions;
all licences are on the allowlist (research R7).

## Project Structure

### Documentation (this feature)

```text
specs/001-workspace-guardrails/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── whisper-cli.md
│   ├── xtask-cli.md
│   ├── xtask-lib.md
│   └── allowlist-format.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.toml                  # workspace: members, package defaults, lint table, dependency versions
Cargo.lock
rust-toolchain.toml         # 1.100.1 + rustfmt, clippy, llvm-tools-preview
rustfmt.toml                # style edition 2024, max width 100
clippy.toml                 # panicking constructs allowed in #[test] functions only
deny.toml                   # advisories, licences, bans, sources
allowlist.toml              # empty: no reviewed dyn or unsafe uses
.cargo/config.toml          # adds the `xtask` alias to the existing diagram aliases
crates/
├── domain/                 # crate documentation only; no items yet
│   └── src/lib.rs
├── application/            # crate documentation only; no items yet
│   └── src/lib.rs
├── testkit/                # dev-dependency only
│   └── src/{lib.rs, fakes/mod.rs, conformance/mod.rs}
├── whisper/                # composition root and CLI
│   ├── src/main.rs
│   └── tests/cli.rs
└── xtask/                  # guardrails (development tooling)
    ├── banned-core-crates.toml
    ├── src/{lib.rs, main.rs, report.rs, runner.rs, workspace.rs,
    │        dependency_graph.rs, allowlist.rs, source_rules.rs, tools.rs}
    └── tests/
        ├── fixtures/       # small workspaces, each with one violation
        ├── cli.rs
        ├── report.rs
        ├── runner.rs
        ├── check.rs
        ├── dependency_graph.rs
        ├── allowlist.rs
        └── source_rules.rs
```

**Structure Decision**: Four product crates in their circles plus `xtask`. No dependency edges
between workspace crates are added: nothing needs them yet, and each later feature adds the edges
it uses. `domain`, `application`, and `testkit` contain only documented module structure, so they
have no executable code to cover until later features add it.

## Complexity Tracking

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| I.1 lists the workspace's circles and has no place for development tooling; `xtask` is a fifth crate outside them | The guardrails need tested, portable logic (research R1) | Scripts are not portable or testable; putting the checks in a product crate would ship tooling or mix it into a circle. `xtask` depends on no workspace crate and nothing depends on it, so no edge points outward and the dependency-graph test enforces that |

## Spec Changes

Planning found two places where the approved spec had to change. The user approved both with the
plan on 2026-12-16, and `spec.md` is updated:

1. **FR-001** says the workspace contains exactly `domain`, `application`, `testkit`, and `whisper`.
   It must also list `xtask`, the development-tooling crate that provides the single command.
2. **FR-013** says `testkit` has "its own tests". With no ports yet, `testkit` has no code to test;
   its tests arrive with its first fake and conformance suite. It should say the crate and its
   module structure exist, and that tests come with the first fake.
