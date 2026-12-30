# Implementation Plan: [FEATURE]

**Branch**: `[###-feature-name]` | **Date**: [DATE] | **Spec**: [link]

**Input**: Feature specification from `/specs/[###-feature-name]/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow. It is the WhisperCMS project override of the Spec Kit core template and follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

[Extract from feature spec: primary requirement + technical approach from research]

## Technical Context

<!--
  ACTION REQUIRED: Replace the content in this section with the technical details
  for this feature. Values already fixed by the constitution are pre-filled; keep
  them unless the constitution is amended.
-->

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: [Crates added or used, each justified in the Dependency Register below (Principle III), or NEEDS CLARIFICATION]

**Storage**: [Git (content/configuration, Principle X) and/or which data store — content index (derived) or operational store (authoritative) — per Principle IV; engine named in the Data Store Register, or N/A]

**Testing**: Contract tests in each crate's `tests/` directory and doctests (Principle XVI); 100 % line/region/function coverage merged across platforms, no exclusions (Principle XVII); [property-based, invariant, fuzz, benchmark tests as applicable]

**Target Platform**: [Server: macOS, Windows, Linux | Admin and authoring: macOS, Windows, Linux, Android, iOS, iPadOS | both — per Principle XVIII]

**Project Type**: [crate(s) in which circle: domain / application / adapter / binary — per Principle I]

**Performance Goals**: [Affected quality targets from the constitution, e.g. p95 < 50 ms, startup < 1 s, or N/A]

**Constraints**: [e.g. offline-capable (XII), model-free request path (VI), no JIT on iOS/iPadOS (XVIII.4), zero-cost (VIII)]

**Scale/Scope**: [e.g. medium site < 1 000 posts; large rebuild 10 000 pages]

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority (must be none or mitigated) | VII | [Safety / Performance / UX / DX — impact] |
| 2 | Evidence that new abstractions are zero-cost | VIII | [benchmark/profiling plan or N/A] |
| 3 | Crates added or changed, the circle of each, and that every dependency edge points inward | I | [list] |
| 4 | Every new `dyn` use and why static dispatch is impossible | II | [none / Dispatch Register] |
| 5 | Every new dependency with its reason, or justification for writing it ourselves | III | [Dependency Register] |
| 6 | Every new data store or engine change: classification, engine and rationale, owner crate, backup or rebuild | IV | [Data Store Register or N/A] |
| 7 | The server creates only operational data and never writes to Git; what extensions do there by themselves is declared and approved; in admin clients they only prepare changes | V | [N/A or description] |
| 8 | Request-path use cases take no model-gateway port and request-path host interfaces expose no model operation; no model call or wait on the request path | VI | [Yes/No] |
| 9 | Trust boundaries and capabilities touched; extensions stay sandboxed and policy-checked | IX | [description] |
| 10 | Content/configuration changes persist only through Git; schemas validated | X | [Yes/No/N/A] |
| 11 | Startup and delivery remain deterministic; no global mutable state | XI | [Yes/No] |
| 12 | Administration remains local-first and offline-capable; only data that plugins keep on a server is administered online | XII | [Yes/No/N/A] |
| 13 | Tracing, typed errors, and containment for new code paths | XIII | [Yes/No] |
| 14 | Every new `unsafe` use and why no safe alternative exists | XIV | [none / Unsafe Register] |
| 15 | Domain/application logic pure; no `unwrap`/`expect`/`panic!`/`unreachable!`/`todo!`/`unimplemented!`/unchecked indexing; illegal states unrepresentable; public items documented | XV | [Yes/No] |
| 16 | Contracts added or changed, and the contract tests that cover them; each new port has a fake and a conformance suite in `testkit` | XVI | [list] |
| 17 | 100 % coverage reachable through contracts alone; no exclusions | XVII | [Yes/No] |
| 18 | Platforms each changed component runs on, and how each is built and tested in CI | XVIII | [list] |
| 19 | Within core scope (not on the out-of-core-scope list), or justified as a core primitive | Scope | [Yes/justification] |
| 20 | Quality targets affected and how each is verified | Targets | [list] |
| 21 | Merge gates this feature adds or switches on, and gates still not applicable (with the feature that will introduce each) | Gates | [list] |
| 22 | `docs/arc42/` sections and diagrams to update | Docs | [list or N/A] |

## Contracts

<!--
  List every public trait and public function/method signature this feature adds
  or changes. These are what the tests verify (Principle XVI). Detail goes in
  contracts/ during Phase 1.
-->

| Contract | Crate | Kind (port trait / public fn / CLI / HTTP) | Documented behavior and errors |
|----------|-------|--------------------------------------------|--------------------------------|
| [e.g. `ContentRepository`] | [application] | [port trait] | [summary] |

## Dependency Register

<!-- Principle III. One row per new crate dependency. Remove section if none. -->

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| [name] | [crate] | [purpose] | [reason] |

## Data Store Register

<!-- Principle IV. One row per new store or engine change. Remove section if none. -->

| Store | Classification | Engine and rationale | Owner crate | Backup / rebuild procedure |
|-------|----------------|----------------------|-------------|----------------------------|
| [content index] | [derived] | [engine — why] | [adapter-index] | [`rebuild-index` from Git] |

## Dispatch and Unsafe Register

<!-- Principles II and XIV. Remove section if none. -->

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| [crate::module] | [dyn] | [reason] | [entry] |

## Project Structure

### Documentation (this feature)

```text
specs/[###-feature]/
├── plan.md              # This file (/speckit-plan command output)
├── research.md          # Phase 0 output (/speckit-plan command)
├── data-model.md        # Phase 1 output (/speckit-plan command)
├── quickstart.md        # Phase 1 output (/speckit-plan command)
├── contracts/           # Phase 1 output (/speckit-plan command)
└── tasks.md             # Phase 2 output (/speckit-tasks command - NOT created by /speckit-plan)
```

### Source Code (repository root)

<!--
  ACTION REQUIRED: Replace the tree below with the crates this feature touches.
  The workspace is layered per Principle I; dependencies point inward only.
  Tests live in each crate's tests/ directory (Principle XVI) — never in
  #[cfg(test)] modules inside src/.
-->

```text
crates/
├── domain/                 # entities, value objects, rules — pure, no I/O
│   ├── src/
│   └── tests/              # contract tests for public domain API
├── application/            # use cases + port traits
│   ├── src/
│   └── tests/              # contract tests for use cases, using testkit fakes
├── testkit/                # port fakes + conformance suites; dev-dependency only
│   ├── src/                # fakes/[port].rs, conformance/[port].rs
│   └── tests/              # runs each conformance suite against its fake
├── adapter-[concern]/      # implements application ports (e.g. adapter-git, adapter-index)
│   ├── src/
│   └── tests/              # runs the port conformance suite against this adapter
└── [binary]/               # composition root: wires concrete adapters
    ├── src/
    └── tests/              # CLI/HTTP contract tests
```

**Structure Decision**: [Name the crates touched, their circle, and the allowed dependency edges added]

## Complexity Tracking

> **Fill ONLY if Constitution Check has deviations that must be justified. Principles VII and IX admit none.**

| Rule departed from | Why Needed | Compliant Alternative Rejected Because |
|--------------------|------------|----------------------------------------|
| [e.g. II.2 `dyn` for runtime plugin instances] | [current need] | [why static dispatch is impossible] |
| [e.g. XIV.1 `unsafe` for platform FFI] | [specific problem] | [why no safe crate or construct works] |
