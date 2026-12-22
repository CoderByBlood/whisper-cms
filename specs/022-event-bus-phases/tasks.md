---

description: "Tasks for feature 022: Event bus and request phases"
---

# Tasks: Event Bus and Request Phases

**Input**: Design documents from `/specs/022-event-bus-phases/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story. P1: US1, US2, US3; P2: US4; P3: US5.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`. Tests that capture telemetry are in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included.
- **Time in tests:** ordinary tests never depend on how fast a machine is: they give the adapter limits of their own. Real time is measured only in modules `*_timing`.
- **Coverage:** every platform reaches 100 % on its own; run `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type.field`, or as research R-numbers; the rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 Add `serde_json` (workspace) as a test dependency of `crates/domain/Cargo.toml`, which makes the JSON itself (research R5); `cargo deny check` and the mobile builds pass.

---

## Phase 2: Foundational (blocking)

**Purpose**: The events, phases, and budget as pure types; the manifest's `events`; the changed sandbox port.

### Domain

- [X] T002 [P] Write `crates/domain/tests/it/extension_events.rs`: every `EventName` by name, number, family, and `needs` (R1, R3); `EventData::request` keeps only the headers of R5, in their order, never a forbidden one, and with a property test over random headers and sizes cuts at a character and names what it cut (`data-model.md` `EventLimits.event`, `EventLimits.value`); `content`, `answering`, `sent`, `system` likewise; `Phase::allows` is the table of R6; `RequestBudget::share` for 0, 1, 2, 3, 20, and 1,000 handlers (R8).
- [X] T003 Implement T002 in `crates/domain/src/extension/{events,phase}.rs`: `data-model.md` `EventName`, `Event`, `EventData`, `EventLimits`, `Phase`, `HostCall`, `RequestBudget`, and `Subscriptions` (its methods; made in application).
- [X] T004 Extend `crates/domain/tests/it/extension_access.rs`, then change `crates/domain/src/extension/{capability,interface,version}.rs`: `data-model.md` `Capability` with `ObserveRequests` and `import_module` as an `Option`; `EntryPoint::Event` and its type; `events.read` among `HostInterface::FUNCTIONS` without a capability; version 0.3.0. `HostInterface::misuses` refuses a wrong type of `whispercms_event` and of `read`.

### Manifest and checks

- [X] T005 Extend `crates/application/tests/it/extension_manifest.rs` with `events`: every name, an unknown one with the closest, a duplicate, a theme with events, a value that is no list; then implement it in `crates/application/src/extensions/manifest.rs` and `crates/domain/src/extension/manifest.rs` (`data-model.md` `Manifest.events`), and take `events` out of `RESERVED_MANIFEST_SETTINGS`.
- [X] T006 Add the `ProblemCode`s of R2 to `crates/application/src/configuration/problem.rs`; extend `crates/application/tests/it/extension_check.rs` with each, alone and together, `capability-not-requested` for a request-time event included; then compare events, export, and capabilities in `crates/application/src/extensions/check.rs`.
- [X] T007 [P] Extend the conformance suite `crates/testkit/src/conformance/module_reader.rs` and `crates/testkit/src/packages.rs` (modules with `whispercms_event` and `read`), then `crates/adapter-wasm/src/shape.rs` where needed.

### The sandbox port

- [X] T008 Change `Sandbox::run` to take a `Call` (`data-model.md` `Call`) in `crates/application/src/extensions/sandbox.rs`, and `invoke` in `crates/application/src/extensions/invoke.rs`; adapt `load.rs` (the start is a `Call` with the limits of one invocation), `crates/testkit/src/fakes/sandbox.rs` (records every `Call`), and the tests of feature 21. `Invocation` gains `data-model.md` `Invocation.out_of_phase`. Existing tests pass unchanged in meaning.
- [X] T009 Extend the conformance suite `crates/testkit/src/conformance/sandbox.rs`: an event's data is read whole, with too little room (returns the length, copies nothing), with an address or room outside memory (a fault), out of phase in `whispercms_start` (`-1`, counted in `out_of_phase`, no failure); `read` costs units per byte; a call's own work and time limits end it as `OutOfWork` and `OutOfTime`; the same call gives the same result. Then implement it in `crates/adapter-sandbox/src/{engine,host}.rs`, with the canonical JSON of R5.

**Checkpoint**: The rules exist, packages with events are checked, and the sandbox carries events.

---

## Phase 3: User Story 1 — An extension reacts to what happens on the site (P1) 🎯 MVP

**Goal**: Plugins subscribed to events are invoked for each request that passes ingress and for the server's start and stop.

**Independent Test**: A plugin that logs each event's data leaves one line per request, and one for *started* and *stopping*.

- [X] T010 [US1] Write `crates/application/tests/it/extension_events.rs`: `subscriptions` from loaded extensions in name order, an optional `observe-requests` not granted leaves its request-time subscriptions out, the fingerprint changes with them (FR-008); `EventBus` dispatches `request.received`, `content.resolved` only for a found item, `response.answering`, and in `finalize` `response.sent`, each to its subscribers with the right `Call`; `started` and `stopping` with the commit; no subscriptions, no call to the sandbox at all.
- [X] T011 [US1] Implement T010 in `crates/application/src/extensions/events.rs` (`RequestPhases`, `EventBus`, `subscriptions`, `RequestFacts`, `AnswerFacts`, `SentFacts`) and `LoadedExtensions::fingerprint` in `load.rs`; `Answer::NoTheme { item }` in `crates/application/src/serving/{answer,ports}.rs`.
- [x] T012 [US1] Add `crates/testkit/src/fakes/request_phases.rs`, which records each phase it is driven through. Write tests in `crates/adapter-http/tests/it/` that a page, a redirect, a media file, *not found*, *malformed*, and a failed answer each drive observe, propose, apply once, and finalize after the body, also when writing ends early (`complete = false`); a refused request and the health address drive nothing; HEAD and ranges report the bytes written.
- [x] T013 [US1] Implement T012 in `crates/adapter-http/src/{respond,stream,server}.rs`: `Site` gets a generic `RequestPhases`; `finalize` in a blocking task of its own after the body ends (R9).
- [x] T014 [US1] In `crates/whisper/src/serve.rs`, build the `EventBus` from the loaded extensions; dispatch `system.started` before listening and `system.stopping` when the stop signal closes the listener (R10). Write `crates/whisper/tests/it/events.rs`: a signed plugin logs every event of a page request, a redirect, and media, and of start and stop, with the data of R5; the health address logs none. *stopping* ends within the time that requests get to finish, also with 20 subscribers that use their whole limit (FR-018).

**Checkpoint**: Events reach extensions end to end.

---

## Phase 4: User Story 2 — Every request runs the same steps in the same order (P1)

**Goal**: Fixed phases and order; no call out of phase; no re-entry.

**Independent Test**: The same 1,000 requests twice give the same record of handler calls.

- [x] T015 [US2] Extend `crates/application/tests/it/extension_events.rs`: handlers of one event run in name order; events of a request in the order of R1; `Proposed` and `Applied` only come from the phase before (a doctest that `apply` cannot take an `Observed` fails to compile); nothing a handler returns changes the next handler's data; a second request's handlers get nothing of the first's (FR-013).
- [x] T016 [US2] Add hostile handlers to `crates/testkit/src/attackers.rs`: `read` in `whispercms_start`, reads with wrong sizes, many reads, writing over the data it read and reading again; the conformance suite runs each and finds each refused or ending only its call. A test checks that every function of `HostInterface::FUNCTIONS` is in the table of R6 and none dispatches (R7).
- [x] T017 [US2] Write the determinism test of SC-004 in `crates/whisper/tests/it/events.rs`: 1,000 generated requests twice against one site with three plugins; the record of every handler call (event, extension, data without `milliseconds`) is the same.

**Checkpoint**: Order and phases are proved.

---

## Phase 5: User Story 3 — Handlers cannot slow the site beyond a fixed bound (P1)

**Goal**: The request budget and its shares; failures and quarantine; nothing when nothing subscribes.

**Independent Test**: 20 plugins that use their whole budget add at most 50 ms to a request.

- [x] T018 [US3] Extend `crates/application/tests/it/extension_events.rs`: each handler's `Call` has the share of R8 for the registered count; *sent* has its own; system events the limits of one invocation; a failing handler ends only its call and counts towards quarantine; a quarantined or busy one is skipped, counted, no failure, and its share is not given to others; a quarantined one gets no *stopping* (FR-014 to FR-018).
- [x] T019 [US3] Implement T018 in `crates/application/src/extensions/events.rs`.
- [x] T020 [US3] Write `crates/application/tests/extension_events_telemetry.rs`: the span `whisper.extension.dispatch`, the counters and histogram of R11 by event and outcome, a call out of phase logged at most once a minute and counted (FR-011), with no event data in any of them; then add them to `crates/application/src/telemetry/catalogue.rs` and `docs/contributing/observability.md`.
- [x] T021 [US3] Write `crates/whisper/tests/it/events_timing.rs`: SC-001 (no subscriptions, within 2 % of a server without extensions), SC-002 (20 handlers that do nothing, at most 2 ms more at the 95th percentile), SC-003 (20 handlers that use all they may: no request waits more than 50 ms for them, every request answered).

**Checkpoint**: Handlers are bounded.

---

## Phase 6: User Story 4 — The site decides what extensions may observe (P2)

**Goal**: `observe-requests` granted like `log`; reports; no personal data.

**Independent Test**: Without the grant the handler is never invoked for requests, and the reports say why.

- [x] T022 [US4] Extend `crates/application/tests/it/extension_load.rs` and `extension_review.rs`: a required `observe-requests` not granted refuses the plugin with the lines to grant it; optional loads it without request-time subscriptions, and the start report names them.
- [x] T023 [US4] Implement T022 in `crates/application/src/extensions/{load,review}.rs`.
- [x] T024 [US4] Add `crates/testkit/src/random_requests.rs` and a test in `crates/testkit/tests/it/random_requests.rs` (not in `domain`, which cannot use `testkit`, its dependant; the million in `random_requests_timing`, as it takes over a minute in a build with coverage on Windows, and ten thousand in the ordinary tests) that a million random requests, every forbidden header and random addresses among them, never put a forbidden name, cookie, credential, or address into `request.received` (SC-005).
- [x] T025 [P] [US4] Extend `crates/whisper/tests/it/{extension_validate,extension_install}.rs`, then `crates/whisper/src/extension/{report,validate,install}.rs` and `docs/schemas/extension-report.schema.json`: the events section of contracts/whisper-cli.md, text and JSON.
- [x] T026 [P] [US4] Extend `crates/whisper/tests/it/{events,main}.rs`, then `crates/whisper/src/{serve,validate}.rs` and `docs/schemas/serve.schema.json`: registered events per extension; the warning for subscriptions left out; the new problems in `whisper validate`.

**Checkpoint**: Observation is granted, reported, and free of personal data.

---

## Phase 7: User Story 5 — Write a handler from the documentation (P3)

**Goal**: The documentation of host interface 0.3.0, with an example that tests build and run.

**Independent Test**: The example passes `whisper extension validate` and logs each event.

- [x] T027 [US5] Write `docs/guide/extensions.md` sections: events, their data and limits, the phases and the calls each allows, order, budgets, `observe-requests`, the new problem codes, and the example of contracts/host-interface.md; extend `crates/application/tests/it/extension_docs.rs` so that the tables match the code and the example is built and run by `crates/whisper/tests/it/events.rs`.

**Checkpoint**: A developer can write a handler from the documentation.

---

## Phase 8: Polish & Cross-Cutting

- [x] T028 [P] Add the benchmark `extensions/dispatch` to `crates/whisper/tests/benchmarks/extensions.rs`, with rounds for at least 40 million instructions.
- [x] T029 [P] Update arc42 per the plan's row 22: `docs/arc42/05,06,08–12`; `docs/flows/WhisperCMS-Flow-Server-{Startup,Delivery}.puml`; `docs/arc42/workspace.dsl`; regenerate and check the diagrams.
- [x] T030 [P] Update `docs/guide/usage.md` and `docs/changelog.md`.
- [x] T031 Follow `quickstart.md` by hand and record anything that differs. — Steps 1 and 2 by hand on macOS (the documented example translated, sealed, signed, installed; `whisper validate` without the grant): as written. Steps 3 to 6 need a signed, trusted commit, so they were checked by the process tests that run the real binary: `events::the_documented_examples_run_as_they_say`, `events::the_report_names_the_events_of_each_extension_and_those_left_out`, `events::a_plugin_hears_every_event_of_requests_and_of_the_server` (no cookie, nothing for the health address, `system.stopping` last), the quarantine tests of `extension_events`, and SC-003 of `events_timing`. Nothing differs.
- [x] T032 Run the fast local checks: `cargo llvm-cov clean --workspace`, `cargo xtask check --except timing benchmarks`, and the timing tests of `events_timing` and `extension_timing` by name in a release build; close every gap in coverage. — All passed on macOS; three regions that llvm-cov scored by one instantiation were moved into closures; SC-001 gained a second server without extensions as a control, since its 2 % bound is about the noise of measuring (±3 % here).

---

## Dependencies & Execution Order

- Phase 1, then Phase 2 (T002 → T003 → T004; T005 → T006; T007 after T004; T008 → T009).
- US1 (Phase 3) needs Phase 2. US2, US3, and US4 need US1's `EventBus` (T011). US5 needs US1 to US4.
- T014 grants `observe-requests` in its site's policy: deciding a grant is feature 21's `Access::decide`, which T004 extends to the new capability; T022 and T023 add what is particular to subscriptions.
- Phase 8 needs all stories; T032 is last.

### Parallel Opportunities

- T002 and T005 at the start of Phase 2; T007 beside T008.
- T025 and T026; T028, T029, and T030.

## Implementation Strategy

1. **MVP**: Phases 1 to 3: events reach plugins end to end.
2. Then US2 and US3, which prove order and bound the cost, before anything is shown to administrators.
3. US4 and US5, then Phase 8.
