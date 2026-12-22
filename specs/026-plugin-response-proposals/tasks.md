---

description: "Tasks for feature 026: Plugins and response proposals"
---

# Tasks: Plugins and Response Proposals

**Input**: Design documents from `/specs/026-plugin-response-proposals/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Tasks are grouped by user story. P1: US1, US2, US3; P2: US4 to US7. Until US7, plugins in tests are modules written in WebAssembly's text form by `testkit`.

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

- [X] T001 Extend the request-path guardrail with the root `application::proposals` in `crates/xtask/request-path.toml`, with the test first in `crates/xtask/tests/it/request_path.rs`. If the guardrail refuses a root that does not exist, the root is added in T011

---

## Phase 2: Foundational (blocking)

**Purpose**: The rules of proposals, the host interface 0.3.2, and the new and changed ports with fakes and suites. The server still answers as before at the end of this phase.

### Rules in `domain`

- [X] T002 [P] Write `crates/domain/tests/it/proposal_kinds.rs` for `data-model.md` `Proposal`, `ProposalRules`, `ErrorStatus`, `Detour`, `AddedHeader`, `ProposalLimits`, and `ProposalRefusal`: every form and every refusal of contracts/host-interface.md, every header and directive of research R9 with commas, line breaks, reporting directives, and weakening values, redirects that lead elsewhere in every way of writing, and the property that an accepted proposal, written and read again, is the same
- [X] T003 [P] Write `crates/domain/tests/it/proposal_insertion.rs` for `data-model.md` `Insertion`, `Place`, `Inserted`, `Condition`, and `ScriptSources`: every entry and relation of research R4, escaping of every value, which entry belongs at which place, conditions at their limits, and for scripts (R7) the property that no address outside the sources passes, with `..`, encoded dots, capitals, ports, credentials, and hosts that only begin alike
- [X] T004 Implement `crates/domain/src/proposal.rs` and `crates/domain/src/proposal/{kind,refusal}.rs`: `data-model.md` `Proposal`, `ProposalRules`, `ErrorStatus` (its number), `Detour` (its `to`), `AddedHeader` (its name, value, and how it joins), `ProposalLimits`, and `ProposalRefusal` (T002)
- [X] T005 Implement `crates/domain/src/proposal/{insertion,script}.rs`: `data-model.md` `Insertion`, `Place`, `Inserted` (its size), `Condition` (its page kinds and path), and `ScriptSources` (its addresses) (T003)
- [X] T006 Implement `data-model.md` `AcceptanceRules` (its 9 booleans) and `Decision` in `crates/domain/src/proposal/rules.rs`, with tests first in `crates/domain/tests/it/proposal_rules.rs`: which rule each kind needs, and the default
- [X] T007 Extend the host interface to 0.3.2 (research R14), with tests first in `crates/domain/tests/it/{extension_access,extension_events,extension_manifest,policy}.rs`:
  - `data-model.md` `Capability`, `HostCall`, and `Phase` in `crates/domain/src/extension/{capability,phase,interface,version}.rs`; `^0.3` accepts 0.3.2;
  - `data-model.md` `Grants` and `Access` (their `scripts`) in `crates/domain/src/policy/{grants,fingerprint}.rs` and `crates/domain/src/extension/access.rs`. Other addresses give another policy fingerprint, and a policy without `scripts` keeps the one it has: test first in `crates/adapter-config/tests/it/policy_fingerprint.rs`;
  - `data-model.md` `Requests` (its `from`) in `crates/domain/src/extension/{capability,manifest}.rs`, written by `to_toml`.

### Ports, fakes, and suites

- [X] T008 Create `crates/application/src/proposals.rs`, and add the port `InsertionMarkup` (contracts/library-api.md, research R3 and R5) in `crates/application/src/proposals/ports.rs`, with `data-model.md` `PagePlaces`, its fake in `crates/testkit/src/fakes/insertion_markup.rs`, and its suite in `crates/testkit/src/conformance/insertion_markup.rs`, run on the fake in `crates/testkit/tests/it/insertion_conformance.rs`. The suite has snippets that are not whole, everything that content may not have, a site's own permitted HTML, and pages with text like tags in scripts, comments, titles, attributes, and text areas, in capitals, without a head, and without a body
- [X] T009 Implement `InsertionMarkup` in `crates/adapter-markup/src/insertion.rs`, and pass the suite of T008 in `crates/adapter-markup/tests/it/conformance.rs`. Compare the places with those of the tree builder of `html5ever` on random pages in `crates/adapter-markup/tests/it/insertion.rs`, with a small `TreeSink` of the tests in `crates/adapter-markup/tests/it/tree.rs` and no new dependency, and check in `complexity_timing.rs` that the time grows with the length only
- [X] T010 Add the port `KeptSnippets` (contracts/library-api.md, research R6) in `crates/application/src/proposals/ports.rs`, after T008, with its fake and suite in `crates/testkit/src/{fakes,conformance}/kept_snippets.rs`, run in `crates/testkit/tests/it/insertion_conformance.rs`, and its adapter in `crates/adapter-cache/src/snippets.rs`, which passes the suite in `crates/adapter-cache/tests/it/conformance.rs`: the limit of memory holds, and an error is not kept
- [X] T011 Extend `crates/application/src/proposals.rs` with `data-model.md` `Proposing`, `Collected`, and `Mode`, and add `Surroundings::propose` and `Invocation.refused` (contracts/library-api.md) in `crates/application/src/extensions/sandbox.rs`. Write first: the fakes `crates/testkit/src/fakes/{surroundings,sandbox}.rs`, and in `crates/testkit/src/conformance/{surroundings,sandbox}.rs` each function and number of contracts/host-interface.md, in each phase, with and without the capability
- [X] T012 Implement both functions in `crates/adapter-sandbox/src/proposals.rs` (new) and `host.rs`: the work of each call, the deadline after it, and the suite of T011 on `wasmi` in `crates/adapter-sandbox/tests/it/conformance.rs`
- [X] T013 Change `RequestPhases`, `Answers`, and `SitePage` (contracts/library-api.md, research R12) in `crates/application/src/{extensions/events,serving/ports,serving/answer,themes/answer}.rs`, `crates/testkit/src/fakes/{request_phases,answers}.rs`, `crates/whisper/tests/benchmarks/serving.rs`, and `crates/adapter-http/src/{respond,page}.rs`. The page becomes bytes, with its tag, after *apply*. Tests first in `crates/adapter-http/tests/it/phases.rs`: the tag, the length, and 304 are those of the changed page, also for `HEAD`, and `response.answering` tells what it told before. All other tests of `adapter-http` pass unchanged

**Checkpoint**: All tests pass; a site answers as before.

---

## Phase 3: User Story 1 - A plugin adds something to the site's pages (Priority: P1) 🎯 MVP

**Goal**: Headers and insertions of granted plugins are on the pages of the active theme.

**Independent Test**: A plugin proposes an entry for the head and a notice for the end of the page. Every page of the theme has both, once, in place, and is otherwise the same.

### Tests for User Story 1

- [X] T014 [P] [US1] Write `crates/application/tests/it/proposal_apply.rs` for `proposals::apply`: each place, conditions by kind and path, order at one place, each header by how it joins (contracts/http.md), the theme's headers, `no-place`, `too-large` in order, and two properties: without its insertions the page is the same byte for byte, and the same input gives the same result
- [X] T015 [P] [US1] Write `crates/application/tests/it/proposal_events.rs` for the event bus with fakes: proposals of all three events are collected with plugin and event, a handler that fails loses all of its own, limits for each handler, no proposal reaches another request, and nothing is prepared when no plugin may propose
- [X] T016 [P] [US1] Write `crates/application/tests/proposal_telemetry.rs`: the metrics, the span, and the warnings of contracts/library-api.md, *Telemetry*, and that no value is in them
- [X] T017 [P] [US1] Write `crates/whisper/tests/it/proposals_serve.rs`, with its plugins in `crates/testkit/src/packages/`: scenarios 1 to 5 of US1 on a whole server, and media, assets, redirects of the site, health, and built-in pages without any change (FR-016)

### Implementation for User Story 1

- [X] T018 [US1] Implement `crates/application/src/proposals/{collect,judge,apply}.rs` (T014, T015): `data-model.md`, *From proposal to decision*
- [X] T019 [US1] Let `EventBus` run handlers with surroundings that check, clean, and collect (research R2) in `crates/application/src/extensions/{events,invoke}.rs`, and add the telemetry to `crates/application/src/telemetry/catalogue.rs` (T015, T016)
- [X] T020 [US1] Compose both adapters and `Proposing` in `crates/whisper/src/serve.rs` (T017)

**Checkpoint**: Plugins add to pages. Scripts are refused, as no grant can name them yet.

---

## Phase 4: User Story 2 - A bad plugin cannot harm the site or its visitors (Priority: P1)

**Goal**: Whatever a plugin proposes, pages are whole and have only what is permitted. Scripts come only from granted addresses.

**Independent Test**: A hostile plugin proposes everything that is forbidden, and every page stays whole.

### Tests for User Story 2

- [X] T021 [P] [US2] Write `crates/testkit/src/random_proposals.rs` and `crates/adapter-markup/tests/it/random_proposals.rs`: random proposals from a fixed seed, made of hostile parts and of valid ones, applied to pages that the tree of T009 then reads (SC-003). It has a small number of them in ordinary runs, and a million in `crates/adapter-markup/tests/it/proposals_timing.rs`
- [X] T022 [P] [US2] Extend `crates/application/tests/it/{policy_grants,policy_validate,extension_manifest,extension_review}.rs` for contracts/configuration.md, *Grants* and *Manifest*: `scripts` and `from` with each problem at its place, the text of both capabilities (FR-032), and the lines that grant them
- [X] T023 [P] [US2] Write `crates/whisper/tests/it/proposals_hostile.rs`: scenarios 1 to 7 of US2 on a whole server, a handler that runs out of time after proposing, and calls in every other phase
- [X] T024 [P] [US2] Write `crates/whisper/tests/it/proposals_hidden.rs` for SC-005: every kind of proposal at the address of each hidden item, compared byte for byte with the same site without the item

### Implementation for User Story 2

- [X] T025 [US2] Read `scripts` of grants and `from` of manifests in `crates/application/src/policy/{schema,validate,load}.rs`, `crates/application/src/extensions/{manifest,review}.rs`, and `crates/adapter-config/src/render.rs`, and update `docs/schemas/extension-report.schema.json` (T022): `data-model.md` `ScriptSources` (its addresses)
- [X] T026 [US2] Pass T021, T023, and T024 completely, the million of T021 in a release build included. Each fault found is fixed in the module that holds the rule, and gets a test of its own there

**Checkpoint**: Proposals are safe to serve.

---

## Phase 5: User Story 3 - The theme has the last word (Priority: P1)

**Goal**: A theme declares what it accepts, and reports show it.

**Independent Test**: A theme accepts insertions in the head only. A proposal for the end of the page is discarded.

- [X] T027 [P] [US3] Extend `crates/application/tests/it/{extension_manifest,theme_check}.rs` and `crates/domain/tests/it/extension_manifest.rs` for `[accepts]`: each key, unknown keys, a plugin with `accepts`, `to_toml`, a theme without it, and the notice `never-accepted` (contracts/configuration.md)
- [X] T028 [P] [US3] Write `crates/whisper/tests/it/proposals_theme.rs`: scenarios 1 to 6 of US3, each rule switched off alone, and a theme package made before this feature (FR-018)
- [X] T029 [US3] Read `[accepts]` in `crates/domain/src/extension/manifest.rs` and `crates/application/src/extensions/{manifest,check}.rs`, and hand it to `Proposing` in `crates/whisper/src/serve.rs`: `data-model.md` `Manifest` (its `accepts`) (T027, T028)
- [X] T030 [US3] Show what a theme accepts in `whisper extension validate` and `install`, and the notice in `whisper validate`: `crates/application/src/{extensions/review,themes/check}.rs`, `crates/whisper/src/validate.rs`, and `docs/schemas/extension-report.schema.json` (T027, T028)

**Checkpoint**: The three P1 stories are complete.

---

## Phase 6: User Story 4 - A plugin suggests another answer (Priority: P2)

**Goal**: Statuses and redirects, decided before the page is made.

**Independent Test**: A plugin suggests 410 for one address and a redirect for another; visitors get both, without the content.

- [X] T031 [P] [US4] Write `crates/application/tests/it/proposal_detour.rs`: the first accepted wins, no detour without an active theme, a redirect also in quarantine (FR-016), nothing at media, assets, and redirects of the site, and that the theme's request has `status` and nothing of the content
- [X] T032 [P] [US4] Write `crates/whisper/tests/it/proposals_detour.rs`: scenarios 1 to 4 of US4, each status of the list, both redirects with their caching (contracts/http.md), a theme whose handler sets another status, a theme that fails, and `HEAD`
- [X] T033 [US4] Decide the detour in `crates/application/src/proposals/judge.rs`, and give it from `RequestPhases::propose` in `crates/application/src/extensions/events.rs` (T031)
- [X] T034 [US4] Follow it in `crates/application/src/{serving,themes}/answer.rs` and `crates/adapter-http/src/respond.rs`, with `data-model.md` `RouteRequest` (its `status`) in `crates/domain/src/theme/request.rs` (T031, T032)

---

## Phase 7: User Story 5 - The administrator sets the order of plugins (Priority: P2)

**Goal**: `site.plugin_order` decides.

**Independent Test**: `acme/a` wins over `beta/b` until the site configuration names `beta/b` first.

- [X] T035 [P] [US5] Extend `crates/domain/tests/it/{extension_events,configuration}.rs`, `crates/application/tests/it/{theme_config,configuration}.rs`, and `crates/adapter-config/tests/it/fingerprint_properties.rs`: the order for every event but not for `start`, each problem of contracts/configuration.md at its place, and another order gives another fingerprint
- [X] T036 [P] [US5] Write `crates/whisper/tests/it/proposals_order.rs`: scenarios 1 to 3 of US5, a conflict between events (research R11), and the order that `whisper serve` lists
- [X] T037 [US5] Implement `data-model.md` `SiteConfiguration` (its `plugin_order`) and `Subscriptions::new` in `crates/domain/src/{configuration/site,configuration/fingerprint,extension/events}.rs`, and `crates/application/src/configuration/{schema,validate}.rs` (T035)
- [X] T038 [US5] Give the order to the bus, and list the order and the plugins that may propose or add scripts (FR-029), in `crates/whisper/src/serve.rs`, `crates/application/src/{extensions/events,proposals/judge}.rs`, and `docs/schemas/serve.schema.json` (T036)

---

## Phase 8: User Story 6 - See what plugins do, and try them without effect (Priority: P2)

**Goal**: Trace headers and the dry run.

**Independent Test**: In development mode the headers name each proposal and its decision; in a dry run they are the same, and the page is as without plugins.

- [X] T039 [P] [US6] Write `crates/application/tests/it/proposal_trace.rs` for `data-model.md` `RequestTrace` and the three headers of contracts/http.md: each decision and refusal, 4,096 bytes and `+N more`, no values or queries (FR-024), and step 5 of *From proposal to decision*
- [X] T040 [P] [US6] Write `crates/whisper/tests/it/proposals_development.rs`: scenarios 1 to 4 of US6, 304 and detours, `--dry-run` alone, each serving way that is refused, and SC-006 with 5 plugins
- [X] T041 [US6] Implement `crates/application/src/proposals/trace.rs`, and record handlers and decisions in `crates/application/src/extensions/events.rs` only in development mode (T039)
- [X] T042 [US6] Send the headers in `crates/adapter-http/src/respond.rs`, and add both options with `development_exposed` in `crates/whisper/src/{cli,serve}.rs`, `crates/application/src/serving/start.rs`, and `docs/schemas/serve.schema.json` (T040)

---

## Phase 9: User Story 7 - Write and test such a plugin with the SDK (Priority: P2)

**Goal**: Every kind in Rust and AssemblyScript, detected by the build and expected by test files.

**Independent Test**: By the documentation, write a plugin that adds a header and a notice, test it, and see it on a local site.

### Tests for User Story 7

- [X] T043 [P] [US7] Write `crates/sdk/tests/it/proposal.rs`, and doctests with `compile_fail`, for contracts/sdk.md: each kind as the JSON of contracts/host-interface.md, each result, the `Recorder`, a `Host` that does not have the new functions, and `Request::status`
- [X] T044 [P] [US7] Extend `crates/domain/tests/it/{extension_project,extension_trial}.rs`, `crates/adapter-config/tests/it/test_file.rs`, `crates/application/tests/it/{extension_build,extension_trial,theme_trial}.rs`, and `crates/sdk-test/tests/it/run.rs` for contracts/test-file.md and contracts/sdk.md, *Build*
- [X] T045 [P] [US7] Write a plugin with every kind, once in each language, in `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/proposals/`, and `crates/whisper/tests/it/proposals_sdk.rs`: both give the same manifest, results, pages, and headers (SC-008), equal to bytes written in the test (SC-004)

### Implementation for User Story 7

- [X] T046 [US7] Implement `crates/sdk/src/proposal.rs`, and extend `crates/sdk/src/{host,recorder,wasm,section,lib}.rs` and the theme's request. The two imports are the only `unsafe`, each with its `SAFETY` comment (T043)
- [X] T047 [US7] Implement `sdk/assemblyscript/assembly/propose.ts`, and extend `host.ts`, `index.ts`, and the theme's request (T045)
- [X] T048 [US7] Detect the capabilities, `from`, `accepts`, and `^0.3.2` in the build: `crates/domain/src/extension/project.rs`, `crates/application/src/extensions/build.rs`, and `crates/adapter-toolchain/src/{cargo,assemblyscript}.rs` (T044)
- [X] T049 [US7] Read and judge proposals in test files with the code that serves: `crates/domain/src/extension/trial.rs`, `crates/application/src/extensions/trial.rs`, `crates/adapter-config/src/test_file.rs`, `crates/sdk-test/src/`, and `docs/schemas/extension-test.schema.json` (T044)
- [X] T050 [US7] Extend `source-rules` in `crates/xtask/src/source_rules.rs` to the new exports of the AssemblyScript SDK, test first in `crates/xtask/tests/it/`

---

## Phase 10: Verification & Cross-Cutting Concerns

- [X] T051 Write `crates/whisper/tests/it/proposals_timing.rs` for SC-001 and SC-002, and pass it and T021's in a release build. SC-001 is measured against the same site with plugins that only watch, and by the existing request benchmark against `main`
- [X] T052 [P] Add the benchmarks `proposals/none`, `proposals/apply`, and `proposals/snippet` in `crates/whisper/tests/benchmarks/proposals.rs`, with allowances from measured numbers. The existing request benchmarks do not get slower
- [X] T053 [P] Write the proposals chapter of `docs/guide/extensions.md`, and update `docs/guide/{themes,configuration,policy,usage}.md` for FR-031 and FR-032: every kind, status, header, directive, place, condition, limit, refusal, and decision; content policies and long caching; and that a plugin's status is no safe way to withdraw content. Examples and tables are checked in `crates/whisper/tests/it/proposals_docs.rs`
- [X] T054 [P] Update `docs/changelog.md` and the list of metrics where the documentation has it
- [X] T055 [P] Update arc42 as plan row 22 says: `docs/arc42/` 05, 06, 08 to 12, with AD-097 to AD-101, S-18, P-22, D-10, and R-31, TD-47 closed and TD-51 extended, `docs/flows/WhisperCMS-Flow-Server-Delivery.puml`, and `docs/arc42/workspace.dsl`; then `cargo make generate-diagrams` and `cargo make check-diagrams`
- [X] T056 Remove code that no contract reaches (XVII.2), and reach 100 % coverage on this platform
- [X] T057 Follow quickstart.md by hand in both languages, look at a page in a browser, and time an author's way from nothing for SC-007
- [X] T058 Run the fast local check of `docs/contributing/engineering-standards.md` from a clean coverage state, and the timing tests of T009, T021, and T051 by name

---

## Dependencies & Execution Order

- **Setup** (T001) → **Foundational** (T002 to T013) → every story.
- In the foundation: T002 → T004; T003 → T005; T006 after T004; T007 after T005; T008 after T005; T008 → T009, and then T010; T011 after T007 and T008; T012 after T011; T013 after T011.
- **US1** first, as every story needs proposals on pages. **US2** and **US3** need US1. **US4** needs US3's rules (T029). **US5** needs US1. **US6** needs US4 and US5, as it shows their decisions. **US7** needs US2 (scripts), US3 (`accepts`), and US4.
- **Verification** comes last. Within a story: tests, `domain`, `application`, adapters, `whisper`.

## Parallel Examples

- **Foundation**: T002 and T003 together; then T007 beside T008 and T009.
- **US1**: T014 to T017. **US2**: T021 to T024. **US3**: T027 and T028. **US4**: T031 and T032. **US5**: T035 and T036. **US6**: T039 and T040. **US7**: T043 to T045, then T046 beside T047.
- **Verification**: T052 to T055.

## Implementation Strategy

1. **MVP**: Phases 1 to 3. Plugins add headers and HTML to pages.
2. **Safe to serve**: Phases 4 and 5. Nothing before them may be released, as plugins are untrusted code.
3. **Complete**: Phases 6 to 8, then the SDKs in 9.
4. At every checkpoint the whole suite passes. The feature is one pull request.

## Coverage of the Specification

| Requirement | Tasks |
|---|---|
| FR-001 | T002, T007, T011, T012 |
| FR-002 | T007, T011, T023 |
| FR-003 | T002, T011, T016, T019 |
| FR-004 | T004, T014, T015 |
| FR-005 | T015, T019, T023 |
| FR-006 | T011, T015 |
| FR-007 | T031, T032, T034, T024 |
| FR-008 | T002, T004, T032 |
| FR-009 | T002, T004, T014 |
| FR-010 | T003, T008, T009, T014 |
| FR-011 | T003, T005, T008, T009, T021 |
| FR-012 | T003, T005, T022, T023, T025 |
| FR-013 | T006, T027, T028, T029 |
| FR-014 | T013, T014, T018 |
| FR-015 | T014, T018, T032, T036 |
| FR-016 | T017, T031, T032 |
| FR-017 | T013 |
| FR-018 | T028 |
| FR-019 | T035, T036, T037 |
| FR-020 | T035, T037 |
| FR-021 | T039, T040, T041, T042 |
| FR-022 | T039, T040, T041 |
| FR-023 | T040, T042 |
| FR-024 | T039 |
| FR-025 | T009, T010, T012, T051 |
| FR-026 | T015, T023 |
| FR-027 | T043, T046, T047, T048 |
| FR-028 | T044, T049 |
| FR-029 | T022, T036, T038 |
| FR-030 | T016, T019 |
| FR-031 | T053 |
| FR-032 | T022, T025, T053 |
| FR-033 | T027, T028, T030 |
| FR-034 | T002, T004, T014 |
| FR-035 | T002, T004, T014 |
| SC-001 | T051, T052 |
| SC-002 | T010, T051 |
| SC-003 | T021 |
| SC-004 | T045 |
| SC-005 | T024 |
| SC-006 | T040 |
| SC-007 | T057 |
| SC-008 | T045, T050 |
