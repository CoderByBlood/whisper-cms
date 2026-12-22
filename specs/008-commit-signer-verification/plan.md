# Implementation Plan: Commit Signer Verification

**Branch**: `008-commit-signer-verification` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/008-commit-signer-verification/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Before any commit reaches an environment branch or the working copy, verify it: an SSH signature,
valid for the commit's content, by a key the policy gives an enabled admin, who may change every
path the commit changes, all judged by the policy of the commit's first parent. A new port,
`SignatureVerifier`, is implemented by a new pure-Rust crate, `adapter-signing`, with RustCrypto's
`ssh-key` 0.7. `SiteRepository` gains the commit walk, changed paths, and a verified record kept in
`.git/whisper/verified`. Signer rules are a new `signers` policy kind compiled into Cedar permits of
a new action, `repository.change`, over paths; keys are `admins.<name>.keys`. Trust starts at the
`trusted_commit` instance setting: clones check it out, and everything after it is verified. A
branch stops at the last commit whose history is all accepted, and recovery is simply removing the
refused commit from the remote. `whisper pull`, `whisper integrity`, `whisper init`, and
`whisper policy validate` change; a startup-check use case is ready for feature 18.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**:
- `ssh-key` 0.7 (`default-features = false`; `std`, `ed25519`, `p256`, `p384`) in the new
  `adapter-signing` (research R1); dev-only in `testkit` with signing enabled (research R11).
- `base64ct` 1.8 in `domain`, for key fingerprints (research R10); already brought in by `ssh-key`.
- Existing: `gix` 0.91 (`Commit::signature`, revision walk with hidden tips; no new features),
  `cedar-policy` through `adapter-policy`.

**Storage**: Git only. The verified record `.git/whisper/verified` lives inside `.git`, beside
feature 07's working-copy record, and is never committed. No data store is added.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage merged across platforms.
- Signed fixture commits built by `testkit::git` with fixed-seed keys (research R11), plus one
  stored commit signed by real `git` and `ssh-keygen`.
- An exhaustive test of `judge`'s reason order; property tests for `SigningKey` and `PathPattern`
  against the Cedar translation.
- Conformance suites for `SignatureVerifier` and the extended `SiteRepository` and
  `ConfigurationFiles` ports, against fakes and real adapters.
- A timing test for SC-002 with the bounds used by features 05–07.

**Target Platform**: Server: macOS, Windows, Linux. `adapter-signing` also joins
`admin-client-crates` and builds for every mobile target (pure Rust), so admin clients can verify
and, in feature 45, sign.

**Project Type**: domain (keys, patterns, verdicts), application (ports, use cases, policy kind),
new adapter `adapter-signing`, adapters `adapter-git`, `adapter-policy`, `adapter-config`
(extended), testkit (fakes, conformance, signed fixtures), binary `whisper`.

**Performance Goals**: SC-002: 1,000 new commits of up to 10 changed files verified in under 10 s;
under 100 ms added to a pull with nothing new.

**Constraints**: no network and no secret during verification; no external program
(`ssh-keygen`, `gpg`) is run; no refused commit or descendant is ever recorded, moved to, or checked
out; reports never contain signatures, key comments, or display names.

**Scale/Scope**: up to 5,000 commits after the trusted commit on a first pull; policies of up to a
few hundred admins and rules.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: X.7 and IX.9 are enforced before anything is served; no commit can authorize itself. Performance: each commit is verified once per instance, bounded by SC-002, off the request path. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `SignatureVerifier` is a generic parameter, like `PolicyEngine`; no `dyn`. Policies are loaded only when a commit changes `policy/` (research R4). Timing test for SC-002. |
| 3 | Crates added or changed, circle of each, edges inward | I | New `adapter-signing` (adapter → application, domain). Changed: `domain`; `application` (→ domain); `adapter-git`, `adapter-policy`, `adapter-config` (adapters); `testkit` (→ application, domain); `whisper` (binary → adapters). All edges inward; `adapter-git` does not depend on `adapter-signing` or `adapter-policy`: the use cases compose them through ports. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | Dependency Register: `ssh-key` and 23 transitive crates (RustCrypto; MIT/Apache, `curve25519-dalek` and `ed25519-dalek` BSD-3-Clause), all within `deny.toml`'s licences; no `deny.toml` change. RSA is left out because the `rsa` crate's advisory would fail `audit` (TD-19). |
| 6 | Data stores | IV | N/A: no store. The verified record is local state inside `.git`, rebuilt by re-verifying from the trusted commit when lost. |
| 7 | Extension write paths | V | None. Extensions cannot sign commits and cannot change signer rules; `repository.change` is admin-only. |
| 8 | No model on the request path | VI | Yes: no model code. |
| 9 | Trust boundaries and capabilities | IX | Remote commits are untrusted until judged; signatures are checked over the exact signed bytes with keys only the parent commit's policy names; signature timestamps and author fields are ignored; no external program is run; reads of policy files from commits are size-bounded (`READ_LIMIT`). Extensions cannot reach `adapter-signing` or `adapter-git` (dependency-graph guardrail). |
| 10 | Content/configuration only through Git | X | Yes: this is X.2's "signed and attributable" and X.7, enforced. |
| 11 | Deterministic, no global mutable state | XI | Yes: verdicts are a pure function of the commit, its parent's policy, and the verifier; the walk order is a pure topological sort. |
| 12 | Administration local-first | XII | Verification is offline (FR-015). `adapter-signing` builds for admin clients; the admin client's own verification arrives with feature 45. |
| 13 | Tracing, typed errors, containment | XIII | Operation `signers`; new counter `whisper.git.commits`; `WARN` per refusal (research R13). `GitError` gains `NoTrustedCommit` (78) and `TrustedCommitMissing` (65); `SignatureError` is typed. |
| 14 | New `unsafe` | XIV | None in workspace code. |
| 15 | Pure logic, no panics, documented | XV | Yes: `judge`, the walk order, stops, keys, and patterns are pure; I/O stays in adapters. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. New port `SignatureVerifier` with `FakeSignatures` and a conformance suite run against it and `SshSignatures`; extended `SiteRepository` and `ConfigurationFiles` suites. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. Every refusal reason is reached through fixtures (unsigned, OpenPGP-armored, tampered, wrong namespace, unknown and disabled signers, unauthorized and refused paths, invalid policies, unrelated history); damaged records through files the tests write. |
| 18 | Platforms and how each is built and tested | XVIII | `adapter-signing` is tested on macOS, Windows, and Linux and built for every mobile target (`mobile` guardrail). Signed fixtures need no `ssh-keygen` (research R11). The Linux container gate and Windows clippy run before the push, as for feature 07. |
| 19 | Within core scope | Scope | Yes: the trust boundary of the Git channel. |
| 20 | Quality targets affected | Targets | Pull and startup time (SC-002); security (SC-001, SC-004). |
| 21 | Merge gates switched on / not applicable | Gates | **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds (now with `adapter-signing`), dependency graph, allowlists, source rules, deny, audit, arc42 updated. **Switched on:** signer verification (previously "not yet applicable, 08"). **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (10), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 04 (startup step 1 wording); 05 (`adapter-signing` building block; Signature Verifier row; ports); 06 (startup step 2, the Pull scenario's verification, updates while running); 07 (deployment: `trusted_commit` setting); 08 (security: signer verification, trusted commit, recovery); 09 (new AD-049 "Verify SSH-signed commits by the parent commit's policy from a pinned trusted commit"); 11 (TD-19 RSA keys; TD-20 OpenPGP signatures; TD-21 hosting-service merges); 12 (glossary: trusted commit, signer rule, verified record). No diagram changes; `cargo make check-diagrams` confirms. |

## Spec amendments

- **FR-012, "reversed merge"** (found during implementation, agreed by the user on 2026-12-17): a
  branch advances only along its own first-parent line (research R5 "Main line").

Proposed by research; the user approves them with the plan:

- **FR-016a** (research R7): "Changing the setting later trusts the new commit as well; commits
  already verified stay verified." (was: "affects only branches that have no verified commit yet").
- **FR-017** (research R3, R8): the reasons gain "unrelated history" (a commit that does not
  descend from verified history) and "refused path" (a changed path that can never be part of a
  site), and "invalid policy" is split into the commit's own policy and the trusted commit's.

Research also settles points the spec left open, within its wording: the trusted commit must be in
the remote default branch's history and is what a clone checks out (R6); `whisper init` gains
`--signing-key` (FR-007's "a place for their key"); and RSA keys are refused as unsupported (R1).

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `SigningKey`, `KeyFingerprint`, `PathPattern`, `SignerRule`, `Action::RepositoryChange`, `Scope::Path`, `Resource::Path`; `AdminIdentity::keys`, `PolicySet::signer`, `PolicySet::signer_rules`; `InvalidValue` additions | domain | public types | data-model.md |
| `RefusalReason`, `Refusal`, `CommitVerdict`, `VerifiedRecord`; `BranchUpdate` and `IntegrityProblem` additions | domain | public types | data-model.md |
| `InstanceSettings::trusted_commit` | domain / application | settings | data-model.md, contracts/whisper-cli.md |
| `SignatureVerifier`, `SignatureError` | application | port | conformance suite in `testkit` |
| `SiteRepository::{commits, changed_paths, verified, record_verified}`, `verify(…, trusted)`, `SiteRepositories::clone_from(…, start)`, `CommitRecord`, `ChangedPath` | application | port changes | contracts/library-api.md |
| `ConfigurationFiles::parse` | application | port change | contracts/library-api.md |
| `judge`, `verify_commits`, `load_policy_at`, `verify_environments`, `Verification`; changed `pull`, `open_or_clone`, `check_integrity`; `GitError` additions; `GIT_COMMITS` | application | use cases | data-model.md, research R3–R5, R12–R14 |
| `SIGNERS_KIND`, schema changes, `default_signers` | application | policy | research R9, R10 |
| `SshSignatures` | adapter-signing | adapter | research R1 |
| `GixRepositories`/`GixRepository` additions | adapter-git | adapter | research R2, R3, R5, R6, R8 |
| `repository.change` and signer rules in Cedar | adapter-policy | adapter | research R9 |
| `parse`, `trusted_commit`, signers and keys rendering | adapter-config | adapter | data-model.md |
| `FakeSignatures`, `conformance::signature_verifier`, `git::Signer`, `Git::commit_signed` | testkit | fakes / fixtures / conformance | port behavior |
| `whisper pull`, `whisper integrity`, `whisper init --signing-key`, `whisper policy validate` | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `ssh-key` 0.7 (`std`, `ed25519`, `p256`, `p384`) | adapter-signing; testkit (dev-only, with signing) | Parse SSH public keys and verify (and in fixtures, create) sshsig signatures | RustCrypto, actively maintained, pure Rust; `Apache-2.0 OR MIT`; no advisories with these features. Brings `ed25519-dalek`/`curve25519-dalek` (BSD-3-Clause), `p256`, `p384`, `ecdsa`, `elliptic-curve`, `ssh-encoding`, `ssh-cipher`, `signature`, and helpers: 24 new crates, all reviewed RustCrypto/dalek crates. Uses the `sha2` 0.11 already in the tree. |
| `base64ct` 1.8 | domain | Decode key blobs to compute fingerprints | RustCrypto, constant-time, no dependencies; `Apache-2.0 OR MIT`; already brought in by `ssh-key`. |

No `deny.toml` change.

## Data Store Register

None: no data store is added (Constitution Check row 6). The verified record is a file inside
`.git`, rebuilt from the trusted commit when lost.

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/008-commit-signer-verification/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── library-api.md
│   └── whisper-cli.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/
│   ├── src/policy/{key,signer}.rs; policy/{action,decision,role,set}.rs (changed)
│   ├── src/repository/verdict.rs; repository/{pull,report}.rs (changed)
│   ├── src/configuration/settings.rs (trusted_commit)
│   └── tests/signing_key.rs, path_pattern.rs, verdict.rs, policy.rs (extended)
├── application/
│   ├── src/repository/{verify,judge,pull}.rs; repository/{ports,use_cases,error}.rs (changed)
│   ├── src/policy/{schema,validate,defaults,load}.rs (signers kind, keys, load_policy_at)
│   ├── src/configuration/{ports,schema,validate}.rs (parse, trusted_commit)
│   ├── src/telemetry/catalogue.rs (GIT_COMMITS)
│   └── tests/repository_verify.rs, repository_judge.rs, repository_pull_signed.rs, policy_signers.rs, …
├── adapter-signing/                                   # new
│   ├── Cargo.toml, src/lib.rs
│   └── tests/verify.rs, fixtures/
├── adapter-git/
│   ├── src/history.rs; lib.rs, remote.rs, verify.rs (changed)
│   └── tests/history.rs, clone.rs, verify.rs, timing.rs (extended)
├── adapter-policy/src/{schema,compile,evaluate}.rs; tests/signers.rs
├── adapter-config/src/{parse,render}.rs; tests/
├── testkit/
│   ├── src/fakes/signatures.rs, src/conformance/signature_verifier.rs, src/git/signer.rs
│   └── tests/signatures_conformance.rs, git_signed.rs
└── whisper/
    ├── src/{cli,init,repository,policy}.rs (changed)
    └── tests/pull_signers.rs, signers_timing.rs, init.rs, policy.rs (extended)
docs/
├── usage.md, configuration.md (trusted_commit), policy.md (signers, keys), observability.md
│   (whisper.git.commits), engineering-standards.md (dependency notes), changelog.md
└── arc42/04, 05, 06, 07, 08, 09, 11, 12
Cargo.toml (workspace member, admin-client-crates, ssh-key, base64ct)
```

**Structure Decision**: One new crate, `adapter-signing`, because signature verification must
build for admin clients and `adapter-git` does not. Every decision about what is accepted (reason
order, which policy judges, where a branch stops) lives in `domain` and `application`, testable with
fakes; the adapters only read commits, compare trees, verify signatures, and evaluate Cedar.

## Complexity Tracking

No violations: every Constitution Check row is answered without a deviation.
