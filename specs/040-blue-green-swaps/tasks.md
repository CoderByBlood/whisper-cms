---

description: "Tasks for feature 040: Blue-green configuration swaps"
---

# Tasks: Blue-Green Configuration Swaps

**Input**: Design documents from `/specs/040-blue-green-swaps/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story. P1: US1 to US4; P2: US5; P3: US6. Nothing is released before all P1 stories are done, as only they together make a swap safe.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **Waiting in tests**: a test waits for the line, the metric, or the answer that says so, never for a fixed time. The time between looks, the pauses, the 10 minutes of an old instance, and the 30 minutes of a swap are values that a test gives.
- **Ended servers**: each test ends its last server with `Serving::stop()`. What runs only in a server that is killed also has a contract test without one.
- **CI**: no job is added, no time limit raised, and nextest's configuration stays as it is. Tests share servers between cases where a case does not need its own.
- **Coverage**: 100 % on every platform on its own. The deviation of plan.md, *Complexity Tracking*, is the only one.
- **Citing rules**: as `data-model.md` `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new dependency, `dyn`, or `unsafe`.** An index of an older schema is made anew; no code reads it.
- **Never on a request**: no code that answers a request makes an instance, or waits for a thread that does.

---

## Phase 1: Setup

- [X] T001 Serve only the commit that was verified: `crates/application/src/live/look.rs`, with tests in `crates/application/tests/it/{live_look,serving_start}.rs` and `move_before` in `crates/testkit/src/fakes/repository.rs` (R14)
- [X] T002 Measure on `41b5d17d`, in a release build: the benchmarks of serving in `crates/whisper/tests/benchmarks/`, `crates/whisper/tests/it/{serve_timing,live_timing}.rs`, and the memory of an idle server, as the base for T021 and T066. Record the figures in `specs/040-blue-green-swaps/progress.md`
- [X] T003 Try in a temporary folder what the plan has not tried: removing an index folder on Windows while a reader has it open, by a test that CI runs in `crates/adapter-index/tests/it/files.rs`; memory after an instance is dropped, on macOS and on Linux. Record the results in `specs/040-blue-green-swaps/research.md`
- [X] T004 Divide `crates/whisper/src/serve.rs` without a change of behavior: the command stays, making an instance goes to `crates/whisper/src/make.rs`, the texts go to `crates/whisper/src/announce.rs`; all present tests of `whisper` pass unchanged (R12)
- [X] T005 [P] Find what fills the caches of the guardrails jobs, and make it smaller by changes of `Cargo.toml` or `crates/xtask/`; ask the user before anything in `.github/` changes (R14)

---

## Phase 2: Foundational

**Purpose**: Two instances can exist side by side: each with its index, and each request with one of them.

### Tests

- [X] T006 [P] Write `crates/adapter-index/tests/it/folders.rs`: `present`, `beside` empty and with a copy, `take`, `tidy` beside readers and other processes, `present` that is missing, damaged, or names nothing, files of the former layout, an end between any two steps; on each platform (R3)
- [X] T007 [P] Run the present suites of `IndexStore`, `IndexUpdate`, and `SitemapStore` in a folder of `SiteIndexes`, also one that began as a copy, in `crates/adapter-index/tests/it/conformance.rs`
- [X] T008 [P] Extend `crates/application/tests/it/serving_start.rs` and `crates/application/tests/it/index_update.rs`: which changes of configuration use an index on, for each setting of R4, and that the result equals a rebuild; an author who is removed makes their items invalid (R4, TD-37)
- [X] T009 [P] Write `crates/adapter-http/tests/it/instances.rs` with a fake `Instances` in the same file, as `testkit` may not depend on an adapter: a request in each phase at the exchange, new and kept connections, HTTP/1.1 and HTTP/2, plain and encrypted; each answer, header, rule, and endpoint is of one instance (R2)
- [X] T010 [P] Cover in `crates/adapter-http/tests/it/instances.rs`: a used-up allowance over an exchange, with the same and with another limit; host names and rules of the new instance

### Implementation

- [X] T011 Write `SiteIndexes` in `crates/adapter-index/src/folders.rs`, with `data-model.md`, *Index folder* (T006, T007)
- [X] T012 Use `SiteIndexes` in `crates/whisper/src/{serve,make,tell,rebuild_index,content_list}.rs` (T011)
- [X] T013 Record `IndexBuild::authors` in `crates/application/src/index/{ports,codec,rebuild,update}.rs`, raise the schema to 18, and compare settings instead of files in `crates/application/src/visibility/list.rs` and `crates/application/src/serving/start.rs` (T008)
- [X] T014 Take `trusted_proxies` out of `IngressRules` and the host names in, in `crates/adapter-http/src/ingress.rs` and `crates/adapter-http/src/ingress/visitors.rs` (T010)
- [X] T015 Write `Instance` and `Instances` in `crates/adapter-http/src/instance.rs`, and take the instance once for each request in `crates/adapter-http/src/{server,respond,endpoint,notice,connection,stream,tls}.rs` (T009, T014)
- [X] T016 Serve through one `Instance` in `crates/whisper/src/{serve,make}.rs`; all present tests pass (T015)

**Checkpoint**: The server works as before, with one instance.

---

## Phase 3: User Story 1 - A change of configuration comes into force by itself (P1)

**Goal**: A commit with another configuration is served without a restart.

**Independent Test**: `cargo nextest run -p whisper -E 'test(swap)'`

### Tests

- [X] T017 [P] [US1] Change `crates/application/tests/it/live_look.rs`: a look gives the changed parts of a configuration instead of letting it wait; content alone gives none; a change taken back is content
- [X] T018 [P] [US1] Write `crates/whisper/tests/it/swap.rs`, in place of `live_configuration.rs`: each part of the configuration, with content in the same commit; several commits in one swap; a plugin and a theme installed, updated, and removed; another base address, permalinks, and redirects; another branch for the environment; each time the same answers and fingerprint as a server started on the commit (FR-001, FR-003 to FR-006, FR-008)
- [X] T019 [P] [US1] Write `crates/whisper/tests/it/swap_plugins.rs`: `system.started` before the first visitor, `system.stopping` after the last request, `content.changed` once and to the new plugin, a secret stored since the start, settings of the machine as they were (FR-016 to FR-018, R11)
- [X] T020 [P] [US1] Write `crates/whisper/tests/it/random_swaps_timing.rs` for SC-001, and add its few short sequences to `crates/whisper/tests/it/swap.rs`
- [X] T021 [P] [US1] Write `crates/whisper/tests/it/swap_timing.rs` for SC-003, SC-004, and SC-008; and measure once by hand how long a swap with 100,000 items takes, against the limit of FR-009

### Implementation

- [X] T022 [US1] Give the changed parts in `crates/application/src/live/look.rs` (T017)
- [X] T023 [US1] Write `serving::start_at` in `crates/application/src/serving/start.rs`, which `start` uses (contracts/library-api.md)
- [X] T024 [US1] Make a second instance (`data-model.md`, *Instance*, its states) beside the present one in `crates/whisper/src/make.rs`, in the order of R5, with `CommitFiles::at` of `crates/adapter-git/src/files.rs`, which leaves the media folder alone
- [X] T025 [US1] Exchange the instance and let the old one end, in `crates/whisper/src/{swap,follow}.rs`, with `data-model.md` `Swap.from`, `data-model.md` `Swap.to`, `data-model.md` `Swap.changed`, `data-model.md` `Swap.step`, and `data-model.md` `Swap.outcome`; threads of an instance can end, in `crates/whisper/src/{sitemap,outbound}.rs` (R5, R7, R8)
- [X] T026 [US1] Let the threads of the server use the present instance, in `crates/whisper/src/{tell,certificate,fetch}.rs`; the teller compares over a swap (R11)

**Checkpoint**: A changed title is served without a restart.

---

## Phase 4: User Story 2 - Visitors do not notice the swap (P1)

**Independent Test**: `cargo nextest run -p adapter-http -E 'test(instance)'`, and SC-002 in the release build

### Tests

- [X] T027 [P] [US2] Extend `crates/adapter-http/tests/it/instances.rs`: `finished` with no, one, and many requests, and with its time over; a slow download, an endpoint, and a sitemap that is being written over the exchange; what is told of a download after its instance ended (FR-014, R7)
- [X] T028 [P] [US2] Write `crates/whisper/tests/it/swap_visitors.rs`: kept connections, a download, a form at an endpoint, a style sheet of the old theme, the health address, and the process over a swap; three swaps while an old request goes on (FR-012 to FR-015)
- [X] T029 [P] [US2] Extend `crates/whisper/tests/it/swap_timing.rs` for SC-002: 100 swaps, 50 visitors, plain and encrypted
- [X] T030 [P] [US2] Write `crates/whisper/tests/it/swap_https.rs`: another host with and without a fitting certificate, own and automatic; the certificate stays in use; behind a proxy (R10)

### Implementation

- [X] T031 [US2] Write `Instance::finished` in `crates/adapter-http/src/instance.rs`, and let `crates/adapter-http/src/stream.rs` hold only the file after its instance ended (T027)
- [X] T032 [US2] Limit the time and the number of old instances, and give back memory and folder, in `crates/whisper/src/swap.rs` (T028)
- [X] T033 [US2] Check the names of the certificate in use before a swap, in `crates/application/src/certificates/` and `crates/whisper/src/{make,certificate}.rs` (T030)

---

## Phase 5: User Story 3 - A change that does not work changes nothing (P1)

**Independent Test**: `cargo nextest run -p whisper -E 'test(swap_failures) or test(swap_restart)'`

### Tests

- [X] T034 [P] [US3] Write `crates/application/tests/it/live_swaps.rs`: `Swaps` as a table and as properties; `StartError::passing` for each error (FR-020, R9)
- [X] T035 [P] [US3] Write `crates/application/tests/it/serving_sample.rs`: which samples a site has, with hidden, scheduled, and missing items; new against old for each kind; built-in pages; that no plugin is called and nothing counted (FR-007, FR-026, R6); `dropped` (FR-028)
- [X] T036 [P] [US3] Write the suite `crates/testkit/src/conformance/served_store.rs` and the fake in `crates/testkit/src/fakes/`, and run it in `crates/testkit/tests/it/` and `crates/adapter-ops/tests/it/conformance.rs`; a damaged file, a newer schema, a full disk, and restoring a copy in `crates/adapter-ops/tests/it/file.rs`
- [X] T037 [P] [US3] Write in `crates/application/tests/it/serving_start.rs`: `may_return` for each case of R13, among them another environment, a rewritten history, a commit before the trusted one, and one that is not there
- [X] T038 [P] [US3] Write `crates/whisper/tests/it/swap_failures.rs`: one commit for each step of `data-model.md` `Swap.step` that can fail; every answer and the fingerprint stay; later content waits; a repaired commit is applied; a passing failure is tried again; the time limit; a panic (FR-009, FR-010, FR-019, SC-005, SC-011)
- [X] T039 [P] [US3] Write `crates/whisper/tests/it/swap_restart.rs`: each failure, then a new start: the same answers as before; what is said; then a repaired commit; a first start on a broken commit; no, a damaged, and a foreign note; a newest commit with a broken page that the noted one can or cannot show (FR-027, SC-012)

### Implementation

- [X] T040 [US3] Write `Swaps` and `Failure` (`data-model.md` `Failure.step`, `data-model.md` `Failure.reason`, `data-model.md` `Failure.passing`) in `crates/application/src/live/swaps.rs`, sharing the pauses of `crates/application/src/live/follow.rs`, and `StartError::passing` in `crates/application/src/serving/start.rs` (T034)
- [X] T041 [US3] Write `samples`, `try_pages`, and `dropped`, with `data-model.md` `Sample.kind` and `data-model.md` `Sample.address`, in `crates/application/src/serving/sample.rs` (T035)
- [X] T042 [US3] Write `Served` (`data-model.md` `Served.environment`, `data-model.md` `Served.commit`), `ServedStore`, and `may_return` in `crates/application/src/serving/served.rs` (T036, T037)
- [X] T043 [US3] Write `ServedFile` in `crates/adapter-ops/src/served.rs`, with what both notes share in `crates/adapter-ops/src/note.rs` (T036)
- [X] T044 [US3] Try the sample pages and the extensions, watch the time, catch a panic, and drop what failed with its folder, in `crates/whisper/src/{make,swap}.rs` (T038)
- [X] T045 [US3] Replace `Why::Configuration` by `Why::Swap` in `crates/application/src/live/{look,report}.rs`, and try again as `Swaps` says in `crates/whisper/src/follow.rs` (T034, T038)
- [X] T046 [US3] Note what is served, and choose at a start what to serve, in `crates/whisper/src/{serve,swap,follow}.rs` (T039)

---

## Phase 6: User Story 4 - An unauthorized change of configuration never takes effect (P1)

**Independent Test**: `cargo nextest run -p whisper -E 'test(swap_signers)'`

- [X] T047 [P] [US4] Write `crates/whisper/tests/it/swap_signers.rs`: for each part of the configuration a commit that is unsigned, by a stranger, and by somebody without the right; one that widens its signer's rights and uses them; a new policy decides about the commits after it only; a branch that is moved while a swap is made (FR-002, SC-006)
- [X] T048 [US4] Hand the policy of the present instance to the next look in `crates/whisper/src/follow.rs`; an instance is made only of the commit that the look verified (T047)

---

## Phase 7: User Story 5 - An operator sees what was applied and what was not (P2)

**Independent Test**: `cargo nextest run -p whisper -E 'test(swap_reports) or test(swap_docs)'`

### Tests

- [X] T049 [P] [US5] Write `crates/whisper/tests/it/swap_reports.rs`: each line, field, span, and metric of contracts/operations.md for each outcome; once, and again after a day; no secret and no text of the site; the output of a start that serves an earlier commit, as text and as JSON (FR-023, FR-024)
- [X] T050 [P] [US5] Extend `crates/application/tests/it/live_reports.rs` and the tests of the catalogue of metrics for the new names and labels
- [X] T051 [P] [US5] Write `crates/whisper/tests/it/swap_docs.rs`: each message of contracts/operations.md is in the guide, and the guide's examples work (FR-025)

### Implementation

- [X] T052 [US5] Add the metrics and the span in `crates/application/src/telemetry/catalogue.rs`, and record them in `crates/whisper/src/swap.rs` (T049, T050)
- [X] T053 [US5] Say the texts of a start in the log during a swap, from `crates/whisper/src/announce.rs` (T049)
- [X] T054 [US5] Write the guides `docs/guide/{live-content,configuration,extensions,https,secrets,usage}.md`: what comes into force by itself, each failure and its cure, taking back, memory and disk space, two instances of a plugin, starting on an earlier commit, and what a script must not conclude (R13) (T051)

---

## Phase 8: User Story 6 - Stopping during a swap (P3)

**Independent Test**: `cargo nextest run -p whisper -E 'test(swap_interrupt)'`

- [X] T055 [P] [US6] Write `crates/whisper/tests/it/swap_interrupt.rs`: a stop during each step of `data-model.md` `Swap.step` ends in time; a server killed at 100 points starts, serves the newest commit, and leaves no folder behind; few points in the normal run, all in the `timing` run (FR-022, SC-007)
- [X] T056 [US6] End a swap under way at a stop, in `crates/whisper/src/{serve,swap,follow}.rs`, and tidy at a start (T055)

---

## Phase 9: Polish

- [X] T057 [P] Extend the gate of XI: `crates/whisper/tests/it/swap.rs` proves that a change of configuration never reaches a running instance, and `docs/contributing/engineering-standards.md` names it
- [X] T058 [P] Update `docs/arc42/`: 04, 05, 06, 07, 08, 09 (AD-167 to AD-173, and the aside in AD-160), 10, 11 (R-19, R-52, R-53, TD-37, TD-63, TD-72), 12, and `workspace.dsl`; generate the diagrams
- [X] T059 [P] Update `docs/changelog.md`, and the specs of features 18 and 39 where this feature changes them, marked "(changed by feature 40)"
- [X] T060 Remove code that no contract reaches; read `docs/contributing/engineering-standards.md` against the whole change
- [X] T061 Cover every line on macOS, and on Linux and Windows by their own tests: `cargo llvm-cov` as in `cargo xtask check`
- [X] T062 Check the build for Windows with Clippy from this machine, and the mobile builds of `application` and `adapter-index`
- [X] T063 Run the quickstart, steps 1 to 5 and 7, and record the results in `specs/040-blue-green-swaps/progress.md`
- [X] T064 Let the user decide about SC-010, which needs a person: quickstart step 8
- [X] T065 Run `cargo xtask check --except timing benchmarks` from a clean coverage state, and the timing tests of this feature by name in a release build
- [X] T066 Compare the benchmarks of serving and the idle memory with T002 (SC-009)

---

## Dependencies

- Phase 1 → phase 2 → US1 → US2, US3, US4 → US5 → US6 → polish. T005 depends on nothing.
- US2, US3, and US4 rest on US1 and not on each other; T046 needs T041 to T043.
- US5 names the failures of US3. US6 stops at the steps of US1 and US3.

## Coverage of the Spec

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T017, T018 | T022, T025 |
| FR-002 | T047 | T001, T048 |
| FR-003 | T018 | T025 |
| FR-004 | T017, T018 | T022 |
| FR-005 | T018, T057 | T016 |
| FR-006 | T018 | T023, T024 |
| FR-007 | T035, T038 | T041, T044 |
| FR-008 | T018, T020 | T023, T026 |
| FR-009 | T021, T038 | T025, T044 |
| FR-010 | T006, T030, T038 | T011, T024, T033 |
| FR-011 | T008 | T013 |
| FR-012 | T009, T028, T029 | T015, T031 |
| FR-013 | T009, T028 | T015 |
| FR-014 | T027, T028 | T031, T032 |
| FR-015 | T028 | T025 |
| FR-016 | T019 | T026 |
| FR-017 | T019 | T025 |
| FR-018 | T019 | T024, T054 |
| FR-019 | T038 | T044, T045 |
| FR-020 | T034, T038 | T040, T045 |
| FR-021 | T038 | T025 |
| FR-022 | T006, T055 | T011, T056 |
| FR-023 | T049 | T053 |
| FR-024 | T049, T050 | T052 |
| FR-025 | T051 | T054 |
| FR-026 | T035 | T041 |
| FR-027 | T036, T037, T039 | T042, T043, T046 |
| FR-028 | T035, T038 | T041, T044 |
| SC-001 | T020 | T025 |
| SC-002 | T029 | T031 |
| SC-003, SC-004 | T021 | T013, T024 |
| SC-005, SC-011 | T038 | T044 |
| SC-006 | T047 | T048 |
| SC-007 | T055 | T056 |
| SC-008 | T021 | T032 |
| SC-009 | T066 | T015 |
| SC-010 | T064, by hand | T054 |
| SC-012 | T039 | T046 |

## Parallel Examples

- Foundation: T006 to T010. US1: T017 to T021. US2: T027 to T030. US3: T034 to T039. Polish: T057 to T059.

## Implementation Strategy

1. **First**: phases 1 and 2 change no behavior, and every present test must pass after them.
2. **MVP**: US1 to US4 together. Nothing less is safe to run.
3. Speed and memory are measured at T021, before more is built on it.
4. Everything goes into one pull request, with the fix of T001.
