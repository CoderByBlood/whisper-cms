---

description: "Tasks for feature 008: Commit signer verification"
---

# Tasks: Commit Signer Verification

**Input**: Design documents from `/specs/008-commit-signer-verification/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US4 in spec.md), in priority order: US1, US2,
and US3 (P1), US4 (P2). Keys, patterns, verdicts, the `signers` policy kind, the new and changed
ports with their fakes and conformance suites, `adapter-signing`, and the signed fixtures are
foundational, because every story uses them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path Conventions

- **Where tests live:** each crate's `tests/` directory or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option` and never
  use `unwrap`, `expect`, `panic!` or indexing, unless they carry a file-level `expect` with a
  reason, as feature 07's helpers do.
- **Target `cfg`:** none in `domain` and `application`, tests included (`source-rules`).
- **Coverage (features 06 and 07 lessons):** every path in shared code must be reached by a test
  that runs on macOS, Windows, and Linux; error paths reachable only through one generic
  instantiation are written as combinators with named mappers; uncovered `?` and closures count as
  regions; run `cargo llvm-cov clean --workspace` before measuring.
- **Signed fixtures:** built with `testkit::git::Signer` and `Git::commit_signed` (research R11),
  never with `ssh-keygen` or the user's Git settings.
- **`whisper` tests:** run the process with the existing `tests/support` sandbox and
  `support/site_repository.rs`.
- **Rustdoc:** every public item states its behavior, errors and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`; the rule lives there and is
  not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The new crate, dependencies, and guardrails

- [X] T001 Create `crates/adapter-signing` (Cargo.toml with `ssh-key` 0.7 `default-features = false`, features `std`, `ed25519`, `p256`, `p384`; `[lints] workspace = true`; `src/lib.rs` crate docs), add it to the workspace members and to `admin-client-crates` in the root `Cargo.toml`, add `ssh-key` and `base64ct` 1.8 to `[workspace.dependencies]`, `base64ct` to `crates/domain/Cargo.toml`, and `ssh-key` with signing features (`ed25519`, `p256`) to `crates/testkit/Cargo.toml` (research R1, R10, R11).
- [X] T002 Run `cargo xtask check --only deny`, `--only audit`, `--only dependency-graph`, and `--only mobile` until they pass with the new crate (no `deny.toml` change expected, plan Dependency Register), and record the new crates and their licences in `docs/contributing/engineering-standards.md` if it lists dependency notes.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Domain values, policy kind, ports, fakes, conformance suites, the verifier, and signed fixtures used by every story

- [X] T003 [P] Write contract tests in `crates/domain/tests/signing_key.rs` and doctests for `data-model.md` `SigningKey` (each accepted type parsed; RSA and unknown types `UnsupportedKey`; bad base64, a blob naming another type, and empty text `InvalidKey`; the comment never kept; `from_blob`) and `KeyFingerprint` (the `ssh-keygen -l -E sha256` text for fixed fixture keys), plus property tests that a key's printed form parses to the same fingerprint.
- [X] T004 [P] Write contract tests in `crates/domain/tests/path_pattern.rs` for `data-model.md` `PathPattern` (every rule of research R9) and `SignerRule` (at least one path, at least one role or admin, `rule()` naming file and index).
- [X] T005 [P] Write contract tests in `crates/domain/tests/verdict.rs` for `data-model.md` `RefusalReason` (`kind` and `Display` of every reason), `Refusal`, `CommitVerdict`, `VerifiedRecord`, `BranchUpdate.verified` and `BranchUpdate.refusal`, `PullOutcome::is_clean` (false with any refusal), and `IntegrityProblem::UnverifiedBranch`.
- [X] T006 [P] Extend `crates/domain/tests/policy.rs` for `data-model.md` `AdminIdentity.keys`, `PolicySet::signer`, `PolicySet::signer_rules`, `DuplicateKey`, `repository.change` refused in role grants, `Action::RepositoryChange` (`repository.change`, admin, `Scope::Path`), and `Resource::Path`.
- [X] T007 Implement the domain values in `crates/domain/src/policy/{key,signer}.rs`, `src/policy/{action,decision,role,set}.rs`, `src/repository/verdict.rs`, `src/repository/{pull,report}.rs`, and the `InvalidValue` additions, until T003–T006 pass.
- [X] T008 [P] Write contract tests in `crates/application/tests/policy_signers.rs` for the `signers` kind and keys in `validate_policy_files`: valid files; every problem of contracts/whisper-cli.md "`whisper policy validate`" at its file, line, and column; signer rules split across files; unknown roles and admins reported only when every file is valid on its own (feature 05's rule); `systems.<name>.keys` refused as an unknown field (FR-004); and `load_policy_at` accepting exactly what `load_policy` accepts for the same files.
- [X] T009 Implement `SIGNERS_KIND`, `SIGNERS_SCHEMA`, the `keys` field of `IDENTITIES_SCHEMA`, their validation, `default_signers`, and the `Identities::starter` change in `crates/application/src/policy/{schema,validate,defaults}.rs`, until T008's validation tests pass.
- [X] T010 [P] Write contract tests in `crates/adapter-policy/tests/signers.rs`: signer rules compile to permits of `repository.change`; a path matched by a rule's pattern is allowed for its roles and admins and denied to others, with the deciding rule id; owners' Cedar `forbid` on `repository.change` wins; a property test that the Cedar decision equals a reference `*` matcher for generated paths and patterns.
- [X] T011 Implement `repository.change`, the `{ path: String }` context, `Resource::Path`, and the signer-rule translation in `crates/adapter-policy/src/{schema,compile,evaluate}.rs` (research R9) until T010 passes.
- [X] T012 Add `data-model.md` `SignatureVerifier` and `SignatureError`, `CommitRecord`, `ChangedPath`, the `SiteRepository` methods `commits`, `changed_paths`, `verified`, `record_verified`, and `verify(…, trusted)`, `SiteRepositories::clone_from(…, start)`, `ConfigurationFiles::parse`, `GitError::{NoTrustedCommit, TrustedCommitMissing}` with their exit mapping, and `GIT_COMMITS` in `crates/application/src/{repository/ports.rs,repository/error.rs,configuration/ports.rs,telemetry/catalogue.rs}`; adapt existing callers so the workspace builds.
- [X] T013 [P] Write the conformance suite `crates/testkit/src/conformance/signature_verifier.rs` (contracts/library-api.md `SignatureVerifier::verify`) and extend `crates/testkit/src/conformance/repository.rs` (`commits`, `changed_paths`, `verified`/`record_verified`, `clone_from(start)`) and the `ConfigurationFiles` suite (`parse` matches `read` for the same bytes).
- [X] T014 [P] Implement `testkit::fakes::FakeSignatures` in `crates/testkit/src/fakes/signatures.rs` (a signature names its key and a digest of its payload; armor kinds for `Unsupported`), and extend `FakeRepository` (signed commits with parents and changed paths, a verified record, `clone_from(start)`) and the fake configuration files (`parse`).
- [X] T015 [P] Implement `testkit::git::Signer` and `Git::commit_signed` in `crates/testkit/src/git/signer.rs` (research R11): a fixed-seed Ed25519 key, signatures in any namespace, and commits given any signature, so tests can make unsigned, OpenPGP-armored, tampered, and wrong-namespace ones; test them in `crates/testkit/tests/git_signed.rs` (`git verify-commit` is not needed: the fixtures are checked by T017).
- [X] T016 Run the conformance suites against the fakes in `crates/testkit/tests/{signatures_conformance,repository_conformance}.rs` and the configuration-files suite.
- [X] T017 [P] Write `crates/adapter-signing/tests/verify.rs`: the conformance suite against `SshSignatures`, with `testkit::git::Signer` keys and with a commit and signatures of each accepted key type made by real `git` and `ssh-keygen`, stored in `tests/fixtures/`; a changed byte never gives another key; RSA, P-521, and unknown key types are `Unsupported`.
- [X] T018 Implement `SshSignatures` in `crates/adapter-signing/src/lib.rs` (research R1) until T017 passes.
- [X] T019 [P] Write `crates/adapter-config/tests/` additions (`parse` gives the same `SourceFile` and problems as `read`; signers files and keys render and round-trip), then implement `parse` and the rendering in `crates/adapter-config/src/{parse,render}.rs`.
- [X] T020 Write contract tests for `data-model.md` `InstanceSettings.trusted_commit` in `crates/domain/tests/configuration.rs` and `crates/application/tests/secrets_settings.rs` (valid; malformed at its position; optional at load) and `crates/adapter-config/tests/` (renders and round-trips), then add the setting in `crates/domain/src/configuration/settings.rs`, `crates/application/src/configuration/{schema,validate}.rs`, and `crates/adapter-config/src/render.rs`, and its row in `docs/guide/configuration.md` (the `configuration_docs` test requires it).

**Checkpoint**: keys, rules, verdicts, ports, fakes, the verifier, and signed fixtures ready.

---

## Phase 3: User Story 1 — Serve only commits made by people the site's policy trusts (Priority: P1) 🎯 MVP

**Goal**: `whisper pull` verifies every new commit and stops each branch at its last accepted commit.

**Independent Test**: an accepted signed commit is taken; unsigned, unknown-key, and unauthorized commits are each refused with their reason, and the branch and working copy stay at the stop.

### Tests for User Story 1 ⚠️

- [X] T021 [P] [US1] Write `crates/application/tests/repository_judge.rs`: `judge` returns the first reason in `data-model.md` `RefusalReason` order for every combination of signature result, signer presence and state, parent-policy validity, refused and denied paths, (exhaustive; the own-policy rule is T022's), and `Accepted` with the signer and key otherwise.
- [X] T022 [P] [US1] Write `crates/application/tests/repository_verify.rs` with the fakes: `verify_commits` orders parents first, judges each commit once across branches, stops each path at its first refusal and judges no descendant, refuses unrelated history, covers commits brought in by merges, and `Chain::stop` gives the newest first-parent commit whose new ancestry is all accepted.
  Also refuse a reversed merge by a removed admin without moving the branch, and accept a normal
  merge (research R5 "Main line"), here and end to end in T027.
- [X] T023 [P] [US1] Write `crates/application/tests/repository_pull_signed.rs` for `pull`: the record is written before `move_branches`, holding only stops; branches move to their stops; a refused branch still lets the others move; a refusal makes the outcome unclean; the working copy only ever moves to a stop; `verified` counts; a `Damaged` record is treated as
  empty, with a `WARN` event, and everything after the trusted commit is verified again; recovery (the refused commit removed from the remote) takes the new commits.
- [X] T024 [P] [US1] Extend `crates/application/tests/repository_telemetry.rs`: operation `signers`, `whisper.git.commits` by outcome and reason, a `WARN` per refusal with commit, identity, fingerprint, reason, and path, and no signature, key comment, or display name in any captured span, event, or error.
- [X] T025 [P] [US1] Write `crates/adapter-git/tests/history.rs` against signed fixtures: `commits` returns exactly the unhidden commits with parents, signature bytes, and the payload `git verify-commit` checks (merges included); `changed_paths` for added, removed, changed, and mode-changed files, a root commit, unchanged subtrees, and a refused name.
- [X] T026 [P] [US1] Extend `crates/adapter-git/tests/history.rs`: `verified`/`record_verified` round trip, missing is empty, damaged is `Damaged`, and an interrupted write leaves the old record (atomic).
- [X] T027 [P] [US1] Write `crates/whisper/tests/pull_signers.rs`: accepted commits (`fast-forward, N verified`, exit 0, text and JSON per contracts/whisper-cli.md); each refusal reason's text and JSON with exit 65; the other branch still moves; the working copy at the stop; recovery after removing the refused commit; and the hostile-configuration check of feature 07 still holding. First update
  `crates/whisper/tests/support/site_repository.rs` so the origin holds `policy/` with a fixture
  admin, their `testkit::git::Signer` key, and a signers rule for `*`, every origin commit is signed
  by that admin, and the settings name the first commit as `trusted_commit`; feature 07's `pull.rs`
  and `integrity.rs` tests keep passing unchanged otherwise.

### Implementation for User Story 1

- [X] T028 [US1] Implement `judge`, the walk and `verify_commits` with `Chain`, `load_policy_at`, `Verification`, and the changed `pull` with its telemetry in `crates/application/src/repository/{judge,verify,pull,use_cases}.rs` and `src/policy/load.rs`, until T021–T024 pass.
- [X] T029 [US1] Implement `commits`, `changed_paths`, `verified`, and `record_verified` in `crates/adapter-git/src/history.rs` (research R2, R3, R5, R8) until T025–T026 and the conformance suite against `GixRepositories` pass.
- [X] T030 [US1] Compose `SshSignatures`, the policy engine, and the configuration parser into `whisper pull` in `crates/whisper/src/repository.rs`, with the refusal text and JSON of contracts/whisper-cli.md, until T027 passes.

**Checkpoint**: an instance takes only verified commits.

---

## Phase 4: User Story 2 — Policy governs its own changes (Priority: P1)

**Goal**: every commit is judged by its parent's policy; an invalid policy is refused.

**Independent Test**: an admin adding their own key is refused; an administrator adding it is accepted, and the new admin's next commit is accepted.

### Tests for User Story 2 ⚠️

- [X] T031 [P] [US2] Extend `crates/application/tests/repository_verify.rs`: a commit changing `policy/` is judged by its parent's policy; the next commit by the new one; removing a key or disabling an admin refuses their later commits but not earlier ones; a commit whose own policy is invalid is `InvalidPolicy`; an invalid trusted-commit policy refuses every new commit as `InvalidParentPolicy`; policy loaded only for commits that change `policy/` (counted through the fake's calls).
- [X] T032 [P] [US2] Extend `crates/whisper/tests/pull_signers.rs` with User Story 2's scenarios end to end, including the invalid-policy problems on stderr.

### Implementation for User Story 2

- [X] T033 [US2] Complete the policy tracking of research R4 in `crates/application/src/repository/verify.rs` until T031–T032 pass.

**Checkpoint**: no commit can authorize itself (SC-004).

---

## Phase 5: User Story 3 — Start trusting a site from a known commit (Priority: P1)

**Goal**: clones start at `trusted_commit`; a remote without it is refused.

**Independent Test**: a clone checks out the trusted commit and the pull verifies everything after it; a remote lacking it exits 65 with nothing left behind; no setting exits 78.

### Tests for User Story 3 ⚠️

- [X] T034 [P] [US3] Extend `crates/application/tests/repository.rs` for `open_or_clone`: `NoTrustedCommit` before any call; cloning passes the trusted commit as `start`; `TrustedCommitMissing` passed through; a changed `trusted_commit` trusts the new commit too (amended FR-016a).
- [X] T035 [P] [US3] Extend `crates/adapter-git/tests/clone.rs`: `clone_from(start)` checks out `start` on the default branch; `TrustedCommitMissing` and nothing left behind when the fetched history lacks it.
- [X] T036 [P] [US3] Extend `crates/whisper/tests/pull.rs` and `pull_signers.rs`: 78 without `trusted_commit` and for a malformed one, before contacting the remote; 65 for a remote without it; a clone reports the trusted commit and verifies the rest; feature 07's existing pull tests updated to set `trusted_commit`.

### Implementation for User Story 3

- [X] T037 [US3] Change `open_or_clone` and `clone_from` (research R6, R7) in `crates/application/src/repository/use_cases.rs` and `crates/adapter-git/src/remote.rs`, and report a missing `trusted_commit` in `whisper pull`, until T034–T036 pass.

**Checkpoint**: trust starts at a commit the operator chose.

---

## Phase 6: User Story 4 — Know what is verified, at startup and on demand (Priority: P2)

**Goal**: `whisper integrity` reports unverified branches; `verify_environments` re-verifies offline.

**Independent Test**: a branch moved by hand is reported (65) and the startup check moves it back to its stop; restored, both report sound.

### Tests for User Story 4 ⚠️

- [X] T038 [P] [US4] Extend `crates/adapter-git/tests/verify.rs`: `UnverifiedBranch` for a head outside the trusted and recorded histories; none when the head is the trusted commit, in its history, or in a recorded commit's history; files byte-for-byte unchanged.
- [X] T039 [P] [US4] Extend `crates/application/tests/repository_pull_signed.rs` for `verify_environments` (no fetch; accepted heads recorded; a refused head moved back to its stop in one transaction; the working copy updated only to a stop) and `check_integrity` passing the trusted commit.
- [X] T040 [P] [US4] Extend `crates/whisper/tests/pull_signers.rs`: `unverified_branch` from `whisper integrity` in text and JSON with exit 65; sound after restoring.

### Implementation for User Story 4

- [X] T041 [US4] Implement the `UnverifiedBranch` check in `crates/adapter-git/src/verify.rs`, `verify_environments` in `crates/application/src/repository/pull.rs`, the `check_integrity` change in `use_cases.rs`, and the integrity output in `crates/whisper/src/repository.rs`, until T038–T040 pass.

**Checkpoint**: nothing unverified is served, at startup or after a hand edit.

---

## Phase 7: Commands that write policy

- [X] T042 [P] Extend `crates/whisper/tests/init.rs` and `policy.rs`: `whisper init` writes `policy/signers.toml` and a commented `keys` line; `--signing-key` puts the key in `identities.toml`; an unreadable file exits 66 and an unsupported or malformed key 65, before anything is created; `whisper policy validate` reports every new problem (contracts/whisper-cli.md).
- [X] T043 Implement `--signing-key` in `crates/whisper/src/{cli,init}.rs` and the signers and keys output in `whisper policy validate`, until T042 passes.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T044 [P] Write `crates/whisper/tests/signers_timing.rs`: 1,000 signed commits of up to 10 changed files verified in under 10 s, and a pull with nothing new adding under 100 ms, without debug assertions, and within ten times those bounds otherwise (SC-002).
- [X] T045 [P] Update `docs/guide/usage.md` (verification in `whisper pull`, the `unverified_branch` problem, `whisper init --signing-key`), `docs/guide/configuration.md` (`trusted_commit`), `docs/guide/policy.md` (keys, the `signers` kind, `repository.change`, patterns), and `docs/contributing/observability.md` (`whisper.git.commits`, the refusal event).
- [X] T046 [P] Update `docs/arc42/` as plan row 22 lists: 04, 05, 06, 07, 08, 09 (AD-049 and its index row), 11 (TD-19 RSA keys, TD-20 OpenPGP signatures, TD-21 hosting-service merges), and 12; run `cargo make check-diagrams`.
- [X] T047 [P] Add `docs/changelog.md` entries.
- [X] T048 Run `quickstart.md` sections 2–6 on macOS and record the results in `progress.md` Notes.
- [X] T049 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Setup (T001–T002)** → **Foundational (T003–T020)** → user stories.
- **US1 (T021–T030)** first: verification on pull.
- **US2 (T031–T033)** builds on US1's verification.
- **US3 (T034–T037)** needs Foundational (including the `trusted_commit` setting, T020) and
  US1's `pull`.
- **US4 (T038–T041)** needs US1's record.
- **Phase 7 (T042–T043)** needs Foundational's policy kind only.
- **Polish (T044–T049)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: Foundational

```text
T003 keys       ┐
T004 patterns   ├─ in parallel (different files), then T007
T005 verdicts   │
T006 policy set ┘
T013 suites  ┐
T014 fakes   ├─ in parallel after T012, then T016
T015 signer  ┘
```

## Implementation Strategy

1. Setup and Foundational, then US1: instances take only verified commits (MVP).
2. US2 and US3: self-governing policy and a pinned start of trust.
3. US4: startup check and integrity for feature 18.
4. Commands that write policy, then polish and the full guardrail run on macOS, Linux, and Windows
   clippy.
