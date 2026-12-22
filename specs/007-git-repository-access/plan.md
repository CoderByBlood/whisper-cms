# Implementation Plan: Git Repository Access

**Branch**: `007-git-repository-access` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/007-git-repository-access/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Give the workspace the read side of Git. Two new ports in `application`: `SiteRepositories`
(open or clone) and `SiteRepository` (fetch, fast-forward branches in one transaction, update the
working copy, verify, list, read). The use cases decide every fast-forward and refusal in pure code.
`adapter-git` implements both with `gix` 0.91, now with its blocking HTTPS client (reqwest with
rustls and the platform's trust store), the `index` feature, and `gix-fsck`. It writes the working
copy itself, so no repository filter, attribute, or hook ever runs, and records interrupted updates
so the next pull finishes them. HTTPS remotes authenticate with `git.remote.token` from the secrets
store, read only when the remote asks; SSH remotes are refused. Two commands: `whisper pull` (open
or clone, then pull) and `whisper integrity` (read-only check, text or JSON). Exit status 66 is
new.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**:
- `gix` 0.91: features `blocking-network-client`, `blocking-http-transport-reqwest-rust-tls`,
  `index`, `fsck`, `credentials` added (research R1).
- `reqwest` 0.13 as a direct dependency of `adapter-git`, the version already in the tree, to add a
  trusted root certificate (research R3).
- Dev-only in `testkit`: `tiny_http` 0.12, `rcgen` 0.14, `rustls` 0.23 (research R11).
- See the Dependency Register.

**Storage**: Git only: the site repository at `<site directory>/repository` (Principle X). The
working-copy record `.git/whisper/checkout` lives inside `.git` and is never committed. No data
store is added.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage merged across platforms.
- Fixture repositories built with the `git` program (`testkit::git::Fixture`).
- A loopback HTTPS smart-HTTP server (`testkit::git::HttpsServer`) for credentials and TLS.
- Property tests for `RepositoryPath`; exhaustive tests of the pull decision.
- Corruption tests (missing and altered objects), crash tests for the working-copy update.
- A timing test for SC-004 with the same release and debug bounds as features 05 and 06.

**Target Platform**: Server: macOS, Windows, Linux. `adapter-git` is not in `admin-client-crates`
and is not built for mobile (unchanged). `domain` and `application` changes build for every mobile
target.

**Project Type**: domain (repository values), application (ports, use cases, catalogue), adapter
`adapter-git` (extended), testkit (fakes, conformance, fixtures, test server), binary `whisper`
(two commands).

**Performance Goals**: SC-004: integrity of 5,000 commits and 10,000 files in under 30 s; a 1 MiB
read in under 50 ms at p95.

**Constraints**: credentials never leave the secrets store except into the HTTP request; no
repository filter, hook, attribute, or user/system Git configuration; branches only fast-forward;
`whisper integrity` writes nothing; no global state.

**Scale/Scope**: sites of up to 10,000 files and 5,000 commits per environment branch, up to 16
environments; files up to 16 MiB through reads.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: Git integrity is checked before use, rewritten history is refused, credentials stay in the secrets store, and no repository-controlled program runs. DX: two commands. No request-path work; startup cost bounded by SC-004. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Both ports are generic with an associated `Repository` type; `RemoteCredentials` is a generic parameter. No `dyn` in workspace code. Timing test for SC-004; benchmarks start with feature 10. |
| 3 | Crates added or changed, circle of each, edges inward | I | `domain` (domain); `application` (→ domain); `adapter-git` (adapter → application, domain); `testkit` (→ application, domain); `whisper` (binary → adapters). All edges inward. `adapter-git` does not depend on `adapter-secrets`: the token reaches it through `RemoteCredentials`, implemented in `application` over the `SecretsStore` port, and composed in the binary. |
| 4 | New `dyn` uses | II | None written in workspace code. `gix` takes its HTTP options and `configure_client` hook as trait objects; the adapter passes a concrete value and a closure, coerced implicitly, so the `allowlist` guardrail has nothing to match (as for `portable-pty` in feature 06). Recorded in the Dispatch Register. |
| 5 | New dependencies | III | Dependency Register. The `gix` network features need three reviewed `deny.toml` entries (research R2): a one-crate licence exception for `webpki-root-certs` (CDLA-Permissive-2.0) and skips for `hashbrown@0.14` and `windows-link@0.100`. The licence exception changes `docs/contributing/engineering-standards.md`'s licence section in the same change, as `deny.toml` requires. |
| 6 | Data stores | IV | N/A: Git is the system of record (X); no store is added. The working-copy record is a marker inside `.git`, rebuilt by the next pull. |
| 7 | Extension write paths | V | None added: this feature only reads and fetches. |
| 8 | No model on the request path | VI | Yes: no model code. |
| 9 | Trust boundaries and capabilities | IX | Remote content is untrusted: every object is hash-verified by `gix`, paths go through `RepositoryPath`, links are never followed or written as links, reads are size-bounded before allocation, and no filter, hook, attribute, or submodule is honoured. The token is read only through `read_secret` with `TrustedReader::GitRemote`, only on an authentication challenge, and is never put in a URL, configuration, or message. Extensions cannot reach `adapter-git` (dependency-graph guardrail). TLS uses the platform's trust store. |
| 10 | Content/configuration only through Git | X | Yes: this is X's read side. Integrity checks (X enforcement) are added; signer checks follow in feature 08. |
| 11 | Deterministic, no global mutable state | XI | Yes: no global TLS provider is installed (`reqwest`'s client is built per connection by `gix`), no environment-dependent Git configuration, and the pull decision is pure. |
| 12 | Administration local-first | XII | N/A for this feature: server commands. Opening, verification, and reads work offline. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.git.operation`, counter `whisper.git.operations`, histogram `whisper.git.duration` (research R13). `GitError` uses `thiserror` and maps to exit statuses; 66 is new and goes into `docs/contributing/observability.md`. |
| 14 | New `unsafe` | XIV | None in workspace code. |
| 15 | Pure logic, no panics, documented | XV | Yes: `CommitId`, `RepositoryPath`, reports, and the pull decision are pure; all I/O is in `adapter-git`. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. Two new ports plus `RemoteCredentials`, each with a `testkit` fake and a conformance suite run against the fake and `GixRepositories`. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. Failures are reached through the ports and real fixtures: corrupt objects, rewritten history, unreachable and refusing remotes, an untrusted certificate, interrupted working-copy updates (through `GixRepositories::interrupted`, a public constructor like `FileSecretsStore::interrupted`), and changed files. |
| 18 | Platforms and how each is built and tested | XVIII | `whisper` and `adapter-git` are tested on macOS, Windows, and Linux in CI, which already have `git`. `domain` and `application` keep building for the mobile targets. `aws-lc-sys` (rustls' crypto) builds from C on all three; the first CI run confirms Windows and Linux (research R3), and the Linux container check runs before the push. |
| 19 | Within core scope | Scope | Yes: Git is the system of record (X). |
| 20 | Quality targets affected | Targets | Startup (SC-004), integrity (SC-002, SC-003, SC-005), security (SC-006). |
| 21 | Merge gates switched on / not applicable | Gates | **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds (unchanged list), dependency graph, allowlists, source rules, deny (with R2's entries), audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (10), signer verification (08), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`adapter-git` building block: read side, ports); 06 (startup step 2 and a new "Pull" runtime scenario; security table); 07 (deployment: the repository's HTTPS token, `git` needed for local paths); 08.5 (integrity checks, fast-forward-only pulls, working-copy ownership); 09 (new AD-048 "Read Git through `gix` with our own working-copy writer; pulls only fast-forward"); 11 (TD-17 SSH remotes; TD-18 Bitbucket user name); 12 (glossary: environment branch, fast-forward, working-copy record). No diagram changes. |

## Spec amendments

- **FR-016b (amended in analysis, approved by the user):** before the site directory holds a
  repository, `whisper secret` accepts any valid environment name with `--environment` required, so
  the token for a private remote can be stored before the first clone; after a clone, an environment
  the new `site.toml` does not define gives a warning (research R4). This changes feature 06's
  environment check for that case only, through `SiteEnvironments`.

Research also resolved two points the spec left to planning, both within its wording:
- **Which branch the working copy holds after a clone:** the remote's default branch, which is also
  where `site.toml` is first read from (research R8). The spec's assumption that the working copy
  keeps the branch `whisper init` checked out still holds for existing repositories.
- **What a pull does to an edited working copy:** it refuses with exit 65 and names the files,
  rather than overwriting them (research R6). This follows FR-007 and User Story 2's treatment of
  edits as problems.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `CommitId`, `RepositoryPath`, `TreeEntry`, `EntryKind`, `EnvironmentHead`, `BranchUpdate`, `UpdateStatus`, `PullOutcome`, `WorkingCopyUpdate`, `IntegrityProblem`, `IntegrityReport`; `InvalidValue` additions | domain | public types | data-model.md |
| `SiteRepositories`, `SiteRepository`, `RemoteCredentials` | application | port traits | conformance suites in `testkit` |
| `SiteEnvironments`; `set_secret` and `site_environment` take it | application | public type and fns (changed) | data-model.md; feature 06 behaviour unchanged for `Defined` |
| `load_settings` | application | public fn | data-model.md: instance settings without `site.toml`, for a site with no repository yet |
| `open_or_clone`, `pull`, `decide`, `check_integrity`, `environment_head`, `list_environment`, `read_environment`, `SecretCredentials`, `GitError`, `READ_LIMIT` | application | use cases | data-model.md, contracts/library-api.md |
| `GIT_OPERATIONS`, `GIT_DURATION` | application | catalogue entries | research R13 |
| `GixRepositories` (+ `with_trusted_certificate`, `interrupted`), `GixRepository` | adapter-git | adapters | research R1–R9 |
| `FakeRepositories`, `FakeRepository`, `git::Fixture`, `git::HttpsServer`, `conformance::repository` | testkit | fakes / fixtures / conformance | port behavior |
| `whisper pull`, `whisper integrity`; `ExitStatus::NoInput` (66) | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `gix` 0.91 network features | adapter-git | Clone and fetch over HTTPS and local paths, object verification, connectivity, index | Already the workspace's Git library (feature 04); pure Rust; MIT OR Apache-2.0; advisories pass. 282 crates in `adapter-git`'s tree with the features on, many shared with `reqwest`'s existing use (research R1). |
| `reqwest` 0.13 (`blocking`, `rustls`) | adapter-git | Add a trusted root certificate to `gix`'s HTTP client | Already in the tree through `opentelemetry-otlp` and now `gix`; MIT OR Apache-2.0. Brings `rustls` 0.23 with `aws-lc-rs` (C build, audited AWS crypto) and `rustls-platform-verifier`. |
| `tiny_http` 0.12 (no features) | testkit (dev-only) | HTTP server in front of `git http-backend` | Small, maintained; MIT OR Apache-2.0; its TLS feature is not used (pins rustls 0.20). |
| `rcgen` 0.14 | testkit (dev-only) | Throwaway CA and server certificate | rustls project; MIT OR Apache-2.0. |
| `rustls` 0.23 | testkit (dev-only) | TLS front for the test server | Already in the tree (above). |

`deny.toml` changes (research R2): `exceptions` entry for `webpki-root-certs` /
CDLA-Permissive-2.0; `skip` entries for `hashbrown@0.14` and `windows-link@0.100`, each with its
reason and removal condition.

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `adapter-git` HTTP options | trait objects inside `gix` (`Box<dyn Any>`, `ConfigureClientFn`) | `gix`'s transport API takes them; the adapter passes a concrete struct and a closure, coerced implicitly | None needed: no trait-object type is written in workspace code |

No `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/007-git-repository-access/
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
│   ├── src/repository.rs, src/repository/{commit,path,report,pull}.rs
│   ├── src/configuration/invalid.rs                   # InvalidValue additions
│   └── tests/repository.rs, repository_properties.rs
├── application/
│   ├── src/configuration/load.rs                      # + load_settings
│   ├── src/secrets/use_cases.rs                       # SiteEnvironments
│   ├── src/repository.rs, src/repository/{ports,error,decide,use_cases,credentials}.rs
│   ├── src/telemetry/catalogue.rs                     # + GIT_OPERATIONS, GIT_DURATION
│   └── tests/repository.rs, repository_decide.rs, repository_telemetry.rs
├── adapter-git/
│   ├── Cargo.toml                                     # gix features, reqwest
│   ├── src/lib.rs, open.rs, remote.rs, branches.rs, working_copy.rs, verify.rs, read.rs
│   └── tests/initialize.rs, conformance.rs, clone.rs, pull.rs, https.rs, verify.rs, read.rs,
│             working_copy.rs, timing.rs
├── testkit/
│   ├── src/fakes/repository.rs, src/conformance/repository.rs, src/git.rs, src/git/{fixture,https}.rs
│   └── tests/repository_conformance.rs, git_fixture.rs
└── whisper/
    ├── src/cli.rs (pull, integrity), src/repository.rs, src/report.rs (NoInput), src/main.rs,
    │   src/secret.rs (no repository yet: any environment)
    └── tests/pull.rs, integrity.rs, secret.rs
docs/
├── usage.md                                            # whisper pull, whisper integrity
├── configuration.md                                    # repository: HTTPS token, SSH refused, local paths need git
├── secrets.md                                          # git.remote.token used by whisper pull
├── observability.md                                    # exit status 66; catalogue rows
├── engineering-standards.md                            # licence exception; gix features
└── arc42/05, 06, 07, 08, 09, 11, 12
Cargo.toml, deny.toml
```

**Structure Decision**: No new crate. `adapter-git` grows from repository creation to the full read
side, split into one module per concern. Every decision about what is accepted (fast-forward,
refusal, path rules, read limits) lives in `domain` and `application`, testable with fakes.

## Complexity Tracking

No violations: every Constitution Check row is answered without a deviation.
