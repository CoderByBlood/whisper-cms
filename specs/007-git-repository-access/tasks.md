---

description: "Tasks for feature 007: Git repository access"
---

# Tasks: Git Repository Access

**Input**: Design documents from `/specs/007-git-repository-access/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US3 in spec.md), in priority order: US1 and
US2 (P1), US3 (P2). The domain repository values, the three ports, their fakes and conformance
suites, `GitError`, the telemetry entries, and the Git fixtures are foundational, because every
story uses them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US3)

## Path Conventions

- **Where tests live:** each crate's `tests/` directory or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option` and never
  use `unwrap`, `expect`, `panic!` or indexing.
- **Target `cfg`:** none in `domain` and `application`, tests included (`source-rules`). Test
  functions use `#[cfg]` only where a platform genuinely differs (file modes).
- **Coverage (feature 06 lessons):**
  - Each platform's own `cargo xtask check` requires 100 %, not only the merged run: every path in
    shared code must be reached by a test that runs on macOS, Windows, and Linux. Provoke failures
    in ways every platform shares (a NUL in a path, a directory where a file is expected).
  - A generic function is scored by its best-covered instantiation; error paths reachable only
    through one instantiation are written as combinators with no branch of their own.
  - Library errors that cannot be provoked are mapped through one function, not given arms.
- **Git fixtures:** built with `testkit::git::Fixture` (the `git` program, isolated configuration,
  fixed identity and dates), never with the user's Git settings.
- **`whisper` tests:** run the process with the existing `tests/support` sandbox.
- **Rustdoc:** every public item states its behavior, errors and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`; the rule lives there and is
  not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies, `deny.toml`, and guardrails

- [x] T001 Enable the `gix` features of research R1 in the root `Cargo.toml` (`blocking-network-client`, `blocking-http-transport-reqwest-rust-tls`, `index`, `fsck`, `credentials`), add `reqwest` 0.13 (`blocking`, `rustls`) to `[workspace.dependencies]` and to `crates/adapter-git/Cargo.toml`, add `tiny_http` 0.12, `rcgen` 0.14, and `rustls` 0.23 to `crates/testkit/Cargo.toml`, and give `adapter-git` the dev-dependencies `testkit`, `tempfile`, and `proptest` it needs.
- [x] T002 Add research R2's three reviewed `deny.toml` entries (the `webpki-root-certs` licence exception and the `hashbrown@0.14` and `windows-link@0.100` skips), each with its reason and removal condition, and the matching licence-exception sentence and `gix` features in `docs/contributing/engineering-standards.md`. Run `cargo xtask check --only deny`, `--only audit`, `--only dependency-graph`, and `--only mobile` until they pass.
- [x] T003 [P] Build `adapter-git` in the Linux container (`podman`, as for feature 06) to confirm `aws-lc-sys` builds there, and note the result in `progress.md` (research R3).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Domain values, ports, fakes, conformance suites, errors, telemetry, and fixtures used by every story

- [x] T004 [P] Write contract tests in `crates/domain/tests/repository.rs` and doctests for `data-model.md` `CommitId` (40 lowercase hex accepted; other lengths, upper case, and non-hex refused; `short`), `RepositoryPath` (every rule, `root`, `join`, `components`, round trip), `TreeEntry` and `EntryKind`, `EnvironmentHead`, `BranchUpdate`, `UpdateStatus`, `PullOutcome` (`refused`, `is_clean`), `WorkingCopyUpdate`, `IntegrityProblem`, and `IntegrityReport` (`is_sound`).
- [x] T005 [P] Write property tests in `crates/domain/tests/repository_properties.rs`: every accepted `RepositoryPath` has no empty, `.`, or `..` component, no `\`, NUL, or `:`, and is not absolute; every string built from those forbidden parts is refused.
- [x] T006 Implement the domain values in `crates/domain/src/repository.rs` and `src/repository/{commit,path,report,pull}.rs`, with `InvalidValue::CommitId` and `InvalidValue::RepositoryPath` in `src/configuration/invalid.rs`, until T004–T005 pass.
- [x] T007 Write contract tests in `crates/application/tests/configuration.rs` for `load_settings` (valid settings without any repository; every settings error `load` reports, with the same span and metrics), then implement it in `crates/application/src/configuration/load.rs`, sharing `load`'s settings step.
- [x] T008 Define `data-model.md` `SiteRepositories`, `SiteRepository`, and `RemoteCredentials` in `crates/application/src/repository/ports.rs`, `GitError` with its exit mapping documented in `src/repository/error.rs`, and `READ_LIMIT` (16 MiB); add `GIT_OPERATIONS` and `GIT_DURATION` to `src/telemetry/catalogue.rs` (research R13).
- [x] T009 [P] Write the conformance suites `crates/testkit/src/conformance/repository.rs` (`check_repositories`, `check_repository`) covering every rule in contracts/library-api.md for the ports, given a way to build fixture states.
- [x] T010 [P] Implement `testkit::fakes::{FakeRepositories, FakeRepository, FakeCredentials}` in `crates/testkit/src/fakes/repository.rs`: commits with parents and trees in memory, scripted fetch results and failures, an interrupted-update flag, and a record of every call, including whether credentials were asked for.
- [x] T011 [P] Implement `testkit::git::Fixture` in `crates/testkit/src/git/fixture.rs`: create a site repository (with `site.toml` mapping given environments), commit files on a branch, create and delete branches, rewrite a branch's last commit, delete or alter one object (loose and packed), clone a bare copy for serving; every `git` call isolated (`GIT_CONFIG_NOSYSTEM`, empty `GIT_CONFIG_GLOBAL`, fixed author and dates). Test it in `crates/testkit/tests/git_fixture.rs`.
- [x] T012 [P] Implement `testkit::git::HttpsServer` in `crates/testkit/src/git/https.rs` (research R11): `git http-backend` behind `tiny_http` on loopback, a rustls 0.23 TLS front with an `rcgen` certificate authority, Basic authentication with a given token, `ca_pem()` for clients, and counters of authenticated and unauthenticated requests. Test it in `crates/testkit/tests/git_fixture.rs` with a plain `reqwest` client.
- [x] T013 Run the conformance suites against the fakes in `crates/testkit/tests/repository_conformance.rs`.

**Checkpoint**: values, ports, fakes, fixtures, and the test server ready.

---

## Phase 3: User Story 1 — Bring an instance's working copy into being and keep it current (Priority: P1) 🎯 MVP

**Goal**: `whisper pull` opens or clones the site repository and fast-forwards each environment branch, refusing rewritten history; HTTPS remotes use the stored token.

**Independent Test**: clone a two-branch source; add commits and pull (both fast-forward); rewrite one branch and pull (refused, the other still moves).

### Tests for User Story 1 ⚠️

- [x] T014 [P] [US1] Write `crates/application/tests/repository_decide.rs`: `decide` returns `data-model.md` `UpdateStatus` for every combination of before (`None`, equal, ancestor, unrelated) and remote (`None`, commit) — exhaustive.
- [x] T015 [P] [US1] Write `crates/application/tests/repository.rs` for `open_or_clone` and `pull` with the fakes: opening never fetches; cloning only when absent, with `NoSource` when no `repository`; SSH sources refused before any call (`UnsupportedRemote`); branches moved in one `move_branches` call holding only the accepted moves; a refused branch reported with both commits while others move; a newly mapped branch fetched and `Created`; an unfinished working-copy update finished before fetching; `WorkingCopyChanged` passed through; credentials never asked for unless the fake remote demands them; `SecretCredentials` returns the token for its environment, `None` when the secret or store is missing, and reads as `TrustedReader::GitRemote`.
- [x] T016 [P] [US1] Write `crates/application/tests/repository_telemetry.rs`: each use case records span `whisper.git.operation` with operation and outcome, counts `whisper.git.operations`, and records `whisper.git.duration` for clone, pull, and verify; no token, path content, or remote user information in any captured span, event, or error (a sweep like feature 06's).
- [x] T017 [P] [US1] Write `crates/adapter-git/tests/clone.rs` and `pull.rs` against fixtures over local paths: clone into a missing and an empty directory; `DestinationNotEmpty` for a non-empty directory; a failed clone (unreachable path, NUL in the destination) leaves nothing behind; the default branch checked out and every environment branch present; fetch updates only remote-tracking refs; `contains`; `move_branches` all-or-none, including a stale `before`; user and system Git configuration ignored (a hostile `GIT_CONFIG_GLOBAL` with a URL rewrite and a hook has no effect); a remote with no commits clones to an empty repository whose environment branches are absent (spec Edge Cases).
- [x] T018 [P] [US1] Write `crates/adapter-git/tests/working_copy.rs`: an update writes added and changed files and deletes removed ones and emptied directories; executable mode on Unix only where the platform has modes; links written as files holding their target; a `.gitattributes` filter and an LFS pointer are written exactly as committed; changed tracked files refuse the update with their paths; `GixRepositories::interrupted(n)` leaves a record, `verify` reports `UnfinishedUpdate`, and the next `update_working_copy` finishes it; the index matches the tree afterwards.
- [x] T019 [P] [US1] Write `crates/adapter-git/tests/https.rs` against `HttpsServer`: clone and fetch with the right token; `CredentialsRefused` with a wrong token and with none stored (`token_stored` false); no credentials requested from a server that allows anonymous access; `Unreachable` for a server whose certificate is not trusted (no `with_trusted_certificate`) and for a closed port; `with_trusted_certificate` refuses text that is not a PEM certificate; the token never appears in the repository's files, error text, or `Debug` output.
- [x] T020 [P] [US1] Write `crates/adapter-git/tests/conformance.rs` additions: run `check_repositories` and `check_repository` against `GixRepositories` with fixtures.
- [x] T021 [P] [US1] Write `crates/whisper/tests/pull.rs`: `whisper pull` clones then reports every environment as `created` (text and `--format json` per contracts/whisper-cli.md); a second pull reports `current`; fast-forward and refused branches with exit 65 and the other branch moved; 78 with no `repository`, for an SSH address, and for invalid settings; 73 for a non-empty non-repository site directory; 69 for an unreachable remote; the HTTPS server with a token stored for `--environment production` succeeds and with a wrong token exits 77; `--environment` omitted with one environment; usage error 2 (`EnvironmentRequired`) when a token is needed and several environments exist; a clone whose `site.toml` is missing exits 78 after reporting the clone and leaves it in place; working copy updated and its files match the new commit; across every test in the file, the token appears in no stdout, stderr, log, or file under the site directory outside the secrets store (SC-006).

- [x] T022 [P] [US1] Write tests for the amended FR-016b: in `crates/application/tests/secrets.rs`, `SiteEnvironments::Unknown` accepts any valid name, refuses an invalid one, and offers no default, while every existing test passes with `Defined`; in `crates/whisper/tests/secret.rs`, `set`, `list`, and `remove` work on a site directory with no repository, require `--environment` there (2 without it), and still check `site.toml`'s environments once a repository exists; in `crates/whisper/tests/pull.rs`, a clone with `--environment NAME` that the cloned `site.toml` does not define prints the warning of contracts/whisper-cli.md and exits as the pull does.

### Implementation for User Story 1

- [x] T023 [US1] Implement `decide`, `open_or_clone`, `pull`, `SecretCredentials`, and their telemetry in `crates/application/src/repository/{decide,use_cases,credentials}.rs` until T014–T016 pass.
- [x] T024 [US1] Implement opening, cloning, fetching, `contains`, and `move_branches` in `crates/adapter-git/src/{open,remote,branches}.rs`: isolated opening; local paths and HTTPS only; credentials through the `gix` callback with user `x-access-token`; the trusted-certificate hook (research R3, R4, R8).
- [x] T025 [US1] Implement the working-copy writer in `crates/adapter-git/src/working_copy.rs` (research R6): the record, per-path writes through temporary files and renames, deletions, the index rebuild, the changed-file refusal, and `GixRepositories::interrupted`.
- [x] T026 [US1] Implement `data-model.md` `SiteEnvironments` in `crates/application/src/secrets/use_cases.rs` and use it in `crates/whisper/src/secret.rs`, which loads the settings with `load_settings` and the site with `load_site` only when the site directory holds a repository, until T022 passes.
- [x] T027 [US1] Add `whisper pull` to `crates/whisper/src/cli.rs` and `src/repository.rs`, composing `GixRepositories`, the secrets store, and `SecretCredentials`; text and JSON output; exit mapping of `GitError` (research R10); `ExitStatus::NoInput` (66, `no_input`) in `src/report.rs`; the optional `repository_certificate` setting (research R3, amended) in `domain::configuration::InstanceSettings`, the settings schema, validation and rendering, passed to `GixRepositories::with_trusted_certificate`.

**Checkpoint**: an operator can bring up an instance and keep it current.

---

## Phase 4: User Story 2 — Check that a site repository is sound (Priority: P1)

**Goal**: `whisper integrity` reports every problem and never writes.

**Independent Test**: a fresh site is sound (0); a missing branch, an altered object, and an edited file are each reported (65).

### Tests for User Story 2 ⚠️

- [x] T028 [P] [US2] Write `crates/application/tests/repository.rs` additions for `check_integrity` with the fake: the report is passed through, environments come from `site.toml`, telemetry recorded.
- [x] T029 [P] [US2] Write `crates/adapter-git/tests/verify.rs`: a sound fixture; each `data-model.md` `IntegrityProblem` produced by its fixture (missing branch, missing loose object, altered loose object, corrupt pack, changed file, missing file, unfinished update), several at once all reported; the repository's files byte-for-byte unchanged afterwards (SC-005).
- [x] T030 [P] [US2] Write `crates/whisper/tests/integrity.rs`: sound (0, text and JSON); each problem kind (65) with the JSON `kind` names; no repository (66); invalid settings (78); files unchanged afterwards.

### Implementation for User Story 2

- [x] T031 [US2] Implement `check_integrity` in `crates/application/src/repository/use_cases.rs` and `verify` in `crates/adapter-git/src/verify.rs` (research R7) until T028–T029 pass.
- [x] T032 [US2] Add `whisper integrity` to `crates/whisper/src/cli.rs` and `src/repository.rs`, until T030 passes.

**Checkpoint**: repository damage is detected before it is served.

---

## Phase 5: User Story 3 — Read an environment's content and configuration from Git (Priority: P2)

**Goal**: trusted components list and read an environment's committed files by environment name.

**Independent Test**: different files on two branches; each environment's reads return its own, whatever the working copy holds.

### Tests for User Story 3 ⚠️

- [x] T033 [P] [US3] Write `crates/application/tests/repository.rs` additions for `environment_head`, `list_environment`, and `read_environment` with the fake: `UnknownEnvironment`, `MissingBranch`, `RefusedPath` naming the environment for each `RepositoryPath` rule, and the limit passed as `READ_LIMIT`.
- [x] T034 [P] [US3] Write `crates/adapter-git/tests/read.rs`: reads from two branches differ; the working copy (edited or on another branch) never affects them; `list` sorted by name with every `EntryKind`; `NotFound`, `NotAFile` for a directory, a link, and a submodule, `NotADirectory`, `TooLarge` above the limit without reading the blob.

### Implementation for User Story 3

- [x] T035 [US3] Implement the read use cases in `crates/application/src/repository/use_cases.rs` and `list` and `read` in `crates/adapter-git/src/read.rs` (research R9) until T033–T034 pass.

**Checkpoint**: later features can read environments from Git.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [x] T036 [P] Write `crates/adapter-git/tests/timing.rs`: a fixture with 5,000 commits and 10,000 files verifies in under 30 s and 1 MiB reads stay under 50 ms at p95 without debug assertions, and within ten times those bounds otherwise (SC-004).
- [x] T037 [P] Update `docs/guide/usage.md` (`whisper pull`, `whisper integrity`), `docs/guide/configuration.md` (`repository`: HTTPS with a stored token, SSH refused, local paths need `git`), `docs/guide/secrets.md` (`git.remote.token` and the `x-access-token` user name; Bitbucket not yet; storing the token before the first clone), and `docs/contributing/observability.md` (exit status 66; `whisper.git.*` catalogue rows).
- [x] T038 [P] Update `docs/arc42/` as plan row 22 lists: 05, 06 (startup step 2, a "Pull" scenario, security table), 07, 08.5, 09 (AD-048 and its index row), 11 (TD-17 SSH remotes, TD-18 Bitbucket user name), and 12.
- [x] T039 [P] Add `docs/changelog.md` and `README.md` entries for the two commands.
- [x] T040 Run `quickstart.md` sections 2–5 on macOS and record the results in `progress.md` Notes.
- [x] T041 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, lint `adapter-git` for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Setup (T001–T003)** → **Foundational (T004–T013)** → user stories.
- **US1 (T014–T027)** first: opening, cloning, pulling, and the working copy.
- **US2 (T028–T032)** needs US1's opening; independent of US3.
- **US3 (T033–T035)** needs Foundational only (fixtures and opening), and can run beside US2.
- **Polish (T036–T041)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: User Story 1

```text
T014 decide tests       ┐
T015 use-case tests     │
T016 telemetry sweep    │
T017 clone/pull         ├─ in parallel (different files)
T018 working copy       │
T019 HTTPS              │
T020 conformance        │
T021 process tests      │
T022 secrets (FR-016b)  ┘
then T023 → T024 → T025 → T026 → T027
```

## Implementation Strategy

1. Setup and Foundational, then US1: instances can be brought up and kept current (MVP for
   features 08, 10, and 18).
2. US2: integrity before anything is served.
3. US3: reads for content ingestion.
4. Polish and the full guardrail run on macOS and Linux.
