---

description: "Tasks for feature 021: Extension sandbox host"
---

# Tasks: Extension Sandbox Host

**Input**: Design documents from `/specs/021-extension-sandbox-host/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story. P1: US1, US2; P2: US3; P3: US4, US5.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`. Tests that capture telemetry are in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included.
- **Time in tests:** ordinary tests never depend on how fast a machine is: they give the adapter limits of their own, and reach `OutOfTime` with a limit of zero. Real time is measured only in modules `*_timing`.
- **Coverage:** every platform reaches 100 % on its own; run `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type.field`, or as research R-numbers; the rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 Add `wasmi`, `wat`, and `wasm-smith` to `Cargo.toml` with the features of the plan's register, and `wasmparser` at the version that `wasmi` uses; `[profile.dev.package.wasmi] opt-level = 3`; create `crates/adapter-sandbox/` (`Cargo.toml`, `src/lib.rs`, `tests/it/main.rs`); add it to `admin-client-crates`; add `wasmi` to `crates/xtask/banned-core-crates.toml`; adapt `crates/adapter-wasm/src/{lib,work}.rs` to the older parser. `cargo deny check`, the mobile builds, and the existing tests of `adapter-wasm` pass.

---

## Phase 2: Foundational (blocking)

**Purpose**: The rules as pure types, the ports, and what a module is.

### Domain

- [X] T002 [P] Write `crates/domain/tests/it/extension_access.rs`: names and import modules of every `Capability`; `Access::decide` for each combination of requested, optional, and granted, with every missing one named, and needless grants in neither set; `HostInterface::misuses` for each `Misuse`.
- [X] T003 Implement T002 in `crates/domain/src/extension/{capability,access,interface}.rs`: `data-model.md` `Capability`, `Access.granted`, `Access.denied`, `ModuleShape.imports`, `ModuleShape.exports`, `ModuleShape.memory`, `Misuse`, and `HostInterface.CURRENT`, with `Manifest.capabilities` in `crates/domain/src/extension/manifest.rs`.
- [X] T004 [P] Extend `crates/domain/tests/it/policy.rs`, then implement `crates/domain/src/policy/grants.rs`, and `with_grants` and `granted` in `crates/domain/src/policy/set.rs`, and their lines in `crates/domain/src/policy/fingerprint.rs`: `data-model.md` `Grants.extension`, `Grants.capabilities`; the fingerprint without grants is the one of before.
- [X] T005 [P] Define `crates/domain/src/extension/limits.rs` with `data-model.md` `InvocationLimits.WORK`, `.TIME`, `.PORTION`, `.MEMORY`, `.TABLE_ENTRIES`, `.DEPTH`, `.STACK`, `.AT_ONCE`, `.LINE`, `.LINES`, `.LINES_A_MINUTE`, and `Ending`; tests in `crates/domain/tests/it/extension_access.rs` of which endings are failures, and that the limits are consistent with each other.

### Modules, manifest, and policy file

- [X] T006 Change `ModuleReader` in `crates/application/src/extensions/ports.rs` to give a `ModuleShape`, with its fake, its suite `crates/testkit/src/conformance/module_reader.rs`, and `crates/testkit/src/packages.rs`, which learns to make modules with imports and entry points. The suite has: imports and exports of every kind; at most 1,000 imports; a start section, vector instructions, and a memory that begins too large refused, each with its reason. Then implement it in `crates/adapter-wasm/src/lib.rs` (research R2).
- [X] T007 Extend `crates/application/tests/it/extension_manifest.rs` with every problem of `[capabilities.<name>]`, its position, and a suggestion; then implement the setting in `crates/application/src/extensions/manifest.rs`, no longer reserved.
- [X] T008 [P] Write `crates/application/tests/it/policy_grants.rs` with every problem of a file of `kind = "grants"`, `"*"` and an extension in two files among them; then implement it in `crates/application/src/policy/{schema,validate}.rs` and `crates/application/src/policy.rs`; its table in `docs/guide/policy.md`, which the existing test compares.
- [X] T009 Add the `ProblemCode`s of `data-model.md` *Reasons* to `crates/application/src/configuration/problem.rs`; extend `crates/application/tests/it/extension_check.rs` with each `Misuse` and each new refusal, alone and together; then compare shape and requests in `crates/application/src/extensions/check.rs`. Text from a module that a problem shows is escaped.

### Quarantine, allowance, and ports

- [X] T010 [P] Write `crates/domain/tests/it/extension_health.rs` for every row of the table of `data-model.md` `Health`, and its laws as property tests; then implement `crates/domain/src/extension/health.rs`: `Health.Working`, `Health.Resting`, `Health.OnTrial`.
- [X] T011 [P] Write `crates/domain/tests/it/extension_voice.rs`, then implement `crates/domain/src/extension/voice.rs`: `data-model.md` `Voice`, with at most the lines of a minute allowed in any minute that began, and whether the log has to say that lines are left out.
- [X] T012 Define `Sandbox`, `EntryPoint`, `Invocation`, `SandboxError`, `ExtensionStates`, and `ExtensionState` in `crates/application/src/extensions/sandbox.rs` as contracts/library-api.md; `FakeSandbox` and `FakeExtensionStates` in `crates/testkit/src/fakes/`; suites `crates/testkit/src/conformance/{sandbox,extension_states}.rs`; the fakes run through them in `crates/testkit/tests/it/sandbox_conformance.rs`. Needs T010 and T011.

**Checkpoint**: everything that decides is there and tested; nothing runs yet.

---

## Phase 3: User Story 1 - An extension cannot harm the site (P1) 🎯 MVP

**Goal**: `adapter-sandbox` runs modules, and nothing a module does reaches beyond its instance and limits.

**Independent Test**: each attacker ends as it must, within its limits, and a well-behaved module beside it runs as before.

- [X] T013 [US1] Write `crates/testkit/src/attackers.rs`: the modules of research R12 in text form, each with the ending it must have; a test in `crates/testkit/tests/it/` that each one translates.
- [X] T014 [US1] Run the suite `sandbox` in `crates/adapter-sandbox/tests/it/conformance.rs`, and write `crates/adapter-sandbox/tests/it/{isolation,limits}.rs`: every attacker, twice; memory, globals, and tables of one invocation are not in the next (FR-002); two extensions side by side; each of `InvocationLimits` at and one beyond; the same work on first and later calls and for every size of a portion (R3, R4); 16 invocations at once, and one more that is `Busy`; a fault while others run; hostile arguments of `write`; fixed modules with their results and units written in the test, NaN among them (SC-010); a module that the engine does not accept.
- [X] T015 [US1] Implement T014 in `crates/adapter-sandbox/src/{lib,engine,host,places}.rs`: research R1 to R6, R8, and R9; the limits are arguments, by default `data-model.md` `InvocationLimits.WORK`, `InvocationLimits.TIME`, `InvocationLimits.PORTION`, `InvocationLimits.MEMORY`, `InvocationLimits.TABLE_ENTRIES`, `InvocationLimits.DEPTH`, `InvocationLimits.STACK`, `InvocationLimits.AT_ONCE`, `InvocationLimits.LINE`, `InvocationLimits.LINES`.
- [X] T016 [US1] Write `crates/adapter-sandbox/tests/it/random.rs`: 200 modules of `wasm-smith` that import our functions, from fixed seeds, each prepared and run twice with equal results, and checked by `adapter-wasm`'s rules only through the shape they are made with (SC-002, small).

**Checkpoint**: modules run, safely. Nothing in the product runs them yet.

---

## Phase 4: User Story 2 - An extension gets only what the site granted (P1)

**Goal**: a server's start loads extensions with the capabilities granted; the commands show requests and grants.

**Independent Test**: an extension that writes to the log: without the grant it is not loaded, or is denied; with it, its line is in the log under its name.

- [X] T017 [US2] Write `crates/application/tests/it/extension_load.rs`: checked, compared with the grants, prepared, and tried once, in this order; a required request that is not granted, with the lines that grant it; an optional one; a needless grant; a module the engine refuses; each ending of the trial but `Completed` as `failed-start`, with its name; at most four tried at once; each module read once; packages in order; the fingerprint changes with a grant and with a refusal. Then implement `load_installed` in `crates/application/src/extensions/load.rs`, sharing the portions of `crates/application/src/extensions/installed.rs` (research R11).
- [X] T018 [US2] Write `crates/application/tests/it/extension_review.rs`: each problem and notice of `review_grants`; then implement `crates/application/src/extensions/review.rs`, with the text that grants what is missing, for a policy with and without such a file and for an extension with some grants.
- [X] T019 [US2] Extend `crates/application/tests/it/serving_start.rs`, then change `crates/application/src/serving/start.rs`: `StartPorts.sandbox`, `Started.extensions`, the state fingerprint; no extension keeps a server from starting; without extensions the sandbox is never asked.
- [X] T020 [US2] Write `crates/whisper/tests/it/sandbox.rs`: `serve` with signed packages: a granted, a denied, an ungranted, an endless, and a faulty one; the endless one may end by work or by time, as the machine allows; the log's lines and their names; both formats of the report; a policy changed while the server runs has no effect until a new start. Then change `crates/whisper/src/serve.rs` and `docs/schemas/serve.schema.json`.
- [X] T021 [P] [US2] Extend `crates/whisper/tests/it/{extension_validate,extension_install,validate}.rs` with contracts/whisper-cli.md: requests with and without a site, the lines to add, which then work when added as shown, notices without effect on the exit status, and that nothing is run by these commands (FR-020); then change `crates/whisper/src/extension/{validate,install,report}.rs`, `crates/whisper/src/validate.rs`, and `docs/schemas/extension-report.schema.json`.

**Checkpoint**: US1 and US2 work: extensions run in a server, with what was granted.

---

## Phase 5: User Story 3 - A failing extension is put aside (P2)

**Goal**: `invoke` runs an extension unless it is in quarantine.

**Independent Test**: let an extension fail five times: it is not invoked, the log says why and until when; after the wait one trial decides.

- [X] T022 [US3] Run the suite `extension_states` in `crates/adapter-sandbox/tests/it/states.rs`, with many threads changing one state and others, then implement `crates/adapter-sandbox/src/states.rs` (research R10).
- [X] T023 [US3] Write `crates/application/tests/it/extension_invoke.rs`: each `Invoked`; four failures and a fifth; refused without asking the sandbox; the trial, its success, its failure, and `Busy`; two callers when the wait is over; other extensions not affected; denied and busy invocations are no failures (FR-023). Then implement `crates/application/src/extensions/invoke.rs`.
- [X] T024 [US3] Write `crates/adapter-sandbox/tests/it/quarantine.rs`: the same with the real adapter, and an attacker that always fails beside a well-behaved extension, on several threads.

**Checkpoint**: whoever invokes extensions (22) gets quarantine with it.

---

## Phase 6: User Story 4 - See what extensions do (P3)

**Goal**: logs, spans, and metrics tell a good, a slow, a failing, and an overreaching extension apart.

**Independent Test**: from what is captured, say which is which.

- [X] T025 [US4] Write `crates/application/tests/extension_invocation_telemetry.rs`: every event and metric of contracts/library-api.md *Telemetry*; an extension's line is data of the event, escaped, and never its message; `data-model.md` `InvocationLimits.LINES_A_MINUTE`, with one line a minute that says that lines are left out; a million denials counted and a few lines logged; slow extensions at most once a minute; no id is a label. Then add the metrics to `crates/application/src/telemetry/catalogue.rs` and `docs/contributing/observability.md`, and the events to `crates/application/src/extensions/{load,invoke}.rs`.

---

## Phase 7: User Story 5 - Write an extension that runs (P3)

**Goal**: the documentation is enough to write an extension.

**Independent Test**: the example, taken from the document, is translated, sealed, signed, granted, and served, and its line is in the log.

- [X] T026 [US5] Write the host interface, the limits, capabilities, grants, quarantine, and the new problems in `docs/guide/extensions.md`, with the example of contracts/host-interface.md and how it becomes a package. Tests: `crates/application/tests/it/extension_docs.rs` compares its tables with the types and codes; `crates/whisper/tests/it/sandbox.rs` takes the example from the document and runs it.

---

## Phase 8: Polish & Cross-Cutting

- [X] T027 Write `crates/whisper/tests/it/sandbox_timing.rs`: a million random modules (SC-002), with memory; no invocation over 110 ms (SC-003); requests under attack, one attacker for each four processors (SC-004); start and idle memory with and without 20 extensions of 1 MB (SC-005, SC-006); an invocation that does nothing (SC-007). Change the limit for idle memory in `crates/whisper/tests/it/extension_timing.rs` to SC-005.
- [X] T028 [P] Add the benchmark `extensions/invoke` to `crates/whisper/tests/benchmarks/extensions.rs`.
- [X] T029 [P] Update `docs/guide/usage.md`, `docs/guide/policy.md`, `docs/contributing/engineering-standards.md` (crate, gate for sandbox fuzz and penetration tests, the two versions that move together), and `docs/changelog.md`.
- [X] T030 Update `docs/arc42/` 04, 05, 06, 08, 09 (AD-076 changed, AD-077 to AD-080), 10, 11 (the engine's risk; TD-43 settled; TD-44, TD-45), and 12 as the plan's row 22 says, `docs/flows/WhisperCMS-Flow-Server-Startup.puml`, and `workspace.dsl`; run `cargo make generate-diagrams` and `cargo make check-diagrams`.
- [X] T031 Run quickstart.md by hand with the built program; write what was measured into research.md as R14.
- [X] T032 Run every merge gate of the plan's row 21 locally: `cargo llvm-cov clean --workspace`, `cargo xtask check`, the timing tests, and the Linux gate with the benchmarks in the container; close every gap in coverage.

---

## Dependencies

- T001 → all. T002 → T003 → T005, T006, T007, T009. T004 → T008, T017. T005, T010, T011 → T012.
- US1 (T013 → T014 → T015 → T016) needs T012. US2 needs US1, T004, and T006 to T009: T017 → T018 → T019 → T020; T021 after T018.
- US3 needs T012 and T015: T022 → T023 → T024. US4 needs T017 and T023. US5 needs T020 and T021.
- Phase 8 needs all stories; T032 is last.

## Parallel Examples

- T004 beside T002; after T003: T005, T010, and T011.
- US2: T021 beside T019 and T020, once T018 is done.
- Phase 8: T028 and T029 beside T027.

## Implementation Strategy

MVP is US1 with US2: before both work, no server runs an extension. US3 adds what feature 22 needs to invoke extensions for visitors; US4 and US5 make it usable by operators and developers.
