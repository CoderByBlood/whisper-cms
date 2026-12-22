---

description: "Tasks for feature 018: Server runtime"
---

# Tasks: Server Runtime

**Input**: Design documents from `/specs/018-server-runtime/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US6 in spec.md): US1, US2, and US3 (P1), US4,
US5, and US6 (P2). The ports with their fakes and suites, reading at a commit, the index digest, and the
request-path rules are foundational.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests;
  no `#[cfg(test)]` in `src/`. Tests that capture telemetry with `testkit::telemetry::capture` are
  in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry
  an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included. Tests of the program allow for
  `.exe`, `\`, and Windows line endings.
- **Ports of the machine:** tests listen on `127.0.0.1:0` and read the address reported; none uses a
  fixed port.
- **Coverage:** every platform reaches 100 % on its own; error paths have fixed tests, not only
  generated ones; run `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

- [X] T001 Create `crates/adapter-http/` and `crates/adapter-cache/` (`Cargo.toml`, `src/lib.rs`, `tests/it/main.rs`), with `tokio`, `hyper`, `hyper-util`, and `http-body-util` in the `[workspace.dependencies]` of `Cargo.toml` with the features of the plan's Dependency Register, used by `adapter-http` only; `cargo deny check` and `cargo xtask check --only dependency-graph` pass.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The types, the ports, reading a site at a commit, and the rules that keep models out

- [X] T002 [P] Write `crates/xtask/tests/it/request_path.rs` and the fixture `crates/xtask/tests/fixtures/request-path-reaches-model/`, with sources written in the tests (FR-025, research R13): each breach fails and names the way to the model, through `use`, a full path, a renamed import, a glob, and another module; the clean fixture passes; unknown keys and names that match nothing in `request-path.toml` are findings, except `adapter-models` and `application::models`, which need not exist yet.
- [X] T003 Implement T002 in `crates/xtask/src/request_path.rs` (new), `crates/xtask/src/{dependency_graph,source_rules}.rs`, `crates/xtask/request-path.toml` (new), and the category `model-client` in `crates/xtask/banned-core-crates.toml`; describe both rules in `docs/contributing/engineering-standards.md`.
- [X] T004 [P] Write `crates/domain/tests/it/media.rs` for `data-model.md` `MediaPath` and `MediaType` (every type of the table, capitals, no extension, two extensions, each type that can run script) and extend `crates/domain/tests/it/configuration.rs` for `ServerSettings` and `SiteDirectory::media_cache`, and `crates/domain/tests/it/addresses.rs` for `Address::is_servers`: that `HEALTH_ADDRESS` is the server's, that a base address there is refused, and that no slug, base, or author's name can lead there; a property test that no `MediaPath` leaves `media/` or has a segment that starts with `.`.
- [X] T005 Implement T004: `data-model.md` `MediaPath`, `MediaType`, and `HEALTH_ADDRESS` in `crates/domain/src/media.rs` (new) and `crates/domain/src/address/{site,target}.rs`; `ServerSettings.listen`, `ServerSettings.environment`, and `InstanceSettings.server` of `data-model.md` in `crates/domain/src/configuration/settings.rs`; the base address rule in `crates/domain/src/configuration/site.rs`; `data-model.md` `StateFingerprint` in `crates/domain/src/configuration/state.rs` (new), with its tests in `crates/domain/tests/it/configuration.rs` (each input changes it).
- [X] T006 [P] Extend `crates/application/tests/it/redirect_config.rs` for `reserved-address` of a declared redirect below `/_whisper/` at its line and column (FR-018); implement in `crates/application/src/configuration/redirects.rs`.
- [X] T007 [P] Extend `crates/application/tests/it/configuration.rs`, `crates/application/tests/it/configuration_docs.rs`, and `crates/adapter-config/tests/it/render.rs` for the `[server]` table of the local settings (contracts/whisper-cli.md), its refusals (a host name, no port, an invalid environment name), and the override order; implement in `crates/application/src/configuration/{schema,load}.rs` and `crates/adapter-config/src/render.rs`, and document it in `docs/guide/configuration.md` with what to consider before opening the address (FR-007).
- [X] T008 [P] Extend `crates/application/tests/it/load.rs` for `load_site_at`: the configuration of a commit though the working copy differs, a commit without `site.toml`, an invalid one with its position, and a link; implement in `crates/application/src/configuration/load.rs`.
- [X] T009 Extend `crates/application/tests/it/{index_rebuild,index_codec}.rs`, `crates/testkit/src/conformance/index_store.rs`, and `crates/whisper/tests/it/index_equivalence.rs` for `index_commit` (a commit that is not checked out, an altered working copy; `rebuild_index` unchanged) and `data-model.md` `IndexBuild.digest` (equal for equal content, different for any changed item, term, address, or redirect; kept by the store); implement in `crates/application/src/index/{rebuild,ports,codec}.rs`, `crates/adapter-index/src/`, and `crates/testkit/src/fakes/index_store.rs`, with `INDEX_SCHEMA_VERSION` 8.
- [X] T010 Limit the index's database to 8 MiB in memory (research R12) in `crates/adapter-index/src/store.rs`, in `open` and `rebuild`; the conformance suite and the index timing tests pass unchanged.
- [X] T011 Define `crates/application/src/serving.rs` and `crates/application/src/serving/ports.rs` (new): the ports `MediaFiles` and `RenderedItems`, the trait `Answers`, and `data-model.md` `MediaFile` (`MediaFile.blob`, `MediaFile.size`), `Validity` (`Validity.from`, `Validity.until`), `Kept` (`Kept.content`, `Kept.validity`), `Answer`, and `AnswerError`, with doctests; `Validity::holds` and joining two validities in `crates/application/tests/it/serving_rendered.rs` (new), with a property test against a list of moments.
- [X] T012 [P] Write the suite and fake of `MediaFiles` in `crates/testkit/src/{conformance,fakes}/media_files.rs` (new), with a broken fake for each rule of contracts/library-api.md in `crates/testkit/tests/it/media_conformance.rs` (new).
- [X] T013 [P] Write the suite and fake of `RenderedItems` in `crates/testkit/src/{conformance,fakes}/rendered_items.rs` (new): reuse inside the validity, made again outside it and when the clock goes backwards, once for simultaneous calls, errors not kept, a `make` that panics, the limit of memory; with a broken fake for each rule in `crates/testkit/tests/it/rendered_conformance.rs` (new).
- [X] T014 [P] Write the fake `FakeAnswers` in `crates/testkit/src/fakes/answers.rs` (new), which gives set answers and can fail, panic, and wait, with its test in `crates/testkit/tests/it/answers.rs` (new).

**Checkpoint**: the ports exist, the fakes pass their suites, and the build refuses a way to a model.

---

## Phase 3: User Story 1 — Start a site with one command (Priority: P1) 🎯 MVP

**Goal**: `whisper serve` verifies everything in a fixed order, then listens.

**Independent Test**: quickstart §1, with the health address as the answer.

- [X] T015 [P] [US1] Write `crates/application/tests/it/serving_start.rs` with fakes (FR-001 to FR-006, FR-009, research R4): the order of `data-model.md` `StartStep` as the observer sees it; a clone, a pull, no remote; a remote that is unreachable or refuses the credentials, with and without a repository; a refused commit and the last verified one served; an environment that is the only one, named, unknown, and ambiguous, and one whose branch is not checked out; each `StartError`; an index that is missing, stale, damaged, of another commit, and current; nothing read from the working copy after the environments.
- [X] T016 [US1] Implement T015 in `crates/application/src/serving/start.rs` (new), with `data-model.md` `Started`, `ServedState` (`ServedState.environment`, `ServedState.commit`, `ServedState.fingerprint`), `IndexUse`, `StartWarning`, `StartError`, and `StartStep`, until it passes.
- [X] T017 [P] [US1] Extend `crates/testkit/src/conformance/repository.rs` and `crates/adapter-git/tests/it/clone.rs` for an interrupted clone (research R4): a leftover `repository.cloning` is removed, the destination is missing or empty until the clone is complete, and a failure leaves nothing; implement in `crates/adapter-git/src/lib.rs`, also when the destination exists and is empty.
- [X] T018 [P] [US1] Write `crates/adapter-http/tests/it/health.rs` for `Server::{bind, address, stopper, run}` with `FakeAnswers`: the address with port 0, an address in use and one not of this machine named with the reason, the health address of contracts/http.md while serving without `Answers` being asked, and a stop through `Stopper`.
- [X] T019 [US1] Implement T018 in `crates/adapter-http/src/{lib,server,respond}.rs` (new), with `data-model.md` `Server`, `Stopper`, `Stopped.closed`, and `Limits`, whose values are those of research R10; stopping closes the listener and finishes open connections, and T038 adds the time allowed, the count, and the signals.
- [X] T020 [P] [US1] Write `crates/whisper/tests/it/serve.rs` (contracts/whisper-cli.md; SC-003, SC-009): the human and JSON output, checked against `docs/schemas/serve.schema.json` (new); options before variables before settings; a clone at the first start and `reused` at the second; warnings; one test for each way to fail and its status, each showing that nothing listens and that the message says what to do; a process killed during a clone and during indexing, then a normal start.
- [X] T021 [US1] Implement T020 in `crates/whisper/src/serve.rs` (new) and `crates/whisper/src/{cli,main,instance,repository,rebuild_index}.rs`, sharing the reports of `pull`, `integrity`, and `rebuild-index`; `ServedSite` in `crates/application/src/serving/answer.rs` (new) answers `NotFound` to everything until T025, and holds only the index and the site's rules: media files join it in T032 and T035, kept rendered items in T043.
- [X] T022 [US1] Write the test of SC-008 in `crates/whisper/tests/it/serve.rs`: a fixed site made with `git fast-import`, with posts, terms, a declared type, a history, and names that platforms write differently, whose expected fingerprint is a constant (research R5).

**Checkpoint**: a site starts with one command or says why not.

---

## Phase 4: User Story 2 — Visitors get a correct answer at every address (Priority: P1)

**Goal**: Each address is answered as `whisper address resolve` says, safely and within limits.

**Independent Test**: quickstart §2.

- [X] T023 [P] [US2] Write `crates/application/tests/it/serving_answer.rs` (FR-010 to FR-015, SC-004): every `data-model.md` `Answer` but `Media`; redirects of each reason with and without queries on both sides, a fragment, a base path, and another site; a hidden item equal to a missing one; a scheduled post before, at, and after its moment; a malformed address without the index being read; a damaged index; over generated sites, every address of the model `testkit::resolution` against `resolve_address`.
- [X] T024 [P] [US2] Write `crates/adapter-http/tests/it/addresses.rs` for each row of contracts/http.md that is not media or health: status, headers, body, and `HEAD`; `Host` and forwarding headers without effect; a path that starts with `//`; the full form of an address in a request; one reading of the clock for each request.
- [X] T025 [US2] Implement T023 in `crates/application/src/serving/answer.rs`, and T024 in `crates/adapter-http/src/{respond,pages}.rs`, until both pass.
- [X] T026 [P] [US2] Write `crates/adapter-http/tests/it/limits.rs` (FR-020, research R10) with small `Limits`: a head that is too large, one sent too slowly, an idle connection, a body that is sent and not read, a visitor who stops reading an answer, and more connections than allowed, while others are still answered.
- [X] T027 [P] [US2] Write `crates/adapter-http/tests/it/failures.rs` (FR-019) and `crates/adapter-http/tests/telemetry.rs` (FR-024, research R14): an error and a panic end one request, with a reference that the `error` event holds and no details; the span, event, and metrics of each outcome of research R14, a head that cannot be read included; no path, query, visitor's address, cookie, or header anywhere in them.
- [X] T028 [US2] Implement T026 and T027 in `crates/adapter-http/src/{server,respond,stream}.rs` and `crates/application/src/telemetry/catalogue.rs`, with the rows in `docs/contributing/observability.md`, until they pass; a lack of file handles pauses accepting, as research R10 says.
- [X] T029 [US2] Write `crates/whisper/tests/it/serve_addresses.rs`: a site with every kind of address over HTTP against `whisper address resolve` before the start, also with a base path; a post that becomes visible while the server runs; `whisper pull` and edits of the working copy during it without effect (FR-008); and on Linux, the process's open sockets are only its own (FR-026, research R13).

**Checkpoint**: every address has a truthful answer.

---

## Phase 5: User Story 3 — Media is delivered with the site (Priority: P1)

**Goal**: Files of `media/` at the served commit, with conditions and ranges.

**Independent Test**: quickstart §3.

- [X] T030 [P] [US3] Write `crates/adapter-git/tests/it/media.rs` (FR-016): the conformance suite for `CommitMedia`; an altered working copy; links, submodules, and folders; packed and changed files; a file of zero bytes; simultaneous first deliveries; a leftover or damaged file in the cache folder at the start; a folder that cannot be written; use from several threads.
- [X] T031 [US3] Implement T030 in `crates/adapter-git/src/media.rs` (new): written to a temporary name, then renamed, one blob at a time (research R7).
- [X] T032 [P] [US3] Extend `crates/application/tests/it/serving_answer.rs` for `Media`: a file before a page or redirect at the same address, a missing file that a declared redirect covers, names that start with `.`, encoded and composed names, and `/media/` itself; implement in `crates/application/src/serving/answer.rs`.
- [X] T033 [P] [US3] Write `crates/adapter-http/tests/it/media.rs` (FR-016) for each media row of contracts/http.md, `HEAD`, the policy of each type that can run script (FR-017), every form of `Range`, `If-Range`, and `If-None-Match`, and a property test that any range gives exactly those bytes of the file or the status of the contract.
- [X] T034 [US3] Implement T033 in `crates/adapter-http/src/{media,range,stream}.rs` (new), reading pieces of 64 KiB on blocking threads, until it passes.
- [X] T035 [US3] Wire `CommitMedia` in `crates/whisper/src/serve.rs` and extend `crates/whisper/tests/it/serve_addresses.rs`: the bytes of each kind of file against the commit, not changed, a part, an image of a rendered post at the address the content uses, and exit 73 when the cache folder cannot be written.

**Checkpoint**: media works, and all P1 stories are complete.

---

## Phase 6: User Story 4 — Know whether the server is healthy (Priority: P2)

**Goal**: The health address is truthful in every state.

**Independent Test**: quickstart §4.

- [X] T036 [US4] Extend `crates/adapter-http/tests/it/health.rs` for a finishing server: unhealthy on an open connection, refused on a new one, `HEAD`, other methods, the address with a `/` at its end; and that no answer names a path, version, commit, or setting. Extend `crates/whisper/tests/it/serve.rs`: refused while starting, and independent of the base path. Implement in `crates/adapter-http/src/{server,respond}.rs`.

---

## Phase 7: User Story 5 — Stop without cutting visitors off (Priority: P2)

**Goal**: Requests in progress finish, within 30 seconds.

**Independent Test**: quickstart §4.

- [X] T037 [P] [US5] Write `crates/adapter-http/tests/it/stopping.rs` (FR-023) with small `Limits`: a slow answer and a slow download finish; a new connection is refused; a request half received is answered; an idle connection closes; after the time, `data-model.md` `Stopped.closed` counts those ended; a second stop ends at once.
- [X] T038 [US5] Implement T037 in `crates/adapter-http/src/{server,signals}.rs`, with the signals of research R11 for each platform.
- [X] T039 [US5] Write `crates/whisper/tests/it/serve_stop.rs`: Ctrl+C through a pseudo-terminal on every platform, once and twice; on Unix `SIGTERM`; status 0 and the `stopped` line; a signal before `serving` ends the process; telemetry is flushed. Implement in `crates/whisper/src/serve.rs`.

---

## Phase 8: User Story 6 — Rendering once is enough (Priority: P2)

**Goal**: The operation themes will call, with reuse.

**Independent Test**: quickstart §5.

- [X] T040 [P] [US6] Write `crates/adapter-cache/tests/it/conformance.rs`: the suite for `MemoryItems`, the least recently used first out, a result over an eighth of the limit given and not kept, and a limit of 0.
- [X] T041 [US6] Implement T040 in `crates/adapter-cache/src/lib.rs`.
- [X] T042 [P] [US6] Extend `crates/application/tests/it/serving_rendered.rs` for `ServedSite::rendered` (FR-021, FR-022, SC-007): 1,000 asks and simultaneous asks make it once; a linked post that becomes visible, and the clock going back; a hidden item; a body over a limit; over generated sites and moments, every result equal to `Visitors::render`, and its validity exact at both ends; and `crates/application/tests/render_telemetry.rs` for `whisper.content.renders`.
- [X] T043 [US6] Implement T042 in `crates/application/src/serving/rendered.rs` (new) and `crates/application/src/visibility/render.rs`, keeping `Visitors::render`'s signature; wire `MemoryItems` with 32 MiB in `crates/whisper/src/serve.rs`.

---

## Phase 9: Polish & Verification

- [X] T044 Write `crates/whisper/tests/it/serve_timing.rs` (research R15): SC-001 and SC-005 with 1,000 posts and 300 commits, SC-002 with 10,000 posts and 50 visitors, pages and media, and SC-006 with 100 stops under load; record the measured values in research.md.
- [X] T045 [P] Add the benchmarks `serving/answer` and `serving/reuse` in `crates/whisper/tests/benchmarks/serving.rs` (new), named in `crates/whisper/tests/benchmarks/main.rs`, each at least 40 million instructions; compare `ingestion` with `main` and, where the digest adds over its tolerance, explain it in `benchmark-explanations.toml`.
- [X] T046 [P] Update `docs/guide/usage.md` (installing, running, `whisper serve`, behind a proxy, stopping, media), `docs/guide/configuration.md`, `docs/contributing/observability.md` (statuses, span, event, metrics), `docs/contributing/engineering-standards.md`, and `docs/changelog.md`, with the tests that check these documents.
- [X] T047 [P] Update `docs/arc42/` sections 05 to 12 as row 22 of the plan says, and `docs/flows/WhisperCMS-Flow-Server-{Startup,Delivery}.puml` and the component view; `cargo make generate-diagrams`, then `cargo make check-diagrams`.
- [X] T048 Go through `specs/018-server-runtime/quickstart.md` by hand with a release build, and correct what differs.
- [X] T049 Run the gates from a clean coverage state: `cargo llvm-cov clean --workspace && cargo xtask check` on macOS, the full gate in the Linux container, and clippy for Windows; fix what fails.

---

## Dependencies & Execution Order

- Setup → Foundational → US1 → US2 → US3 → US4 → US5 → US6 → Verification.
- In Foundational: T003 after T002; T005 after T004; T006 and T007 after T005; T012 to T014 after T011.
- US2 needs US1's `Server` and `ServedSite`. US3 needs US2's `answer` and `respond`. US4 and US5 need US1; US5
  needs US3 for slow downloads. US6 needs only Foundational and the `ServedSite` of US1.
- `ServedSite` gains its ports where they are first used, so `whisper` is never wired to a fake.
- Within a story, each test task comes before the task that implements it.

### Parallel Opportunities

- Foundational: T002 and T004; T006, T007, and T008 after T005; T012, T013, and T014.
- US1: T015, T017, T018, and T020. US2: T023, T024, T026, and T027. US3: T030, T032, and T033.
- US6 beside US4 and US5: T040 and T042. Verification: T045, T046, and T047. Timing tests and benchmarks run
  alone.

## Implementation Strategy

1. **MVP**: Setup, Foundational, and US1: a verified site that starts, listens, and reports its health.
2. US2 and US3 complete the P1 stories: every address and file is answered.
3. US4 to US6 add finishing, stopping, and reuse.
4. Nothing is released before Phase 9 passes.
