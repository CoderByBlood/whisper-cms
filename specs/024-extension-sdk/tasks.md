---

description: "Tasks for feature 024: Extension SDK"
---

# Tasks: Extension SDK

**Input**: Design documents from `/specs/024-extension-sdk/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story. P1: US1, US2; P2: US3, US4; P3: US5. US1's SDKs
are written and tested natively in Phase 3; their end-to-end tests, which need a built module, come
at the end of Phase 4, once `whisper extension build` exists.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`. Tests that capture telemetry are in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included. In `sdk`, `cfg(target_arch = "wasm32")` only on `wasm.rs` and the export half of `plugin!`, and `cfg(not(target_arch = "wasm32"))` only on `Recorder` and `example` constructors.
- **Time in tests:** ordinary tests never depend on how fast a machine is. Real time is measured only in modules `*_timing`.
- **Coverage:** every platform reaches 100 % on its own; run `cargo llvm-cov clean --workspace` before measuring. The two deviations of plan.md Complexity Tracking are the only code not measured.
- **Fixtures:** `crates/whisper/tests/fixtures/sdk/rust/` is one Cargo workspace (excluded from the root), and `crates/whisper/tests/fixtures/sdk/assemblyscript/` one npm project whose `node_modules` every fixture folder below it resolves through; each AssemblyScript fixture folder has a `package.json` with its own settings and no dependencies. Projects that must fail to compile are named `broken-*` inside each, so that they resolve the same SDK and lock file (found in implementation: outside both, the AssemblyScript ones would need `node_modules` of their own); nothing builds a whole fixture workspace at once.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type.field`, as research R-numbers, or as a contract file; the rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 Create the three crates and their workspace entries:
  - `crates/sdk` (package `whispercms`, `serde` and `serde_json`, `crate-type = ["rlib"]`, `src/lib.rs`, `tests/it/main.rs`). It gets its own `[lints]` table, equal to the workspace's except `unsafe_code = "deny"`, as `docs/contributing/engineering-standards.md` allows for an allowlisted crate.
  - `crates/sdk-test` (package `whispercms-test`, `serde`, `serde_json`, `thiserror`; `[lints] workspace = true`).
  - `crates/adapter-toolchain` (`domain`, `application`, `wasmparser`, `serde_json`, `thiserror`; `testkit` and `tempfile` as dev-dependencies).
  - Add `wasm32-unknown-unknown` to `targets` in `rust-toolchain.toml`, and `crates/whisper/tests/fixtures/sdk/rust` to `exclude` in `Cargo.toml`.
- [X] T002 Extend the guardrails for the new crates:
  - `crates/xtask/src/dependency_graph.rs`: a role `Sdk` for the packages `whispercms` and `whispercms-test`, which may depend on no workspace crate and on which no workspace crate may depend (plan row 3). Write the tests first in `crates/xtask/tests/it/dependency_graph.rs`.
  - `allowlist.toml`: the `[[unsafe]]` entry of the plan's Unsafe Register (`crate = "sdk"`, module `wasm`). It is added with the module in T016, since the guardrail fails on an entry that matches nothing; for the same reason `plugin`, whose `#[unsafe(...)]` attributes the guardrail does not count, has none.
  - `crates/xtask/src/miri.rs`: the allowlist names a crate by its folder, so map it to its package name with `cargo metadata` before `cargo miri test -p`. Test it in `crates/xtask/tests/it/miri.rs`.
  - The guardrails that scan sources (`allowlist`, `source-rules`) treat `crates/whisper/tests/fixtures/sdk/**` and `crates/whisper/starters/**` as fixtures, not workspace sources. Test it in their existing test files.
  - `crates/xtask/src/mobile.rs`: build only the Android and iOS targets of `rust-toolchain.toml`, now that it also pins `wasm32-unknown-unknown`. Test it in `crates/xtask/tests/it/mobile.rs`.
  - `docs/contributing/engineering-standards.md`: the role `sdk`, and the crate-level lint table of an allowlisted crate.
  - `cargo deny check`, the dependency graph, and the mobile builds pass.
- [X] T003 [P] Add the AssemblyScript package's frame (research R16, R19):
  - the root `package.json`: `@whispercms/sdk`, `"private": true`, `files` naming `index.ts`, `entry.ts`, and `sdk/assemblyscript/assembly/` (the root `index.ts` and `entry.ts` re-export the sources, as research R16), `peerDependencies` `assemblyscript` `0.28.x`, `"whispercms": { "hostInterface": "^0.3", "entryVersion": 1 }`, and no dependencies;
  - `sdk/assemblyscript/assembly/` with an empty `index.ts`;
  - `crates/whisper/tests/fixtures/sdk/assemblyscript/package.json` and `package-lock.json`, with `@whispercms/sdk` as `file:` the repository's root and `assemblyscript` exactly `0.28.21`;
  - `crates/whisper/tests/fixtures/sdk/rust/Cargo.toml`, a workspace with its own `Cargo.lock`;
  - `node_modules/` and the fixtures' `target/` and `package/` folders in `.gitignore`.
- [X] T004 Extend the tool guardrails and CI (research R19), with tests first in `crates/xtask/tests/it/{tools,runner}.rs`:
  - `toolchain`: it needs `node` 24 or later and the `wasm32-unknown-unknown` target, and says how to install each one that is missing (`crates/xtask/src/tools.rs`);
  - `tests` and `timing`: they first run `npm ci` in the AssemblyScript fixtures, then the tests, which build the fixture plugins themselves (`crates/xtask/src/tools.rs`);
  - `audit`: it adds `npm audit` on the fixtures' `package-lock.json`;
  - `.github/workflows/ci.yml`: `actions/setup-node`, pinned by commit, with Node.js 24 on the check and timing jobs;
  - `docs/contributing/engineering-standards.md` names the tools and the extended gates.

---

## Phase 2: Foundational (blocking)

**Purpose**: The project and manifest rules, the two ports with their fakes and suites, and `invoke_observed`.

- [X] T005 [P] Write `crates/domain/tests/it/extension_project.rs`:
  - `Language` (`data-model.md` `Language`);
  - `ProjectSettings::new`, with every invalid value reported together, each giving its manifest field, its setting, and the manifest's problem code. This covers `data-model.md` `ProjectSettings.id`, `ProjectSettings.version`, `ProjectSettings.name`, `ProjectSettings.description`, `ProjectSettings.license`, `ProjectSettings.homepage`, and `ProjectSettings.optional`;
  - `Built` (`data-model.md` `Built.module`, `Built.handled`, `Built.host_interface`);
  - `compose`, per `data-model.md` Generated manifest `events` and `capabilities` and research R10: `kind = "plugin"`; events in the order of their numbers; one capability per used import plus `observe-requests` when a handled event needs it, requested once; `need` from `ProjectSettings.optional`; an `optional` name that the module does not use is refused; no handlers gives no events (spec edge case).
- [X] T006 Implement T005 in `crates/domain/src/extension/project.rs`, reusing the manifest's own checks and problem codes.
- [X] T007 [P] Write the tests of `Manifest::to_toml` in `crates/domain/tests/it/extension_manifest.rs`: the canonical order of `data-model.md` Generated manifest. Write the property test that parsing the text with the manifest parser gives the same `Manifest` (contracts/library-api.md), over generated manifests of every kind of value (`proptest`), in `crates/adapter-config/tests/it/manifest_text.rs`, where the real TOML parser is, through `application::extensions::parse_manifest`, which the package check and the build share. Then implement it in `crates/domain/src/extension/manifest.rs`.
- [X] T008 Define the ports in `crates/application/src/extensions/toolchain.rs` (`Toolchain`, `RawSettings`, `ToolchainError` with `NoProject { project }`, `Missing { tool, install }`, `Failed { output }`, and `Refused { reason }`) and in `crates/application/src/extensions/ports.rs` (`PackageFolder`, `FolderError`), documented as contracts/library-api.md.
- [X] T009 [P] Write `crates/testkit/src/fakes/{toolchain,folder}.rs` (`FakeToolchain`, which gives settings, modules built from WAT, or errors as set up; `MemoryFolder`) and `crates/testkit/src/conformance/{toolchain,folder}.rs` (contracts/library-api.md `testkit`). Test both fakes against their suites in `crates/testkit/tests/it/{toolchain,folder}.rs`.
- [X] T010 Extend `crates/application/tests/it/extension_invoke.rs` with `invoke_observed`: it returns the `Invocation` exactly when the module ran, and `None` when quarantine or the budget kept it from running. Every existing `invoke` test still passes unchanged. Then implement it in `crates/application/src/extensions/invoke.rs`, with `invoke` calling it (research R12).

**Checkpoint**: Settings, manifests, and ports are ready; the server's behaviour is unchanged.

---

## Phase 3: User Story 1 — Write a plugin with typed handlers (P1) 🎯 MVP

**Goal**: The two SDKs: typed events, typed commands, and checked handler registration.

**Independent Test**: Natively here, with `Recorder` and doctests. End to end in a server at T025, after the build exists.

### Contract tests for User Story 1 (MANDATORY) ⚠️

- [X] T011 [P] [US1] Write `crates/sdk/tests/it/events.rs` (`data-model.md` Event data):
  - each event type decodes the host's documented example JSON from `docs/guide/extensions.md`, value for value;
  - `cut` and `was_cut`;
  - unknown fields are ignored (FR-005);
  - a missing or mistyped value gives `ReadError::Malformed` with a reason naming it, such as `path is missing`;
  - `NAME` and `NUMBER` of each type;
  - `RequestReceived::example`.
- [X] T012 [P] [US1] Write `crates/sdk/tests/it/host.rs` with a test `Host` and with `Recorder` (contracts/sdk-rust.md):
  - `log` and the level methods map the results 0, 1, and 2 to `Ok`, `Denied`, and `OverLimit` (`data-model.md` Commands);
  - `event::<E>` maps -1 to `OutOfPhase` and decodes otherwise;
  - `Recorder::new`, `denying_log`, `over_limit_after`, `with_event`, and `lines`.
- [X] T013 [P] [US1] Write `crates/sdk/tests/it/dispatch.rs`, by the dispatcher rules of `data-model.md` Handler registration:
  - an event without a handler makes no host call;
  - a handled event is read, decoded, and given to its handler;
  - a read or decode failure writes the reason at the error level and returns `Err`, which the export turns into a trap (contracts/sdk-rust.md `dispatch`).
- [X] T014 [P] [US1] Write `crates/sdk/tests/it/plugin.rs` and the doctests of `plugin!`:
  - natively, a `plugin!` table with every event and `start` type-checks, and its handlers run with `Recorder`;
  - `compile_fail` doctests for an unknown event (E0560), another event's data (E0308), and two handlers for one event (E0062), as research R4.

### Implementation for User Story 1

- [X] T015 [US1] Implement `crates/sdk/src/{lib,events,host,recorder,dispatch}.rs`:
  - `HOST_INTERFACE`, the sealed `Event`, the six event types, `RequestHeaders`, and `ResponseHeaders` (`data-model.md` Event data);
  - `Level`, `LogError`, `ReadError`, `Host`, `Recorder`, `Handlers`, and `dispatch`.
  - Every item is documented, with a doctest example (contracts/sdk-rust.md).
- [X] T016 [US1] Implement `crates/sdk/src/plugin.rs` (`plugin!`) and `crates/sdk/src/wasm.rs` (research R3, R4, R9):
  - the handlers function on every target;
  - on `wasm32`, `whispercms_event`, plus `whispercms_start` when `start` is given;
  - the custom section `whispercms-sdk` (`data-model.md` The custom section);
  - the panic hook installed at the start of each invocation;
  - `#[allow(unsafe_code)]` on the expanded items, and a `SAFETY:` comment on every `unsafe`;
  - the bridge `Wasm`, implementing `Host` over the two imports.
- [X] T017 [US1] Write the AssemblyScript SDK in `sdk/assemblyscript/assembly/{index,events,log,json,host,entry}.ts` (contracts/sdk-assemblyscript.md; research R5, R7, R8, R9):
  - the event classes with `cut` and `wasCut`;
  - `Level`, `Logged`, `log`, and `events` with `lastError`;
  - the JSON reader of R7, which refuses input over 16 KiB;
  - `Handlers`, `dispatch`, `abort`, and `ENTRY_VERSION = 1` in `entry.ts`;
  - a TSDoc comment on every export.

**Checkpoint**: Both SDKs compile, and the Rust SDK is fully tested natively.

---

## Phase 4: User Story 2 — Get the manifest from the code (P1)

**Goal**: `whisper extension build` turns a project of either language into its package folder.

**Independent Test**: Build a plugin with two handlers in each language; the manifest lists exactly those events, requests `log` and `observe-requests`, and validates once sealed and signed.

### Contract tests for User Story 2 (MANDATORY) ⚠️

- [X] T018 [P] [US2] Write `crates/application/tests/it/extension_build.rs` with `FakeToolchain` and `MemoryFolder` (research R11):
  - the manifest and module are written, a stale `files.sha256` and its signature are removed, and the build never writes either (FR-012);
  - settings problems come with their manifest problem codes (US2 scenario 3);
  - an `optional` name the module does not use is refused;
  - modules the host refuses are refused for the same reason: a start section, vector instructions, too large a memory, an unknown import (from WAT);
  - a folder with other files is refused;
  - two builds give the same bytes.

  Write the span `whisper.extension.build` and its fields in `crates/application/tests/extension_build_telemetry.rs`, a binary of its own.
- [X] T019 [P] [US2] Write the fixture projects (see Path Conventions):
  - Rust, in `crates/whisper/tests/fixtures/sdk/rust/`:
    - `hello`: `request.received` logs the path;
    - `two`: `request.received` and `system.started`;
    - `optional`: `log` optional in its settings;
    - `none`: no handlers;
    - `start`;
    - `forever`: a handler that never ends;
    - `memory`: a handler that grows memory past the limit;
    - `panics`;
    - `out-of-phase`: reads the event in `start`.
  - AssemblyScript, in `crates/whisper/tests/fixtures/sdk/assemblyscript/`: the same projects, with `throws` in place of `panics`, plus `top-level`, whose top-level code calls the host.
  - `broken-unknown-event`, `broken-wrong-data`, and `broken-twice` in each: an unknown event, another event's data, and two handlers for one event.
- [X] T020 [P] [US2] Write `crates/adapter-toolchain/tests/it/{conformance,rust,assemblyscript}.rs`:
  - The conformance suites of T009 run against `Compilers` and `Folders` on the fixtures.
  - **Rust**:
    - settings come from `cargo metadata`;
    - the build uses the profile and target of R2 and the target directory of R11;
    - `handled` and `host_interface` come from the custom section;
    - a missing `cargo` or a missing target gives `Missing` with how to install it;
    - the broken projects give `Failed`, with the compiler's own output naming the function.
  - **AssemblyScript**:
    - settings come from `package.json`;
    - the module is compiled twice (R5), with the flags and `wasm-ctor-eval` of R6. The result has no start section and no `_initialize`, imports only the host interface's functions, and exports only `memory` and the entry points;
    - an export that is not an event is `Refused`, naming it and listing the events;
    - `top-level` is `Refused` with the reason of R6;
    - TS2322 and TS2300 pass through unchanged;
    - an SDK whose `entryVersion` is unknown is refused;
    - a missing `node` or `assemblyscript` gives `Missing`.
  - `Folders` writes through temporary files.

### Implementation for User Story 2

- [X] T021 [US2] Implement `crates/application/src/extensions/build.rs` (`build`, `BuildPorts`, `BuildReport`, `BuildError`; contracts/library-api.md, research R11): settings, compile, check with `ModuleReader` and `HostInterface::misuses`, `compose`, parse and validate the canonical text, and `PackageFolder::replace`. Add the span to the use-case spans of `docs/contributing/observability.md` (the catalogue in `crates/application/src/telemetry/catalogue.rs` holds metrics only).
- [X] T022 [US2] Implement `crates/adapter-toolchain/src/{lib,cargo,assemblyscript,node,module,folder}.rs` (`Compilers`, `Folders`; research R2, R5, R6, R11, R20), running programs only in the project's folder and its target directory.
- [X] T023 [US2] Implement `whisper extension build` in `crates/whisper/src/extension/build.rs` and `crates/whisper/src/cli.rs`: the human and JSON output, and the exit statuses of contracts/whisper-cli.md.
- [X] T024 [US2] Write `crates/whisper/tests/it/sdk.rs` (both languages, on the fixtures):
  - US2 scenarios 1 to 4: `two` gives exactly its events with `log` and `observe-requests`; `optional`; `id = "hello"` and a version that is not semantic, each refused with its code; two builds give the same manifest and module bytes;
  - every built manifest's events and capabilities equal what the module uses (SC-004);
  - `none` builds with no events;
  - each `broken-*` project fails, naming the function (US1 scenario 2, FR-007);
  - a built manifest whose `host_interface` is changed to a range the server does not offer is refused with `incompatible-host` (spec edge case);
  - `two`, once sealed and signed with a testkit `Signer`, as the existing extension tests do, passes `whisper extension validate` unchanged;
  - the exit statuses of contracts/whisper-cli.md (65, 66, 69 with a `PATH` without the compiler, and 73) and the JSON output.

### End to end for User Story 1, now that plugins build

- [X] T025 [US1] Write `crates/whisper/tests/it/sdk_serve.rs`, in each language:
  - `hello`, sealed, signed, installed, and granted, logs `/hello` under `whisper serve` (US1 scenario 1);
  - the `each` fixture, with a handler per event, logs one field of each, each in its phase (US1's independent test);
  - with `log` granted only as optional and then not granted, the handler is told it was denied, and the server counts and logs the denial (scenario 3);
  - a request with a value at the host's limits shows the cut (scenario 4);
  - with `hello` and `two` installed together, each handler runs only for its own plugin's subscriptions, and neither can reach the other's (FR-008).

**Checkpoint**: Plugins in both languages build into packages that a server loads and runs.

---

## Phase 5: User Story 3 — Test a plugin locally against a fake host (P2)

**Goal**: `whisper extension test`, test files, and `whispercms-test`.

**Independent Test**: In each language, a test file and a Rust test check a logged path, a denial, and a runaway handler.

### Contract tests for User Story 3 (MANDATORY) ⚠️

- [X] T026 [P] [US3] Write `crates/domain/tests/it/extension_trial.rs`:
  - `data-model.md` `TestFile.format` and `TestFile.tests`; `Trial.name`, `Trial.grants`, `Trial.start`, and `Trial.steps`; `Step.send`, `Step.inputs`, and `Step.expect`;
  - `Inputs::event`, which equals the host's `Event::request`, `content`, `answering`, `sent`, `started`, and `stopping` for the defaults of contracts/test-file.md and for given values;
  - `Expectation::compare`, for `Expectation.outcome` (with `over-budget` matching both), `Expectation.fault`, `Expectation.lines`, `Expectation.lines-left-out`, `Expectation.denied`, and `Expectation.out-of-phase` (an absent name must be 0). Only what is given is compared, and the differences come in the field order of `data-model.md` `StepResult and Difference`.
- [X] T027 [US3] Implement T026 in `crates/domain/src/extension/trial.rs`.
- [X] T028 [P] [US3] Write `crates/adapter-config/tests/it/test_file.rs` (contracts/test-file.md):
  - every key, with its default;
  - each refusal, with its line and column: an unknown key, a key that is not valid for the step's event, a wrong type, `format` other than 1, a duplicate name, an unknown event, a grant the manifest does not request;
  - a refusal of every listed kind is reported together.

  Then implement `crates/adapter-config/src/test_file.rs`.
- [X] T029 [P] [US3] Write `crates/application/tests/it/extension_trial.rs` with the sandbox fake and `FakeModuleReader` (research R12):
  - `load` checks the package without the file list and signature, and a sealed package is accepted as it is;
  - `run`:
    - a required capability that is not granted gives `not-loaded`;
    - a failing `start` makes the later steps `not-loaded`;
    - an event the manifest does not subscribe to gives `not-subscribed`;
    - repeated failures give `quarantined`;
    - request events get `RequestBudget::share(1, …)`, and system events get the limits of one invocation;
    - every trial starts from fresh states;
    - a `start` expectation is refused when the module has no `start`.

  Write the span `whisper.extension.test` in `crates/application/tests/extension_trial_telemetry.rs`, a binary of its own.
- [X] T030 [P] [US3] Write `crates/sdk-test/tests/it/{build,run}.rs` against the real `whisper`, found by `WHISPER` (the tests set it to the binary next to their executable, which the `tests` guardrail builds first):
  - `Plugin::build` and `Plugin::at`;
  - every `Step` and `Expect` builder;
  - `run` and `Report`;
  - `assert_passed` panicking with the human report;
  - each `Error`, with what to do;
  - a test written here and the same test as a file give the same `Report` (SC-009).

### Implementation for User Story 3

- [X] T031 [US3] Implement `crates/application/src/extensions/trial.rs` (`load`, `run`, `TrialPorts`, `TrialPackage`, `TrialReport`), using `Access::decide`, `invoke_observed`, the budgets, and `ExtensionStates`, as on a server. Add the span to the use-case spans of `docs/contributing/observability.md` (the catalogue in `crates/application/src/telemetry/catalogue.rs` holds metrics only).
- [X] T032 [US3] Implement `whisper extension test` in `crates/whisper/src/extension/test.rs` and `crates/whisper/src/cli.rs`:
  - by default `tests/*.toml` in name order, and `-` reads standard input;
  - the human output, and the JSON output of the new `docs/schemas/extension-test.schema.json`;
  - the exit statuses of contracts/whisper-cli.md;
  - "build it first: whisper extension build" when the package is missing.
- [X] T033 [US3] Implement `crates/sdk-test/src/{lib,test,report,process}.rs` (contracts/sdk-rust.md `whispercms-test`): `run` writes the test as a test file and decides nothing itself.
- [X] T034 [US3] Extend `crates/whisper/tests/it/sdk.rs` with test files on the fixtures of both languages:
  - US3 scenarios 1, 2, 4, and 5: lines with levels in order; `denied = { log = 1 }`; `not-subscribed`; a failing expectation showing the file, test, step, and difference, with exit 1;
  - a fault's reason with the panic or throw message, logged at the error level (spec edge case);
  - `memory` reports the server's reason;
  - `out-of-phase` is reported;
  - malformed files and a refused package exit 65, and a missing package or no test files exit 66;
  - the JSON output matches the schema.
- [X] T035 [US3] Write `crates/whisper/tests/it/sdk_timing.rs`: `forever` reports `over-budget` within one second, in each language (US3 scenario 3).
- [X] T036 [US3] Write `crates/whisper/tests/it/sdk_server.rs` (SC-005, FR-015): for every way a server stops or denies an invocation (denied, out of phase, fault, out of work or time, memory, not loaded, not subscribed, quarantined), the same fixture, event, and grants give the same outcome through `whisper extension test` and through `whisper serve`.
- [X] T037 [US3] Add a Rust test to the `hello` fixture with `whispercms-test` (`crates/whisper/tests/fixtures/sdk/rust/hello/tests/hello.rs`), run by `crates/whisper/tests/it/sdk.rs` with `cargo test` in the fixture workspace.

**Checkpoint**: Authors can test a plugin without a site or a server, and the harness decides as a server does.

---

## Phase 6: User Story 4 — Start a new plugin from the starter (P2)

**Goal**: `whisper extension new` writes a project that builds, tests, and runs unchanged.

**Independent Test**: Each starter, unchanged, builds, passes its tests, and logs its line in a server.

### Contract tests for User Story 4 (MANDATORY) ⚠️

- [X] T038 [P] [US4] Write `crates/application/tests/it/extension_starter.rs` (research R15):
  - `starter::files` gives the fixed paths of each language;
  - every placeholder is filled from `data-model.md` `StarterSpec` (language, `ExtensionId`, display name, crate or package name, and `SdkSource` as `Git { tag }` or `Path`);
  - a template with a placeholder left unfilled is an error;
  - the result is pure (`data-model.md` `StarterFile`).

### Implementation for User Story 4

- [X] T039 [US4] Implement `crates/domain/src/extension/starter.rs` and `crates/application/src/extensions/starter.rs`.
- [X] T040 [US4] Write the templates in `crates/whisper/starters/`, embedded in `whisper` (research R15):
  - `rust/`: `Cargo.toml` (with `cdylib`, `[package.metadata.whispercms]`, and the lint `unsafe_code = "deny"` of research R3), `src/lib.rs`, `tests/hello.toml`, `tests/hello.rs`, `README.md`, and `.gitignore`;
  - `assemblyscript/`: `package.json`, `assembly/index.ts`, `assembly/tsconfig.json`, `tests/hello.toml`, `README.md`, and `.gitignore`;
  - each `README.md` gives the steps to build, test, seal, sign, validate, and install.
- [X] T041 [US4] Implement `whisper extension new` in `crates/whisper/src/extension/new.rs` and `crates/whisper/src/cli.rs` (contracts/whisper-cli.md): the default SDK source `git:v<version>`, the exit statuses, and removing what was written when a write fails.
- [X] T042 [US4] Write `crates/whisper/tests/it/starter.rs`, in each language, with `--sdk` set to the repository:
  - an invalid identity and an unknown language exit 2, and a non-empty folder exits 73, each writing nothing (US4 scenario 2, FR-020);
  - a write that fails exits 73 and leaves nothing;
  - only the folder is changed (scenario 1);
  - the project builds twice with the same bytes (FR-011), its test file passes, and for Rust `cargo test` passes, with the network off once dependencies are present (scenario 3);
  - the module is at most 256 KiB (SC-007);
  - sealed, signed, validated, and installed, it logs its line in `whisper serve` (SC-002).

**Checkpoint**: A new author can start from one command in either language.

---

## Phase 7: Parity and cost across both SDKs

**Purpose**: The checks that keep both SDKs whole and cheap (FR-022, SC-003, SC-006, SC-008, research R18, R21).

- [X] T043 Write the `parity` fixture in both languages, in `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/parity/`: it handles every event, uses every command, and logs each value it receives as `name=value`.
- [X] T044 Write `crates/whisper/tests/it/sdk_parity.rs`:
  - each parity manifest subscribes to every `EventName::ALL`, and each module imports every `HostInterface::FUNCTIONS` (SC-008, FR-022);
  - each event is sent through the harness with the host's documented examples, cut values included, and the logged values equal `Event::data()` field by field (SC-003);
  - a 16 KiB `request.received`, built with the host's constructor at its limits, costs at most 2,000,000 units of work (SC-006);
  - each parity module, run in `wasmi` (already in the workspace; a new dev-dependency of `whisper`) with imports of the test's own, is given event data with unknown fields, which it ignores, and with a missing value, for which it logs the value's name and traps (FR-005 in both languages; the harness cannot send such data, since it builds events with the host's constructors).

---

## Phase 8: User Story 5 — Read the SDK's documentation (P3)

**Goal**: Every public item in both SDKs is documented, and every example is built and run.

**Independent Test**: The checks fail for an undocumented item or an example that differs from its file.

- [X] T045 [US5] Extend `crates/xtask/src/source_rules.rs`, with tests first in `crates/xtask/tests/it/source_rules.rs` (research R17, R22):
  - every export in `sdk/assemblyscript/assembly/*.ts` has a TSDoc comment;
  - every export is named in an AssemblyScript fixture.
- [X] T046 [US5] Rewrite `docs/guide/extensions.md` (FR-024, research R22):
  - writing a plugin with the SDK first, in both languages;
  - `whisper extension new`, `build`, and `test`;
  - the test file format;
  - the raw host interface kept as the reference for other languages;
  - the note that a plugin's crate may `deny`, but not `forbid`, `unsafe_code`.

  Extend `crates/application/tests/it/extension_docs.rs` so that each code block taken from a fixture or starter file equals that file byte for byte.

**Checkpoint**: The documentation teaches both SDKs, and the checks keep it true.

---

## Phase 9: Polish & Cross-Cutting

- [X] T047 [P] Update arc42 per the plan's row 22:
  - `docs/arc42/04–06, 08–12` (AD-087 to AD-090, R-29, TD-51, TD-52, D-07, D-08, and the glossary);
  - the new `docs/flows/WhisperCMS-Flow-Extension-Build.puml`;
  - `docs/arc42/workspace.dsl`;
  - then regenerate and check the diagrams.
- [X] T048 [P] Update `docs/guide/usage.md` (`extension new`, `build`, and `test`), the commands named in the exit statuses table of `docs/contributing/observability.md`, and `docs/changelog.md`.
- [X] T049 Follow `quickstart.md` by hand and record anything that differs.
  - Done 2026-12-21 on macOS: scenarios 1, 2, and 4 as written (Rust module 66,882 bytes, AssemblyScript 12,521 bytes; each mistake stops the build with status 65, naming the field, the export, or the setting with its problem code; the AssemblyScript wrong-data case gives TS2322 at the generated entry's line for `requestReceived`). Scenario 3 by hand up to `validate`; installing in a site and serving it is what `starter.rs` runs for both languages. Scenarios 5 and 6 run in T050. Nothing differs.
- [X] T050 Run the fast local checks:
  - `cargo llvm-cov clean --workspace`, then `cargo xtask check --except timing benchmarks`;
  - the timing tests of `sdk_timing`, by name, in a release build;
  - `miri` for `sdk`.

  Close every gap in coverage outside the two recorded deviations, and remove any code that no contract reaches (Principle XVII.2).

---

## Dependencies & Execution Order

- **Phase 1:** T001 → T002; T003 beside T002; T004 after T003.
- **Phase 2** needs Phase 1: T005 → T006 → T007; T008 after T006; T009 after T008; T010 at any time after T001.
- **US1, native (Phase 3)** needs only T001: T011–T014 → T015 → T016; T017 after T003.
- **US2 (Phase 4)** needs Phase 2, T016, and T017: T018 → T021; T019 and T020 → T022 → T023 → T024 → T025.
- **US3** needs US2's build (T023): T026 → T027; T028 after T027; T029 after T027 and T010 → T031 → T032 → T034, T035, T036; T030 → T033 → T037.
- **US4** needs US2 and US3 (its test runs the harness): T038 → T039 → T040 → T041 → T042.
- **Phase 7** needs US3. **US5** needs US1 to US4. **Phase 9** needs everything; T050 is last.

### Parallel Opportunities

- T003 beside T002; T005, T007, and T009 beside each other once their prerequisites hold.
- Phase 3 (the SDKs) beside Phase 2 (the server side).
- T018, T019, and T020; T026, T028, T029, and T030; T047 and T048.

## Parallel Example: User Story 1

```text
Task: "Write crates/sdk/tests/it/events.rs"
Task: "Write crates/sdk/tests/it/host.rs"
Task: "Write crates/sdk/tests/it/dispatch.rs"
Task: "Write crates/sdk/tests/it/plugin.rs and the doctests of plugin!"
```

## Implementation Strategy

1. **MVP**: Phases 1 to 4 (US1 and US2): plugins in both languages, with typed handlers and generated manifests, that a server runs.
2. Then US3, so that authors can test without a server, and Phase 7, which needs the harness.
3. Then US4, US5, and Phase 9.
