---

description: "Tasks for feature 028: Outbound network capability"
---

# Tasks: Outbound Network Capability

**Input**: Design documents from `/specs/028-outbound-network/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Tasks are grouped by user story. P1: US1 to US4; P2: US5 to US8. Until US7, plugins in tests are modules written in WebAssembly's text form by `testkit`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US8)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`. Tests that capture telemetry are in a binary of their own, `tests/<name>.rs`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Network in tests**: only servers on this machine. No test looks up a real name or leaves the computer.
- **Time in tests**: decisions are given their moments. Real time is measured only in modules `*_timing`. If one fails, the code is made faster; a limit is changed only after asking the user.
- **Coverage**: 100 % on every platform on its own; the two deviations of plan.md, Complexity Tracking, are the only code not measured.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 Create `crates/adapter-outbound/` with `Cargo.toml`, `src/lib.rs`, and `tests/it/main.rs`, and add the dependencies of plan.md, *Dependency Register*, to `Cargo.toml`. Add the crate to `crates` in `crates/xtask/request-path.toml` (research R15), test first in `crates/xtask/tests/it/request_path.rs`, and run `cargo xtask check --only deny audit dependency-graph allowlist source-rules`

---

## Phase 2: Foundational (blocking)

**Purpose**: The rules of services, the host interface 0.3.5, and the ports with fakes and suites. A server behaves as before at the end of this phase.

### Rules in `domain`

- [X] T002 [P] Write `crates/domain/tests/it/service_declared.rs` for `data-model.md` `ServiceHost`, `Service`, `Services`, `KeyNeed`, `ServiceGrant`, and `ServiceGrants`: every limit from both sides, each way of writing a host that is refused, ports, addresses, names with one label, and every refused header of contracts/services.md, *Headers*
- [X] T003 [P] Write `crates/domain/tests/it/service_address.rs` for `data-model.md` `is_public`: the first and last address of each range of research R6 and their neighbours; the property that an IPv4 address is judged alike when it is mapped or in NAT64
- [X] T004 [P] Write `crates/domain/tests/it/service_call.rs` for `data-model.md` `ServiceCall`, `ServiceAnswer`, `CallFailure`, `CallRefusal`, and `Outcome`: the JSON of contracts/host-interface.md, every limit of contracts/services.md from both sides, which failures and statuses are repeated, and the property that no accepted path or header has a line break or changes the host
- [X] T005 [P] Write `crates/domain/tests/it/service_breaker.rs` for `data-model.md` `Breaker`, *States of a service*: every row, the doubling and its limit, one call at a time while trying, and that `no-key` and `paused` do not count
- [X] T006 Implement `crates/domain/src/service.rs` and `crates/domain/src/service/{host,declared,grant}.rs`: `data-model.md` `ServiceHost` (its name and port), `Service` (its description, key, and `waits`), `Services` (their number), `KeyNeed` (its header, user, and `SecretLabel`), `ServiceGrant` (its `encrypted` and `wait`), and `ServiceGrants` (T002)
- [X] T007 [P] Implement `crates/domain/src/service/address.rs`: `data-model.md` `is_public` (T003)
- [X] T008 Implement `crates/domain/src/service/{call,answer,outcome}.rs`: `data-model.md` `ServiceCall` (its path, headers, message, note, time, and `repeat`), `ServiceAnswer` (its headers and content), `CallFailure`, `CallRefusal`, and `Outcome` (T004)
- [X] T009 [P] Implement `crates/domain/src/service/breaker.rs`: `data-model.md` `Breaker` (its failures and `Paused.pause`) (T005)
- [X] T010 Extend the host interface to 0.3.5 (research R14), with tests first in `crates/domain/tests/it/{extension_access,extension_events,extension_manifest,policy}.rs`:
  - `data-model.md` `Capability`, `EntryPoint`, `HostCall`, and `Phase` in `crates/domain/src/extension/{capability,phase,interface,version}.rs`, with the texts of contracts/configuration.md, *Policy*, and the table of contracts/host-interface.md, *Phases*, for every phase and call: `wait` only at endpoints (constitution VI.1);
  - `data-model.md` `Manifest` (its `services`) in `crates/domain/src/extension/manifest.rs`, written by `to_toml`; a manifest without them is written as before;
  - `data-model.md` `Grants` (its `services`) in `crates/domain/src/policy/grants.rs`, and in `crates/domain/src/extension/access.rs`.

### Reading declarations and grants

- [X] T011 [P] Read `[services]` of contracts/configuration.md, *Manifest*, in `crates/application/src/extensions/{manifest,check}.rs`. Tests first in `crates/application/tests/it/{extension_manifest,extension_check}.rs`: each problem at its place, themes, each capability without services and the reverse, and a module without the entry point and the reverse
- [X] T012 [P] Read `services` of contracts/configuration.md, *Policy*, in `crates/application/src/policy/validate.rs`. Tests first in `crates/application/tests/it/{policy_grants,policy_validate}.rs`: both ways of writing a host, each mistake, and the warning for a host that is not declared

### Ports, fakes, and suites

- [X] T013 Add `ServiceCaller` and `HandlerPlace` of contracts/library-api.md in `crates/application/src/extensions/outbound/ports.rs`, and the calls of `Surroundings` and `Call::outcome` in `crates/application/src/extensions/sandbox.rs`. Write first: the fakes `crates/testkit/src/fakes/{service_caller,handler_place,surroundings,sandbox}.rs`, the suites `crates/testkit/src/conformance/{service_caller,handler_place}.rs`, and in `crates/testkit/src/conformance/{surroundings,sandbox}.rs` every number of contracts/host-interface.md in every phase, with and without each capability. What a `wait` does that is not refused is added by T039
- [X] T014 Implement the two modules, but not yet the body of `wait`, and the entry point in `crates/adapter-sandbox/src/services.rs` (new), `engine.rs`, and `host.rs`, and pass the suite of T013 on `wasmi` in `crates/adapter-sandbox/tests/it/conformance.rs`. Until T045, `wait` gives -8

**Checkpoint**: All tests pass; a server behaves as before.

---

## Phase 3: User Story 1 - A plugin uses another service (Priority: P1) 🎯 MVP

**Goal**: A handler hands a call over, and its plugin is told what came of it.

**Independent Test**: A granted test service gets the message exactly once, and the handler for answers gets status, headers, and content.

- [X] T015 [P] [US1] Write `crates/application/tests/it/outbound.rs` for `data-model.md` `Outbound`, `Reserved`, `Origin`, `Ready`, and `Due`: the steps of *A background call*, that nothing is made of a handler that failed (FR-006), the number of calls of one handler, chains of 5 and 6 (FR-013), turns between plugins, and a plugin without a grant. The `compile_fail` doctest of contracts/library-api.md is in `crates/application/src/extensions/outbound.rs`
- [X] T016 [P] [US1] Write `crates/application/tests/it/outbound_events.rs` for the bus with fakes: calls from every phase that permits them and from handlers of plugin events, the handler for answers once with its limits and its own sandbox, and who is told of what it emits after a request and after a system event (research R3)
- [X] T017 [P] [US1] Write `crates/adapter-outbound/tests/it/{main,exchange}.rs`, with a test service in `crates/testkit/src/service.rs`: the suite `service_caller`; every method; what is added and left out (contracts/services.md, *Headers*); content that is not UTF-8; redirects and cookies; and a certificate that is right, wrong, or out of date, or whose name differs
- [X] T018 [P] [US1] Write `crates/application/tests/outbound_telemetry.rs` and `crates/whisper/tests/it/services_serve.rs`, with plugins in `crates/testkit/src/packages/`: scenarios 1 to 4 of US1 on a whole server, each metric, outcome, and span of contracts/configuration.md, *Telemetry*, with the link to its cause, that nothing of a call is in any of them (FR-031), and plugins made before this feature (FR-033)
- [X] T019 [US1] Implement `crates/application/src/extensions/outbound.rs` and `outbound/{queue,room}.rs`: `data-model.md` `Outbound`, `Reserved`, `Origin` (its chain), `Ready`, and `Due`, with the limits of research R11, as the root `application::extensions::outbound` in `crates/xtask/request-path.toml` (T015)
- [X] T020 [US1] Add `EventBus::with_services` and `EventBus::work` in `crates/application/src/extensions/{events,emitting,invoke,endpoints}.rs`, and the telemetry in `crates/application/src/telemetry/catalogue.rs` (T016, T018)
- [X] T021 [US1] Implement `crates/adapter-outbound/src/{lib,connect,exchange}.rs` (research R5): connect, encrypt, send, and read within the limits. It calls the first address that the name leads to, and only if that is public or the grant says that the host is internal; T028 adds the rest (T017)
- [X] T022 [US1] Start the thread in `crates/whisper/src/outbound.rs` (new) and `serve.rs` only when a service is granted (research R4), and stop it as research R12 says (T018)

**Checkpoint**: A plugin can use a service.

---

## Phase 4: User Story 2 - The administrator decides where data may go (Priority: P1)

**Goal**: Only granted hosts are reached, and every report names them.

**Independent Test**: Of two declared hosts one is granted. Only that one is ever called, and internal addresses never.

- [X] T023 [P] [US2] Write `crates/adapter-outbound/tests/it/addresses.rs` with a lookup that the test gives: only internal addresses, mixed ones, one that changes between two lookups, more than 4, none, and internal hosts with and without encryption (FR-004, FR-008)
- [X] T024 [P] [US2] Write `crates/testkit/src/random_calls.rs` and `crates/domain/tests/it/random_calls.rs`: random hosts, paths, headers, and addresses from a fixed seed (SC-004); a million in a release build, fewer in the normal run
- [X] T025 [P] [US2] Write `crates/whisper/tests/it/services_grants.rs`: scenarios 1 to 5 of US2 on a whole server; a host that is refused is not looked up, and is in the log once a minute
- [X] T026 [P] [US2] Extend `crates/application/tests/it/{extension_review,extension_install}.rs` and `crates/whisper/tests/it/{extension_validate,extension_install,serve}.rs` for contracts/configuration.md, *Reports*
- [X] T027 [US2] Implement the reports in `crates/application/src/extensions/{review,install,load}.rs`, `crates/whisper/src/{serve,validate}.rs`, `crates/whisper/src/extension/services.rs` (new), and `docs/schemas/{extension-report,serve}.schema.json` (T025, T026)
- [X] T028 [US2] Implement `crates/adapter-outbound/src/lookup.rs` and complete `connect.rs`: several addresses, mixed ones, and the time that each gets (research R5, R6) (T023)

---

## Phase 5: User Story 3 - The plugin never holds the key (Priority: P1)

**Goal**: The service gets the key, and nobody else does.

**Independent Test**: A call with a key arrives with it, and the key is in no output and no answer to the plugin.

- [X] T029 [P] [US3] Write `crates/domain/tests/it/service_key.rs` for `data-model.md` `ServiceKey`: the three forms, secrets of 7 and 8 bytes, line breaks in a secret, `Debug`, and each way of finding it of research R9 in headers and content, also across a border of pieces
- [X] T030 [P] [US3] Extend `crates/application/tests/it/outbound.rs` for `take_keys` with the `SecretsStore` fake: each secret once, missing, unreadable, and too short ones, one shared with an endpoint, and no reading when none is needed. Extend `crates/adapter-outbound/tests/it/exchange.rs`: keys sent, echoed, and compressed answers
- [X] T031 [P] [US3] Write `crates/whisper/tests/it/services_keys.rs`: scenarios 1 to 3 of US3 on a whole server; all output, logs, traces, and reports are searched for the key (SC-006)
- [X] T032 [US3] Implement `crates/domain/src/service/key.rs`: `data-model.md` `ServiceKey` (its secret) (T029)
- [X] T033 [US3] Take the keys at the start: `take_keys` in `crates/application/src/extensions/outbound.rs`, `TrustedReader::ServiceKeys` in `crates/application/src/secrets/use_cases.rs`, the warnings in `crates/whisper/src/serve.rs`, and add and find them in `crates/adapter-outbound/src/exchange.rs` (T030, T031)

---

## Phase 6: User Story 4 - A slow or broken service harms nobody (Priority: P1)

**Goal**: Whatever services do, pages are answered as before.

**Independent Test**: Services hang, never end, and refuse, while plugins call as often as they can; pages are as fast as the targets say, and memory stays in its limit.

- [X] T034 [P] [US4] Extend `crates/application/tests/it/outbound.rs` for research R10 to R12: pauses, both repeats and when there is none (FR-023), repeats that come due during a pause, shares with 1, 4, 16, and 40 plugins, calls in a minute, room that is given back in every case, quarantine, a failing handler for answers (FR-014), and stopping
- [X] T035 [P] [US4] Write `crates/adapter-outbound/tests/it/failures.rs`: each kind of contracts/services.md, *Failures*, that a service can cause; the time for a connection and for all; an answer of exactly the limit and one byte more, with and without its length, and one without end
- [X] T036 [P] [US4] Write `crates/whisper/tests/it/services_hostile.rs`: scenarios 1 to 6 of US4 on a whole server, and SC-007 with pauses that the test shortens through the moments it gives
- [X] T037 [P] [US4] Write `crates/whisper/tests/it/services_timing.rs` for SC-001 to SC-003 and SC-005. SC-001 is measured by the request benchmarks against `main`, and here for a site with a plugin that has no services
- [X] T038 [US4] Complete `crates/application/src/extensions/outbound.rs`, `outbound/{queue,room}.rs`, and `crates/adapter-outbound/src/{connect,exchange}.rs` (T034 to T036), what is logged of pauses and lost calls in `crates/whisper/src/outbound.rs`, and pass T037 in a release build but for SC-005, which T045 completes

**Checkpoint**: The four P1 stories are complete. Nothing before this may be released.

---

## Phase 7: User Story 5 - An endpoint asks a service before it answers (Priority: P2)

**Goal**: An endpoint can wait, and nobody else notices.

**Independent Test**: An endpoint waits for a quick, a slow, and a silent service, with and without the grant, while other endpoints and pages are answered.

- [X] T039 [P] [US5] Extend `crates/testkit/src/conformance/sandbox.rs` and `crates/adapter-sandbox/tests/it/limits.rs`: with one place, another call runs while the first waits; waiting does not count as time or work; several waits; memory and results after going on; and a place that does not come back in time
- [X] T040 [P] [US5] Extend `crates/adapter-http/tests/it/endpoints.rs`: the suite `handler_place` for the place of a handler, other endpoints while one waits, callers that leave meanwhile, stopping, and 503 when no place is free in time
- [X] T041 [P] [US5] Write `crates/application/tests/it/outbound_waiting.rs`: the budget of research R8, how many wait at one time for the server and for a plugin (FR-016), a host that is granted but not for waiting, every other phase, no repeats, pauses, and calls in a minute
- [X] T042 [P] [US5] Write `crates/whisper/tests/it/services_waiting.rs`: scenarios 1 to 5 of US5 on a whole server
- [X] T043 [US5] Make `wait` in `crates/application/src/extensions/{outbound,endpoints,events}.rs`, with the place passed through `RequestPhases::endpoint` (T041)
- [X] T044 [US5] Give the place back in `crates/adapter-http/src/endpoint.rs`: the implementation of `HandlerPlace` (T040)
- [X] T045 [US5] Stop and resume the instance in `crates/adapter-sandbox/src/{engine,places,services}.rs` (research R8) (T039, T042)

---

## Phase 8: User Story 6 - A grant is honored, whatever the service is (Priority: P2)

**Goal**: A model provider is a service like any other.

**Independent Test**: The host of a model provider is declared and granted, a test service stands in its place, and everything is as for another host.

- [X] T046 [P] [US6] Write `crates/whisper/tests/it/services_models.rs`: scenarios 1 to 4 of US6 on a whole server, the first with hosts of known providers compared with another host report by report; and in `crates/xtask/tests/it/request_path.rs` that neither `adapter-outbound` nor `application::extensions::outbound` can reach the model gateway (FR-026)
- [X] T047 [US6] Correct what says otherwise: `docs/features.md` (28), `docs/arc42/{05_building_block_view,06_runtime_view,08_crosscutting_concepts,09_architecture_decisions,11_risks_and_technical_debt,12_glossary}.md`, and `docs/arc42/workspace.dsl`, as constitution 5.0.0 says (V.6, VI) (FR-027)

---

## Phase 9: User Story 7 - Write and test calls with the SDK (Priority: P2)

**Goal**: Calls with types in Rust and AssemblyScript, testable without a network.

**Independent Test**: The same plugin in both languages makes the same calls, and its test files need no service.

### Tests for User Story 7

- [X] T048 [P] [US7] Write `crates/sdk/tests/it/service.rs` and extend `crates/sdk/tests/it/{dispatch,plugin,host}.rs` and the doctests for contracts/sdk.md, *Rust*: every constructor, the section, `Recorder`, and each `compile_fail`
- [X] T049 [P] [US7] Extend `crates/domain/tests/it/{extension_project,extension_trial}.rs`, `crates/adapter-config/tests/it/test_file.rs`, `crates/application/tests/it/{extension_build,extension_trial}.rs`, `crates/testkit/src/conformance/toolchain.rs`, and `crates/sdk-test/tests/it/run.rs` for contracts/test-file.md and contracts/sdk.md, *Build*
- [X] T050 [P] [US7] Extend `crates/adapter-toolchain/tests/it/{assemblyscript,rust}.rs`: declarations from `package.json` and from the section, and each refusal of contracts/sdk.md
- [X] T051 [P] [US7] Write the same plugin with every method, limit, refusal, and kind of failure in both languages, in `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/services/`, and `crates/whisper/tests/it/services_sdk.rs`: both give the same manifest and make the same calls (SC-009). Its toolchain tests are in the group `fixture-builds` of `.config/nextest.toml`

### Implementation for User Story 7

- [X] T052 [US7] Implement `crates/sdk/src/service.rs`, and extend `crates/sdk/src/{dispatch,host,lib,plugin,recorder,section,wasm}.rs`. The imports and the export are the only `unsafe`, with their `SAFETY` comments (T048)
- [X] T053 [US7] Implement `sdk/assemblyscript/assembly/service.ts`, and extend `entry.ts`, `host.ts`, and `index.ts` (T051)
- [X] T054 [US7] Read declarations in `crates/adapter-toolchain/src/{module,declared,assemblyscript}.rs` (T050)
- [X] T055 [US7] Write manifests with `services`, the capabilities, and `^0.3.5` in `crates/domain/src/extension/project.rs` and `crates/application/src/extensions/build.rs`: `data-model.md` `project::Settings` (its `services`) and `compose` (T049)
- [X] T056 [US7] Answer calls in test files: `data-model.md` `trial::{Sent, Expectation, StepResult}` in `crates/domain/src/extension/trial.rs`, `crates/application/src/extensions/trial.rs`, `crates/adapter-config/src/test_file.rs`, `crates/sdk-test/src/`, and `docs/schemas/extension-test.schema.json`, with the rules of `domain` that a server uses (T049)
- [X] T057 [US7] Extend `source-rules` in `crates/xtask/src/source_rules.rs`: the new exports of the AssemblyScript SDK, and that methods, limits, refusals, and failures are the same in `domain` and both SDKs (SC-009), test first in `crates/xtask/tests/it/`

---

## Phase 10: User Story 8 - A server behind a proxy (Priority: P2)

**Goal**: Calls and automatic certificates go through the proxy that the instance names.

**Independent Test**: A server that reaches a service and an authority only through a proxy with a password makes a call, and obtains and renews its certificate.

- [X] T058 [P] [US8] Write `crates/application/tests/it/outbound_settings.rs` for `data-model.md` `configuration::OutboundSettings` and contracts/configuration.md, *Instance settings*: each setting and mistake, the order of setting and variables, `"none"`, variables that cannot be used, and that no problem or `Debug` has a value
- [X] T059 [P] [US8] Write `crates/testkit/src/proxy.rs`, a proxy that records what it sees, asks for a password, refuses, is silent, or leads a name elsewhere; and with it `crates/adapter-outbound/tests/it/proxies.rs`: scenarios 1 to 4 of US8, over `http://` and `https://`, and that nothing of a call is sent to a server with another name
- [X] T060 [P] [US8] Extend `crates/adapter-acme/tests/it/authority.rs`: the suite `certificate_authority` with the authority behind the proxy, with `authority_root`, a direct authority, and each failure as `AuthorityError::Proxy`. Extend `crates/application/tests/it/keep_certificate.rs`: it is tried again as an authority that cannot be reached
- [X] T061 [P] [US8] Write `crates/whisper/tests/it/services_proxy.rs`: a call and the first certificate and its renewal of `whisper serve` through the proxy, by the setting and by variables (SC-010), a missing password, and no password or user in any output (FR-034)
- [X] T062 [US8] Implement `data-model.md` `configuration::OutboundSettings` (its proxy, user, and direct hosts) in `crates/domain/src/configuration/outbound.rs` (new), and read it in `crates/application/src/configuration/{outbound (new),schema,validate}.rs`, `crates/adapter-config/src/render.rs`, and `crates/whisper/src/instance.rs`, with `TrustedReader::OutboundProxy` in `crates/application/src/secrets/use_cases.rs` (T058)
- [X] T063 [US8] Go through the proxy in `crates/adapter-outbound/src/{proxy (new),connect}.rs` (research R5a), and say which one is used in `crates/whisper/src/serve.rs` and `docs/schemas/serve.schema.json` (T059, T061)
- [X] T064 [US8] Go through the proxy in `crates/adapter-acme/src/{client (new),lib,said}.rs` (research R5b), with `AuthorityError::Proxy` in `crates/application/src/certificates/error.rs`, and pass the settings in `crates/whisper/src/certificate.rs` (T060, T061)

---

## Phase 11: Verification & Cross-Cutting Concerns

- [X] T065 [P] Add the benchmark `extensions/service-call` in `crates/whisper/tests/benchmarks/extensions.rs`, with an allowance from measured numbers. The existing benchmarks do not get slower
- [X] T066 [P] Write the chapter *Calling services* of `docs/guide/extensions.md`, and update `docs/guide/{configuration,https,policy,secrets,usage}.md` for FR-032: declaring, granting, limits, failures, repeats, waiting, keys, internal hosts, proxies, every problem, that a call can be lost and can arrive more than once, that answers are untrusted, a model's too (FR-027), what is not found of a key (FR-019), and that an authority must still reach the server (FR-035). Its examples, an email and a check of a payment, run in both languages from the document in `crates/whisper/tests/it/services_docs.rs`
- [X] T067 [P] Update `docs/changelog.md`, with what changes for servers that have `HTTPS_PROXY` (research R5b), `docs/contributing/observability.md`, and `README.md`
- [X] T068 [P] Update arc42 as plan row 22 says: `docs/arc42/` 03, 05, 06, 08 to 12, with AD-109 to AD-113, S-21, R-13, R-22, R-27, R-34, TD-51 extended, and TD-53, and `docs/flows/WhisperCMS-Flow-Server-Service.puml` (new) and `WhisperCMS-Flow-Server-Certificate.puml`; then `cargo make generate-diagrams` and `cargo make check-diagrams`
- [X] T069 Remove code that no contract reaches (XVII.2), and reach 100 % coverage on this platform
- [X] T070 Follow quickstart.md by hand in both languages without a network, and time a developer's way from nothing for SC-008 (scaffold, build, and test took 10 s in Rust and 6 s in AssemblyScript; the rest of the 20 minutes is for reading and typing)
- [X] T071 Run the fast local check of `docs/contributing/engineering-standards.md` from a clean coverage state, the timing tests of T024 and T037 by name, and the Linux benchmarks against `17caa0d` after the last change of code

---

## Dependencies & Execution Order

- **Setup** (T001) → **Foundational** (T002 to T014) → every story.
- In the foundation: T002 → T006; T003 → T007; T004 → T008, after T006; T005 → T009; T010 after T006 and T008; T011 and T012 after T010; T013 after T010; T014 after T013.
- **US1** first, as every story needs a call that is made. In it, T019 → T020 → T021 → T022.
- **US2** and **US3** need US1. **US4** needs US1 and, for calls without a key, US3. **US5** needs US4, whose limits hold for waiting too. **US6** needs US2. **US7** needs US5. **US8** needs US2 and US3.
- US2, US3, US4, and US8 change `crates/adapter-outbound/src/`, so they follow one another.
- **Verification** comes last. Within a story: tests, `domain`, `application`, adapters, `whisper`.

## Parallel Examples

- **Foundation**: T002 to T005 together; then T007 and T009 beside T006; T011 beside T012.
- **US1**: T015 to T018. **US2**: T023 to T026. **US3**: T029 to T031. **US4**: T034 to T037. **US5**: T039 to T042. **US7**: T048 to T051, then T052 beside T053 and T054. **US8**: T058 to T061, then T063 beside T064 after T062.
- **Verification**: T065 to T068.

## Implementation Strategy

1. **MVP**: Phases 1 to 3. A plugin uses a service.
2. **Safe to serve**: Phases 4 to 6. Nothing before them may be released: calls are made for untrusted code.
3. **Complete**: Phases 7 and 8, then the SDKs in 9, and proxies in 10.
4. At every checkpoint the whole suite passes. The feature is one pull request.

## Coverage of the Specification

| Requirement | Tasks |
|---|---|
| FR-001 | T002, T006, T011 |
| FR-002 | T002, T006, T011 |
| FR-003 | T006, T010, T012, T025 |
| FR-004 | T003, T007, T023, T028, T059 |
| FR-005 | T010, T026, T027 |
| FR-006 | T013, T015, T016, T019, T020 |
| FR-007 | T004, T008 |
| FR-008 | T017, T021, T023, T028 |
| FR-009 | T002, T004, T008, T017, T021 |
| FR-010 | T017, T021 |
| FR-011 | T004, T013, T016, T020 |
| FR-012 | T004, T008, T035, T038 |
| FR-013 | T010, T015, T016, T019 |
| FR-014 | T016, T022, T034, T038 |
| FR-015 | T039, T041, T043, T045 |
| FR-016 | T039, T040, T041, T044 |
| FR-017 | T010, T013, T041, T042 |
| FR-018 | T002, T006, T029, T032, T033 |
| FR-019 | T029, T030, T031, T033, T066 |
| FR-020 | T030, T031, T033 |
| FR-021 | T004, T035, T038 |
| FR-022 | T005, T009, T034 |
| FR-023 | T004, T008, T034, T038 |
| FR-024 | T019, T034, T038 |
| FR-025 | T022, T034, T036, T066 |
| FR-026 | T001, T046 |
| FR-027 | T046, T047, T066 |
| FR-028 | T048, T050, T051, T052, T053, T054, T055 |
| FR-029 | T049, T056 |
| FR-030 | T026, T027 |
| FR-031 | T018, T020, T038 |
| FR-032 | T066 |
| FR-033 | T010, T018 |
| FR-034 | T058, T059, T061, T062, T063 |
| FR-035 | T060, T061, T064, T066 |
| SC-001 | T037, T065 |
| SC-002 | T036, T037 |
| SC-003 | T037 |
| SC-004 | T004, T024 |
| SC-005 | T037, T045 |
| SC-006 | T031 |
| SC-007 | T005, T036 |
| SC-008 | T070 |
| SC-009 | T051, T057 |
| SC-010 | T059, T061 |
