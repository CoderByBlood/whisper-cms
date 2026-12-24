---

description: "Tasks for feature 027: Plugin endpoints"
---

# Tasks: Plugin Endpoints

**Input**: Design documents from `/specs/027-plugin-endpoints/`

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

- [X] T001 Add `hmac` 0.13 to `Cargo.toml` and `crates/domain/Cargo.toml` (research R9), and run `cargo xtask check --only deny audit dependency-graph`

---

## Phase 2: Foundational (blocking)

**Purpose**: The rules of endpoints and answers, the host interface 0.3.4, and the changed ports with fakes and suites. A server behaves as before at the end of this phase.

### Rules in `domain`

- [X] T002 [P] Move the pattern of a theme's routes to `crates/domain/src/address/pattern.rs` as `data-model.md` `address::Pattern`, without its reserved names, which stay in `crates/domain/src/theme/pattern.rs`; doctests and `crates/domain/tests/it/address_pattern.rs` for the new place. `crates/domain/tests/it/theme_routes.rs` passes unchanged
- [X] T003 [P] Write `crates/domain/tests/it/endpoint_declared.rs` for `data-model.md` `EndpointName`, `EndpointMethod`, `EndpointPath`, `SeenHeader`, `MessageLimit`, `Endpoint`, `Endpoints`, `SecretLabel`, `ProofNeed`, and `Form`: every limit from both sides, every name of contracts/configuration.md, *Headers that no plugin sees*, overlaps, and signatures and largest messages at a `GET`; in `crates/domain/tests/it/secrets.rs`, `SecretName::of_plugin` (research R10): the property that different plugins never share a name, and names that are too long; and `Proven` for an endpoint that needs no proof, which no other endpoint gives
- [X] T004 [P] Write `crates/domain/tests/it/endpoint_table.rs` for `data-model.md` `EndpointTable` and `address::servers_own`: found, other methods, nothing; encoded slashes and dots, letter case, a slash at the end, names of publishers with dots; the properties that no address has two owners, that the order of plugins changes nothing, and that `text()` without endpoints adds nothing
- [X] T005 [P] Write `crates/domain/tests/it/endpoint_exchange.rs` for `data-model.md` `EndpointRequest`, `EndpointAnswer`, and `EndpointAnswerProblem`: the JSON of contracts/host-interface.md; every status, type, header, and size of contracts/http.md from both sides; text that is not UTF-8; redirects that leave the site or its base address; and that no problem has anything of the answer
- [X] T006 Implement `crates/domain/src/endpoint.rs`, `crates/domain/src/endpoint/{name,path,declared}.rs`, and the declarations in `crates/domain/src/proof/form.rs`: `data-model.md` `EndpointName` (its text), `EndpointMethod`, `EndpointPath` (its pattern), `SeenHeader` (its text), `MessageLimit` (its bytes), `Endpoint` (its description, headers, and limit), `Endpoints`, `SecretLabel` (its text), `ProofNeed`, and `Form`; `Proven` for an endpoint without a proof in `crates/domain/src/proof.rs`; and `SecretName::of_plugin` in `crates/domain/src/secrets/name.rs`, which the check of a manifest needs (T002, T003)
- [X] T007 Implement `crates/domain/src/endpoint/table.rs` and `servers_own` in `crates/domain/src/address/path.rs`: `data-model.md` `EndpointTable` and `address` (T004)
- [X] T008 Implement `crates/domain/src/endpoint/{request,answer}.rs`: `data-model.md` `EndpointRequest`, `EndpointAnswer`, and `EndpointAnswerProblem`, with the directives of `Cache-Control` shared with `crates/domain/src/theme/header.rs` (T005)
- [X] T009 Extend the host interface to 0.3.4 (research R13), with tests first in `crates/domain/tests/it/{extension_access,extension_events,extension_manifest}.rs`:
  - `data-model.md` `Capability`, `EntryPoint`, `HostCall`, and `Phase` in `crates/domain/src/extension/{capability,phase,interface,version}.rs`, with the text of contracts/configuration.md, *Policy*; `^0.3` accepts 0.3.4;
  - `data-model.md` `Manifest` (its `endpoints`) in `crates/domain/src/extension/manifest.rs`, written by `to_toml`; a manifest without them is written as before.

### Ports, fakes, and suites

- [X] T010 Add `Call::endpoint`, `Surroundings::message`, and the answer with head and content (contracts/library-api.md) in `crates/application/src/extensions/sandbox.rs`. Write first: the fakes `crates/testkit/src/fakes/{surroundings,sandbox}.rs`, and in `crates/testkit/src/conformance/{surroundings,sandbox}.rs` every number of contracts/host-interface.md in every phase, with and without the capability; messages of every size, copied in parts; the last answer counts; one that is too large; faults; and the work of a call
- [X] T011 Implement `whispercms:endpoint` and the entry point in `crates/adapter-sandbox/src/endpoint.rs` (new), `engine.rs`, and `host.rs`, and pass the suite of T010 on `wasmi` in `crates/adapter-sandbox/tests/it/conformance.rs`
- [X] T012 Read `[endpoints]` (contracts/configuration.md, *Manifest*) in `crates/application/src/extensions/{manifest,check}.rs`: `data-model.md` `Manifest` (its `endpoints`). Tests first in `crates/application/tests/it/{extension_manifest,extension_check}.rs`: each problem at its place, themes, the capability without endpoints and the reverse, and a module without the entry point and the reverse

**Checkpoint**: All tests pass; a server behaves as before.

---

## Phase 3: User Story 1 - Another service tells the site that something happened (Priority: P1) 🎯 MVP

**Goal**: A message reaches a plugin's handler unchanged, and the sender gets its answer.

**Independent Test**: A message sent to a granted endpoint gives the plugin the same bytes, and the sender the plugin's status and text.

- [X] T013 [P] [US1] Write `crates/application/tests/it/endpoints.rs` for the event bus with fakes: the order of research R7, what a handler is given (FR-011) and is not (FR-012), events without the query, and none for a request that was refused before, proposals judged as *no page*, the handler's budget beside that of events, and which plugins are registered. Add the `compile_fail` doctests of `RequestPhases::endpoint` (contracts/library-api.md)
- [X] T014 [P] [US1] Write `crates/adapter-http/tests/it/endpoints.rs`, with `RequestPhases::endpoint` and `RequestPhases::endpoints` in the fake `crates/testkit/src/fakes/request_phases.rs`: every row of contracts/http.md, *Refused before the plugin runs*, but those of proofs, in its order; every check of ingress before them; preflights and the port that only redirects; every protective header; and 405 as before outside `/_whisper/`
- [X] T015 [P] [US1] Write `crates/adapter-http/tests/it/messages.rs`: the same bytes for every size from nothing to the limit (SC-005), in pieces, without a length, with a wrong one, `Expect: 100-continue` for messages that are and are not acceptable, a connection used again, and 50 messages of 1 MiB, some at the same time, over one connection of HTTP/2 (research R5), whose other limits still hold in `http2_limits.rs`
- [X] T016 [P] [US1] Write `crates/application/tests/endpoint_telemetry.rs` and `crates/adapter-http/tests/telemetry_endpoints.rs`: each metric, outcome, span, and warning of contracts/configuration.md, *Telemetry*, and that no query, varying segment, header value, or message is in any of them (FR-026)
- [X] T017 [P] [US1] Write `crates/whisper/tests/it/endpoints_serve.rs`, with its plugins in `crates/testkit/src/packages/`: scenarios 1 to 5 of US1 on a whole server, also with a base address that has a path, and plugins made before this feature (FR-028)
- [X] T018 [US1] Implement `crates/application/src/extensions/endpoints.rs`: registering what is granted, and the call of a request, as the root `application::extensions::endpoints` in `crates/xtask/request-path.toml`, with the test first in `crates/xtask/tests/it/request_path.rs`
- [X] T019 [US1] Add `RequestPhases::endpoint` and `endpoints`, and the second sandbox of `data-model.md` `EventBus`, in `crates/application/src/extensions/{events,invoke}.rs`, the table to the fingerprint in `crates/application/src/serving/start.rs` (FR-005), and the telemetry in `crates/application/src/telemetry/catalogue.rs` (T013, T016)
- [X] T020 [US1] Look up the table after all other checks in `crates/adapter-http/src/ingress.rs` and `crates/adapter-http/src/ingress/check.rs` (research R3, R4): 404 for everything else below `/_whisper/`. Tests that expected a theme's page or 405 there are changed to what FR-007 now says, and no others (T014)
- [X] T021 [US1] Read messages in `crates/adapter-http/src/message.rs` (new), and let the budget of HTTP/2 grow in `crates/adapter-http/src/budget.rs`, with `Limits` in `server.rs` (research R5) (T015)
- [X] T022 [US1] Answer in `crates/adapter-http/src/endpoint.rs` (new), `respond.rs`, and `pages.rs`, and pass the bus to it in `crates/whisper/src/serve.rs` (T014, T016, T017). Until T027, an endpoint that needs a proof answers 503

**Checkpoint**: A service can reach a plugin.

---

## Phase 4: User Story 2 - Only the real sender is believed (Priority: P1)

**Goal**: Only a proven message reaches an endpoint that needs a proof.

**Independent Test**: Of messages with a right, a wrong, an old, and no signature, only the first reaches the plugin.

- [X] T023 [P] [US2] Write `crates/domain/tests/it/proof.rs` for `data-model.md` `ProofKey`, `Pending`, `Proven`, and `Unproven`: the examples of GitHub and Slack; for the other forms, messages signed by an independent program, with that program and its output in `crates/domain/tests/fixtures/proofs/`, or complete examples of the services' own libraries (SC-010); several signatures; repeated and malformed headers; times at 5 minutes from both sides; secrets that do not fit; that `Debug` shows nothing; and the properties that what `sign` makes is right, and any changed bit is wrong
- [X] T024 [P] [US2] Write `crates/testkit/src/random_proofs.rs` and `crates/domain/tests/it/random_proofs.rs`: random and altered proofs of every form from a fixed seed; none is right (SC-010); a million in a release build, fewer in the normal run
- [X] T025 [P] [US2] Extend `crates/application/tests/it/endpoints.rs` for `take_secrets`, with the `SecretsStore` fake: each secret once, missing, unreadable, and not usable ones, and no reading when none is needed. Extend `crates/adapter-http/tests/it/endpoints.rs`: a wrong token is refused before anything of the message is read, 401 are equal to the byte, and all that concerns proofs in contracts/http.md. Extend both telemetry tests of T016: reasons, and no secret and no proof anywhere (FR-033)
- [X] T026 [P] [US2] Write `crates/whisper/tests/it/endpoints_proofs.rs`: scenarios 1 to 5 of US2 on a whole server for every form, a secret of another environment, and no failure counted for the plugin (FR-031)
- [X] T027 [US2] Implement `crates/domain/src/proof/{check,sign}.rs`: `data-model.md` `ProofKey` (its secret), `Pending`, `Proven` for a right proof, and `Unproven` (research R8) (T023, T024)
- [X] T028 [US2] Take the secrets at the start (research R10): `take_secrets` in `crates/application/src/extensions/endpoints.rs`, `TrustedReader::EndpointProofs` in `crates/application/src/secrets/use_cases.rs`, and the warnings in `crates/whisper/src/serve.rs`; and check in two steps in `crates/adapter-http/src/endpoint.rs` (T025, T026)

**Checkpoint**: Messages can be trusted.

---

## Phase 5: User Story 3 - An endpoint cannot harm the site (Priority: P1)

**Goal**: Whatever endpoints and callers do, pages are answered as before.

**Independent Test**: Hostile endpoints are called all at once while visitors read pages, and every page is as fast as the targets say.

- [X] T029 [P] [US3] Extend `crates/application/tests/it/endpoints.rs`: scenarios 1, 2, and 4 of US3; every ending; quarantine shared with the plugin's other handlers; and a bad answer as a failure
- [X] T030 [P] [US3] Extend `crates/adapter-http/tests/it/{endpoints,messages}.rs`: places and the wait for one, no place and no thread while a message arrives, room for one caller and for all, 408, callers that leave before their message is there and after, and a server that stops meanwhile
- [X] T031 [P] [US3] Write `crates/testkit/src/random_answers.rs` and `crates/domain/tests/it/random_answers.rs`: random answers of a hostile endpoint from a fixed seed; whatever is accepted is on the lists (SC-004); a million in a release build, fewer in the normal run
- [X] T032 [P] [US3] Write `crates/whisper/tests/it/endpoints_hostile.rs`: scenarios 1 to 5 of US3 on a whole server, also through a real module that answers at random
- [X] T033 [P] [US3] Write `crates/whisper/tests/it/endpoints_timing.rs` for SC-001 to SC-003. SC-001 is measured by the request benchmarks against `main`, and here for a site with a plugin that has no endpoints
- [X] T034 [US3] Complete places, the wait, and room in `crates/adapter-http/src/{endpoint,message,server}.rs` (research R5, R6), and failures in `crates/application/src/extensions/{endpoints,events}.rs` (T029 to T032), and pass T033 in a release build

---

## Phase 6: User Story 4 - The administrator knows and decides which addresses are open (Priority: P1)

**Goal**: Every open address is in a report, and none is open without a grant.

**Independent Test**: With and without the grant, reports list every address, and only with it does one answer.

- [X] T035 [P] [US4] Write `crates/whisper/tests/it/endpoints_grants.rs`: scenarios 1 to 4 of US4; without the grant, every answer, header, and event told to other plugins is the same as when the plugin is not installed (SC-007); and with several plugins, content, redirects, media, and theme routes, each address has at most one that answers it (SC-006)
- [X] T036 [P] [US4] Extend `crates/application/tests/it/{extension_review,extension_install}.rs` and `crates/whisper/tests/it/{extension_validate,extension_install,serve}.rs` for contracts/configuration.md, *Reports*
- [X] T037 [US4] Implement the reports in `crates/application/src/extensions/{review,install,load}.rs`, `crates/whisper/src/{serve,validate}.rs`, `crates/whisper/src/extension/`, and `docs/schemas/{extension-report,serve}.schema.json` (T035, T036)

**Checkpoint**: The four P1 stories are complete. Nothing before this may be released.

---

## Phase 7: User Story 5 - Visitors and programs read from an endpoint (Priority: P2)

**Goal**: Calendars, pictures, and callbacks work in browsers.

**Independent Test**: A plugin with one endpoint for each of the three.

- [X] T038 [P] [US5] Extend `crates/adapter-http/tests/it/{endpoints,cors}.rs`: `HEAD`, tags and 304, redirects, `no-store` unless said otherwise and always with a proof, CORS for `GET`, and `X-Whisper-Handlers` in development mode
- [X] T039 [P] [US5] Write `crates/whisper/tests/it/endpoints_read.rs`: scenarios 1 to 5 of US5 on a whole server, with a calendar, an SVG picture, and a payment callback
- [X] T040 [US5] Complete `crates/adapter-http/src/endpoint.rs` with tags, `HEAD`, and caching (T038, T039)

---

## Phase 8: User Story 6 - An endpoint tells other plugins (Priority: P2)

**Goal**: What an endpoint emits reaches its subscribers.

**Independent Test**: The caller gets its answer, and a subscriber's handler runs once.

- [X] T041 [P] [US6] Extend `crates/application/tests/it/{plugin_events,plugin_event_grants}.rs`: scenarios 1 to 4 of US6, order, parts of what the handler left, a failed handler and a bad answer, and every call that a subscriber may not make then
- [X] T042 [P] [US6] Write `crates/whisper/tests/it/endpoints_events.rs`: scenarios 1 to 4 of US6 on a whole server, also when the caller leaves early
- [X] T043 [US6] Let `during` be an endpoint in `crates/application/src/extensions/{sandbox,emitting,events}.rs`: `data-model.md` `Call` (T041, T042)

---

## Phase 9: User Story 7 - Write and test an endpoint with the SDK (Priority: P2)

**Goal**: Endpoints with types in Rust and AssemblyScript, testable alone.

**Independent Test**: The same endpoint in both languages gives the same answers.

### Tests for User Story 7

- [X] T044 [P] [US7] Write `crates/sdk/tests/it/endpoint.rs` and extend `crates/sdk/tests/it/{dispatch,plugin,host}.rs` and the doctests for contracts/sdk.md, *Rust*: every constructor, the section, `Recorder`, and each `compile_fail`
- [X] T045 [P] [US7] Extend `crates/domain/tests/it/{extension_project,extension_trial}.rs`, `crates/adapter-config/tests/it/test_file.rs`, `crates/application/tests/it/{extension_build,extension_trial}.rs`, `crates/testkit/src/conformance/toolchain.rs`, and `crates/sdk-test/tests/it/run.rs` for contracts/test-file.md and contracts/sdk.md, *Build*: each refusal of a server gives the same status in a test file (US7 scenario 3), and no report shows a secret
- [X] T046 [P] [US7] Extend `crates/adapter-toolchain/tests/it/{assemblyscript,rust}.rs`: declarations from `package.json` and from the section, and each refusal of contracts/sdk.md
- [X] T047 [P] [US7] Write the same plugin with every status, type, header, and form of proof in both languages, in `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/endpoints/`, and `crates/whisper/tests/it/endpoints_sdk.rs`: both give the same manifest and the same answers (SC-009). It reruns only if the log says that time or work ran out, by `Shop::tested`

### Implementation for User Story 7

- [X] T048 [US7] Implement `crates/sdk/src/{endpoint,answer}.rs`, and extend `crates/sdk/src/{dispatch,host,lib,plugin,recorder,section,wasm}.rs`. The imports and the export are the only `unsafe`, with their `SAFETY` comments (T044)
- [X] T049 [US7] Implement `sdk/assemblyscript/assembly/endpoint.ts`, and extend `entry.ts`, `host.ts`, and `index.ts` (T047)
- [X] T050 [US7] Read declarations in `crates/adapter-toolchain/src/{module,declared,assemblyscript}.rs` (T046)
- [X] T051 [US7] Write manifests with `endpoints`, the capability, and `^0.3.4` in `crates/domain/src/extension/project.rs` and `crates/application/src/extensions/build.rs`: `data-model.md` `project::Settings` (its `endpoints`) and `compose` (T045)
- [X] T052 [US7] Call endpoints in test files: `data-model.md` `trial::{Sent, Expectation, StepResult}` in `crates/domain/src/extension/trial.rs`, `crates/application/src/extensions/trial.rs`, `crates/adapter-config/src/test_file.rs`, `crates/sdk-test/src/`, and `docs/schemas/extension-test.schema.json`, with the table, proofs, and answers of `domain` that a server uses (T045)
- [X] T053 [US7] Extend `source-rules` in `crates/xtask/src/source_rules.rs`: the new exports of the AssemblyScript SDK, and that statuses, types, headers, and limits are the same in `domain` and both SDKs (SC-009), test first in `crates/xtask/tests/it/`

---

## Phase 10: Verification & Cross-Cutting Concerns

- [X] T054 [P] Add the benchmarks `serving/endpoint` in `crates/whisper/tests/benchmarks/serving.rs` and `extensions/endpoint` in `crates/whisper/tests/benchmarks/extensions.rs`, with allowances from measured numbers. The existing benchmarks do not get slower
- [X] T055 [P] Write the chapter on endpoints of `docs/guide/extensions.md`, and update `docs/guide/{policy,secrets,usage}.md` for FR-006 and FR-027: declaring, addresses, limits, lists, answers, every form of proof with its services, storing and changing a secret, every problem, that anybody can call, that a message can come twice, that nothing can be stored yet, and that a proxy has to pass on `/_whisper/plugins/`. The examples, a webhook and an address for reading, are run in `crates/whisper/tests/it/endpoints_docs.rs`
- [X] T056 [P] Correct the whole of `README.md` (FR-029): that there is code and what it can do, every crate, every guide, schemas, and flows, and every other statement that is no longer true
- [X] T057 [P] Update `docs/changelog.md`, with what changes below `/_whisper/`, and `docs/contributing/observability.md`
- [X] T058 [P] Update arc42 as plan row 22 says: `docs/arc42/` 03, 05, 06, 08 to 12, with AD-105 to AD-108, S-20, R-33, and TD-51 extended, and `docs/flows/WhisperCMS-Flow-Server-Endpoint.puml` (new); then `cargo make generate-diagrams` and `cargo make check-diagrams`
- [X] T059 Remove code that no contract reaches (XVII.2), and reach 100 % coverage on this platform
- [X] T060 Follow quickstart.md by hand in both languages, and time a developer's way from nothing for SC-008
- [X] T061 Run the fast local check of `docs/contributing/engineering-standards.md` from a clean coverage state, the timing tests of T024, T031, and T033 by name, and the Linux benchmarks against `498e68d` after the last change of code

---

## Dependencies & Execution Order

- **Setup** (T001) → **Foundational** (T002 to T012) → every story.
- In the foundation: T002 and T003 → T006; T004 → T007, after T006; T005 → T008, after T006; T009 after T006; T010 after T008 and T009; T011 after T010; T012 after T009.
- **US1** first, as every story needs an endpoint that answers. In it, T018 → T019 → T020 → T021 → T022.
- **US2**, **US3**, and **US5** need US1. **US4** needs US2, whose secrets its reports show. **US6** needs US1. **US7** needs US2 and US6.
- US2, US3, and US5 change `crates/adapter-http/src/endpoint.rs`, so they follow one another.
- **Verification** comes last. Within a story: tests, `domain`, `application`, adapters, `whisper`.

## Parallel Examples

- **Foundation**: T002 to T005 together; then T012 beside T010 and T011.
- **US1**: T013 to T017. **US2**: T023 to T026. **US3**: T029 to T033. **US4**: T035 and T036. **US5**: T038 and T039. **US6**: T041 and T042. **US7**: T044 to T047, then T048 beside T049 and T050.
- **Verification**: T054 to T058.

## Implementation Strategy

1. **MVP**: Phases 1 to 3. A service reaches a plugin.
2. **Safe to serve**: Phases 4 to 6. Nothing before them may be released: endpoints are untrusted code that anybody can call.
3. **Complete**: Phases 7 and 8, then the SDKs in 9.
4. At every checkpoint the whole suite passes. The feature is one pull request.

## Coverage of the Specification

| Requirement | Tasks |
|---|---|
| FR-001 | T003, T006, T012 |
| FR-002 | T003, T006, T014 |
| FR-003 | T003, T006, T012 |
| FR-004 | T004, T007, T035 |
| FR-005 | T004, T018, T019 |
| FR-006 | T009, T012, T037, T055 |
| FR-007 | T014, T020, T035 |
| FR-008 | T014, T020 |
| FR-009 | T015, T021 |
| FR-010 | T015, T021, T030, T034 |
| FR-011 | T005, T008, T010, T013 |
| FR-012 | T003, T006, T013 |
| FR-013 | T005, T008 |
| FR-014 | T014, T022, T038, T040 |
| FR-015 | T005, T008, T010, T029 |
| FR-016 | T003, T023, T027 |
| FR-017 | T013, T019 |
| FR-018 | T014, T029, T034 |
| FR-019 | T030, T033, T034 |
| FR-020 | T013, T019 |
| FR-021 | T010, T041, T043 |
| FR-022 | T010, T011, T018 |
| FR-023 | T044, T046, T047, T048, T049, T050, T051 |
| FR-024 | T045, T052 |
| FR-025 | T036, T037 |
| FR-026 | T016, T019 |
| FR-027 | T055 |
| FR-028 | T009, T017 |
| FR-029 | T056 |
| FR-030 | T023, T025, T027, T028 |
| FR-031 | T023, T025, T026, T028 |
| FR-032 | T003, T006, T025, T028 |
| FR-033 | T023, T025, T045 |
| FR-034 | T025, T026, T028 |
| SC-001 | T033, T054 |
| SC-002 | T033 |
| SC-003 | T033 |
| SC-004 | T031, T032 |
| SC-005 | T015 |
| SC-006 | T004, T035 |
| SC-007 | T035 |
| SC-008 | T060 |
| SC-009 | T047, T053 |
| SC-010 | T023, T024 |
