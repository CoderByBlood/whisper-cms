---

description: "Tasks for feature 081: Plugin events"
---

# Tasks: Plugin Events

**Input**: Design documents from `/specs/081-plugin-events/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Tasks are grouped by user story. P1: US1 to US4; P2: US5 to US7. Until US7, plugins in tests are modules written in WebAssembly's text form by `testkit`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US7)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`. Tests that capture telemetry are in a binary of their own, `tests/<name>.rs`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If one fails, the code is made faster; a limit is changed only after asking the user.
- **Coverage**: 100 % on every platform on its own; the two deviations of plan.md, Complexity Tracking, are the only code not measured.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 Switch on `float_roundtrip` of `serde_json` in `Cargo.toml` (research R9), with the test first in `crates/domain/tests/it/theme_answer.rs`: decimals of random bits, written and read again, are the same. All existing tests pass unchanged

---

## Phase 2: Foundational (blocking)

**Purpose**: The rules of plugin events, the host interface 0.3.3, and the changed ports with fakes and suites. A server behaves as before at the end of this phase.

### Rules in `domain`

- [X] T002 [P] Write `crates/domain/tests/it/plugin_event_shape.rs` for `data-model.md` `LocalEventName`, `PluginEventName`, `ValueName`, `ValueType`, `ValueUse`, `EventShape`, `Declaration`, `PluginSubscription`, and `Mismatch`: every limit from both sides, every type, writing and reading again, and the property that `EventShape::fits` holds exactly when every valid emission can be given to the subscriber
- [X] T003 [P] Write `crates/domain/tests/it/plugin_event_emission.rs` for `data-model.md` `Emission`, `PluginEvent`, `EmitRefusal`, and `EmitLimits`: every number of contracts/host-interface.md, *Results*; repeated and unknown values, the largest and smallest integers, integers with a fraction or exponent, numbers that are not finite, every character in text, sizes at their limits; and that a subscriber gets only what it named, in order
- [X] T004 Implement `crates/domain/src/plugin_event.rs` and `crates/domain/src/plugin_event/{name,shape}.rs`: `data-model.md` `LocalEventName` (its text), `PluginEventName`, `ValueName` (its text), `ValueType`, `ValueUse`, `EventShape` (its values), `Declaration` (its description), `PluginSubscription` (its `Need`), and `Mismatch` (T002)
- [X] T005 Implement `crates/domain/src/plugin_event/{emission,refusal}.rs`: `data-model.md` `Emission` (its values), `PluginEvent` (its data), `EmitRefusal`, and `EmitLimits` (T003)
- [X] T006 Extend the host interface to 0.3.3 (research R13), with tests first in `crates/domain/tests/it/{extension_access,extension_events,extension_health,extension_manifest}.rs`:
  - `data-model.md` `Capability`, `HostCall`, and `Phase` in `crates/domain/src/extension/{capability,phase,interface,version}.rs`, with both texts of contracts/configuration.md, *Policy*; `^0.3` accepts 0.3.3;
  - `data-model.md` `RequestBudget` (its `parts`, research R6) in `crates/domain/src/extension/phase.rs`: the sum of the parts is never more than what was left;
  - `data-model.md` `Health` in `crates/domain/src/extension/health.rs`: an ending that is not counted changes nothing, and gives a trial back;
  - `data-model.md` `Manifest` (its `emits` and `listens`) in `crates/domain/src/extension/manifest.rs`, written by `to_toml`; a manifest without them is written as before.
- [X] T007 Extend `data-model.md` `Subscriptions` in `crates/domain/src/extension/events.rs`, with tests first in `crates/domain/tests/it/extension_events.rs`: the site's order, who is granted `observe-requests`, and that `text()` without plugin events is as before

### Ports, fakes, and suites

- [X] T008 Add `Call::plugin_event`, `Call::allows`, `Surroundings::emit`, and `Invocation.not_emitted` (contracts/library-api.md) in `crates/application/src/extensions/sandbox.rs`. Write first: the fakes `crates/testkit/src/fakes/{surroundings,sandbox}.rs`, and in `crates/testkit/src/conformance/{surroundings,sandbox}.rs` every number of contracts/host-interface.md during each host event, during a plugin event, and at the start, with and without the capability, faults, the work of a call, and `read` of a plugin event
- [X] T009 Implement `emit` and the event number 7 in `crates/adapter-sandbox/src/events.rs` (new) and `host.rs`, and pass the suite of T008 on `wasmi` in `crates/adapter-sandbox/tests/it/conformance.rs`
- [X] T010 Read `[emits]` and `[listens]` (contracts/configuration.md, *Manifest*) in `crates/application/src/extensions/{manifest,check}.rs`: `data-model.md` `Manifest`. Tests first in `crates/application/tests/it/{extension_manifest,extension_check}.rs`: each problem at its place, themes, and handlers and subscriptions that lack each other

**Checkpoint**: All tests pass; a server behaves as before.

---

## Phase 3: User Story 1 - A plugin tells other plugins what happened (Priority: P1) 🎯 MVP

**Goal**: An emitted event reaches its subscribers with the values they named.

**Independent Test**: A plugin emits *product viewed* for a post; another logs its values, once.

- [X] T011 [P] [US1] Write `crates/application/tests/it/plugin_events.rs` for the event bus with fakes: scenarios 1 to 5 of US1, only named values (FR-016), nothing told to the emitter (FR-013), two events of one name from two plugins, and nothing left from one request to the next
- [X] T012 [P] [US1] Write `crates/application/tests/plugin_event_telemetry.rs`: each metric, outcome, span, and warning of contracts/configuration.md, *Telemetry*, and that no value is in them (FR-022)
- [X] T013 [P] [US1] Write `crates/whisper/tests/it/plugin_events_serve.rs`, with its plugins in `crates/testkit/src/packages/`: scenarios 1 to 5 of US1 on a whole server, and plugins made before this feature (FR-028)
- [X] T014 [US1] Implement `crates/application/src/extensions/emitting.rs`: who receives, in what order, and with which part (research R5, R6, R7), pure, and as the root `application::extensions::emitting` in `crates/xtask/request-path.toml`, with the test first in `crates/xtask/tests/it/request_path.rs`
- [X] T015 [US1] Collect emissions beside proposals in `crates/application/src/proposals/collect.rs`, and send them in `crates/application/src/extensions/{events,invoke}.rs`: `data-model.md`, *From emission to handler*; with the telemetry in `crates/application/src/telemetry/catalogue.rs` (T011, T012, T013)

**Checkpoint**: Plugins can tell each other what happened.

---

## Phase 4: User Story 2 - Events never run inside each other (Priority: P1)

**Goal**: One fixed order, and one level.

**Independent Test**: Plugins emit from each kind of handler, and one from a plugin event. The order is the documented one, and the last is refused.

- [X] T016 [P] [US2] Extend `crates/application/tests/it/plugin_events.rs`: scenarios 1 to 4 of US2 for every host event, plugins that subscribe to each other, and an emission at the start
- [X] T017 [P] [US2] Write `crates/testkit/src/random_emissions.rs` and `crates/application/tests/it/random_emissions.rs`: random emissions of a hostile plugin from a fixed seed. None reaches a subscriber that does not fit, runs inside another, or causes a second level (SC-005); a million in a release build, fewer in the normal run
- [X] T018 [US2] Write `crates/whisper/tests/it/plugin_events_order.rs`: 1,000 requests, twice, give the log that the test writes itself (SC-004). Correct in `crates/application/src/extensions/{emitting,events}.rs` what T016 to T018 find

---

## Phase 5: User Story 3 - Emitted events do not make a site slow (Priority: P1)

**Goal**: What an emitter causes is paid from its own share.

**Independent Test**: One plugin emits as much as it may to 20 subscribers that use all they get, and every request is answered within the budget.

- [X] T019 [P] [US3] Extend `crates/application/tests/it/plugin_events.rs` with a sandbox that reports chosen work and time: scenarios 1 to 3 of US3, parts below the least amount in work and in time, a subscriber that uses up its part while on trial, and any other failure, which counts
- [X] T020 [P] [US3] Write `crates/whisper/tests/it/plugin_events_timing.rs` for SC-001 to SC-003. SC-001 is measured against the same site with plugins that only watch, and by the request benchmarks against `main`
- [X] T021 [US3] Complete parts and endings that are not counted in `crates/application/src/extensions/{emitting,events,invoke}.rs`: `data-model.md` `RequestBudget` (its `parts`) and `Health` (T019), and pass T020 in a release build

---

## Phase 6: User Story 4 - The administrator decides who tells whom (Priority: P1)

**Goal**: Nobody learns of a visitor's request without a grant, and reports show who tells whom.

**Independent Test**: Of two subscribers, only the one with `observe-requests` receives what is emitted during a request.

- [X] T022 [P] [US4] Write `crates/application/tests/it/plugin_event_grants.rs`: every combination of grants of an emitter and a subscriber with every host event gives what contracts/host-interface.md says (SC-006)
- [X] T023 [P] [US4] Extend `crates/application/tests/it/{extension_review,policy_grants}.rs` and `crates/whisper/tests/it/{extension_validate,extension_install}.rs` for contracts/configuration.md, *Reports*, `never-emitted`, and `requests-not-observed`, and write `crates/whisper/tests/it/plugin_events_grants.rs` for scenarios 1 to 6 of US4
- [X] T024 [US4] Implement the reports and both notices in `crates/application/src/extensions/{review,install,events}.rs`, `crates/whisper/src/{serve,validate}.rs`, `crates/whisper/src/extension/`, and `docs/schemas/{extension-report,serve}.schema.json` (T022, T023)

**Checkpoint**: The four P1 stories are complete. Nothing before this may be released.

---

## Phase 7: User Story 5 - Mistakes between two plugins show before the site runs (Priority: P2)

**Goal**: Every mismatch is reported before a server answers.

**Independent Test**: One subscriber for each kind of mismatch; each is reported, naming both plugins.

- [X] T025 [P] [US5] Write `crates/application/tests/it/plugin_event_matching.rs` for `matching::settle` (research R4): each `Mismatch`, required and optional, chains and circles of plugins that need each other, a theme or refused plugin as the emitter, and the property that the order of the plugins changes nothing
- [X] T026 [P] [US5] Write `crates/whisper/tests/it/plugin_events_mismatch.rs`: scenarios 1 to 5 of US5 with `validate`, `install` in either order, an update and a removal of the emitter, and the start of a server, as the table of contracts/configuration.md, *Site checks* (SC-007)
- [X] T027 [US5] Implement `crates/application/src/extensions/matching.rs`: `data-model.md` `Mismatch`; and use it in `crates/application/src/extensions/{load,installed,install,review}.rs` and `crates/whisper/src/{serve,validate}.rs`. The fingerprint has the subscriptions that remain (FR-007)

---

## Phase 8: User Story 6 - A subscriber takes part in the answer (Priority: P2)

**Goal**: Subscribers propose as any handler does.

**Independent Test**: A subscriber proposes a notice, and the page has it.

- [X] T028 [P] [US6] Extend `crates/application/tests/it/{proposal_events,proposal_trace}.rs`: scenarios 1 to 5 of US6, the limits for each call and each page, and the event's full name in the trace
- [X] T029 [P] [US6] Write `crates/whisper/tests/it/plugin_events_proposals.rs`: a notice, a status, and a refused late redirect on a whole server, and `X-Whisper-Handlers` in development mode
- [X] T030 [US6] Give subscribers the surroundings of their host event (research R8) in `crates/application/src/extensions/events.rs`, and show them in `crates/application/src/proposals/trace.rs` (T028, T029)

---

## Phase 9: User Story 7 - Write and test both sides with the SDK (Priority: P2)

**Goal**: Typed events in Rust and AssemblyScript, testable alone.

**Independent Test**: The four pairs of languages exchange every type and limit unchanged.

### Tests for User Story 7

- [X] T031 [P] [US7] Write `crates/sdk/tests/it/plugin_event.rs` and extend `crates/sdk/tests/it/{dispatch,plugin,host}.rs` and the doctests for contracts/sdk.md, *Rust*: each type of field, the section, `Recorder`, and each `compile_fail`
- [X] T032 [P] [US7] Extend `crates/domain/tests/it/{extension_project,extension_trial}.rs`, `crates/adapter-config/tests/it/test_file.rs`, `crates/application/tests/it/{extension_build,extension_trial}.rs`, `crates/testkit/src/conformance/toolchain.rs`, and `crates/sdk-test/tests/it/run.rs` for contracts/test-file.md and contracts/sdk.md, *Build*
- [X] T033 [P] [US7] Extend `crates/adapter-toolchain/tests/it/{assemblyscript,rust}.rs`: the generated `assembly/events.ts` for every type, `as`, each refusal of contracts/sdk.md, a file that the build did not write, and that a second build writes the same
- [X] T034 [P] [US7] Write an emitter and a subscriber with every type and limit, each in both languages, in `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/{emitter,subscriber}/`, and `crates/whisper/tests/it/plugin_events_sdk.rs`: both languages give the same manifest, and all four pairs the same values, equal to those written in the test (SC-009). It has decimals of random bits, and reruns only if the log says that time ran out, as `Serving::get_in_time` does

### Implementation for User Story 7

- [X] T035 [US7] Implement `crates/sdk/src/plugin_event.rs`, and extend `crates/sdk/src/{dispatch,host,lib,plugin,recorder,section,wasm}.rs`. The import is the only `unsafe`, with its `SAFETY` comment (T031)
- [X] T036 [US7] Implement `sdk/assemblyscript/assembly/{plugin-events,number}.ts`, and extend `entry.ts`, `events.ts`, `host.ts`, `index.ts`, and `theme.ts`, whose numbers use `number.ts` too (research R9), and `entryVersion` if the generated entry changes for old projects (T034)
- [X] T037 [US7] Generate the classes in `crates/adapter-toolchain/src/assemblyscript_events.rs` (new), and read declarations in `crates/adapter-toolchain/src/{assemblyscript,cargo,module}.rs` (T033)
- [X] T038 [US7] Write manifests with `emits`, `listens`, the capabilities, and `^0.3.3` in `crates/domain/src/extension/project.rs` and `crates/application/src/extensions/build.rs`: `data-model.md` `project::Settings` (its `optional`) (T032)
- [X] T039 [US7] Send and expect plugin events in test files: `data-model.md` `trial::{Sent, Expectation, StepResult}` in `crates/domain/src/extension/trial.rs`, `crates/application/src/extensions/trial.rs`, `crates/adapter-config/src/test_file.rs`, `crates/sdk-test/src/`, and `docs/schemas/extension-test.schema.json` (T032)
- [X] T040 [US7] Extend `source-rules` in `crates/xtask/src/source_rules.rs` to the new exports of the AssemblyScript SDK, test first in `crates/xtask/tests/it/`

---

## Phase 10: Verification & Cross-Cutting Concerns

- [X] T041 [P] Add the benchmark `extensions/emit` in `crates/whisper/tests/benchmarks/extensions.rs`, with an allowance from measured numbers. The existing benchmarks do not get slower
- [X] T042 [P] Write the chapter on plugin events of `docs/guide/extensions.md`, and update `docs/guide/{policy,usage}.md` for FR-021 and FR-027: declaring, emitting, subscribing, types, limits, order, budget, leaving work for subscribers, every refusal and notice, and how to change an event without breaking others. Examples and tables are checked in `crates/whisper/tests/it/plugin_events_docs.rs`
- [X] T043 [P] Update `docs/changelog.md` and the list of metrics where the documentation has it
- [X] T044 [P] Update arc42 as plan row 22 says: `docs/arc42/` 05, 06, 08 to 12, with AD-102 to AD-104, S-19, P-23, R-32, and TD-51 extended, and `docs/flows/WhisperCMS-Flow-Server-Delivery.puml`; then `cargo make generate-diagrams` and `cargo make check-diagrams`
- [X] T045 Remove code that no contract reaches (XVII.2), and reach 100 % coverage on this platform
- [X] T046 Follow quickstart.md by hand in both languages, and time an author's way from nothing for SC-008
- [X] T047 Run the fast local check of `docs/contributing/engineering-standards.md` from a clean coverage state, the timing tests of T017 and T020 by name, and the Linux benchmarks against `76383d4` after the last change of code

---

## Dependencies & Execution Order

- **Setup** (T001) → **Foundational** (T002 to T010) → every story.
- In the foundation: T002 → T004; T003 → T005, after T004; T006 after T004; T007 after T006; T008 after T005 and T006; T009 after T008; T010 after T006.
- **US1** first, as every story needs events that are sent. **US2**, **US3**, and **US4** need US1. **US5** needs US4's reports. **US6** needs US1. **US7** needs US5 (declarations that match) and US6.
- T036 and T037 are finished together, as each needs the other to pass T034.
- **Verification** comes last. Within a story: tests, `domain`, `application`, adapters, `whisper`.

## Parallel Examples

- **Foundation**: T002 and T003 together; then T010 beside T008 and T009.
- **US1**: T011 to T013. **US2**: T016 and T017. **US3**: T019 and T020. **US4**: T022 and T023. **US5**: T025 and T026. **US6**: T028 and T029. **US7**: T031 to T034, then T035 beside T036 and T037.
- **Verification**: T041 to T044.

## Implementation Strategy

1. **MVP**: Phases 1 to 3. One plugin tells another.
2. **Safe to serve**: Phases 4 to 6. Nothing before them may be released, as plugins are untrusted code.
3. **Complete**: Phases 7 and 8, then the SDKs in 9.
4. At every checkpoint the whole suite passes. The feature is one pull request.

## Coverage of the Specification

| Requirement | Tasks |
|---|---|
| FR-001 | T002, T004, T010 |
| FR-002 | T002, T004 |
| FR-003 | T002, T010 |
| FR-004 | T006, T010 |
| FR-005 | T002, T025, T027 |
| FR-006 | T025, T026, T027 |
| FR-007 | T007, T027 |
| FR-008 | T010 |
| FR-009 | T008, T009, T016 |
| FR-010 | T003, T008, T012 |
| FR-011 | T003, T005, T008 |
| FR-012 | T011, T015 |
| FR-013 | T011 |
| FR-014 | T016, T017, T015 |
| FR-015 | T007, T016, T018 |
| FR-016 | T003, T011 |
| FR-017 | T008, T028 |
| FR-018 | T006, T014, T019, T021 |
| FR-019 | T006, T019, T021 |
| FR-020 | T006, T008, T022 |
| FR-021 | T014, T022, T023, T024, T042 |
| FR-022 | T012 |
| FR-023 | T031, T033, T035, T036, T037, T038 |
| FR-024 | T032, T039 |
| FR-025 | T023, T024 |
| FR-026 | T012, T015, T028, T030 |
| FR-027 | T042 |
| FR-028 | T007, T013 |
| SC-001 | T020, T041 |
| SC-002 | T020 |
| SC-003 | T020 |
| SC-004 | T018 |
| SC-005 | T017 |
| SC-006 | T022 |
| SC-007 | T026 |
| SC-008 | T046 |
| SC-009 | T001, T034, T040 |
