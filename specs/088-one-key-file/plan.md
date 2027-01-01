# Implementation Plan: One key file for secrets

**Branch**: `088-one-key-file` | **Date**: 2027-01-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/088-one-key-file/spec.md`

## Summary

The key of the secrets store is a file in the user's own data folder, on every system, named after a permanent ID in the head of the store. The store's port gives a lock as a value, and every choice, making, and change of a key happens while it is held. The key stores of the systems go with their four libraries, which also settles the advisory on `zbus`. `ammonia` 4.2.9 settles the other one.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV)

**Primary Dependencies**: Fewer: see the Dependency Register

**Storage**: The secrets store (authoritative, one server), format version 2; its key file beside the user's data

**Testing**: Contract tests and the suites of `testkit`; crash tests at each step; a property test of the rights; 100 % coverage merged across platforms

**Target Platform**: Server and authoring on macOS, Windows, Linux. Builds for Android and iOS as before

**Project Type**: `domain`, `application`, `adapter-secrets`, `adapter-config`, `adapter-markup`, `testkit`, `whisper`

**Performance Goals**: Start under 1 s stays; the key is read once. On Windows, looking at its rights takes about 0.1 s

**Constraints**: Offline; no service of the system; no `unsafe`

**Scale/Scope**: One store of up to 1,024 secrets for each instance

## Constitution Check

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **Safety**: no key is lost by a move, a crash, or two commands at once, and two known weaknesses go. On a desktop, the user's account and the disk's encryption protect the key in place of the system's key store, as the user decided on 2026-12-29; on a server without a desktop, nothing protected it before either. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Static dispatch; the lock is a plain value. Nothing on the path of a request. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. `StoreId` and the settings in `domain`; ports and use cases in `application`; files and rights in `adapter-secrets`; the folder in `adapter-config`; wiring in `whisper`. No new edge. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | One direct one that the workspace has already; four go. See the register. |
| 6 | Data stores | IV | See the register: a new format version, same engine and owner. |
| 7 | The server creates only operational data | V | Yes: only its own store and key. |
| 8 | No model on the request path | VI | Yes. |
| 9 | Trust boundaries and capabilities | IX | Extensions have no way to the store or its key, as before. Keys appear in no output. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes. Local settings are validated; `"platform"` is refused. |
| 11 | Deterministic, no global mutable state | XI | Yes. |
| 12 | Administration local-first | XII | Yes: no network, and no desktop session any more. |
| 13 | Tracing, typed errors, containment | XIII | Yes: the span and counter of each operation stay; one new error. |
| 14 | New `unsafe` | XIV | None. On Windows, its own programs are asked instead (R6). |
| 15 | Pure logic, no panics, documented | XV | Yes: the judgement of rights is pure, for both kinds of systems. |
| 16 | Contracts and their tests | XVI | Below. Both ports change, with their fakes and suites. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. The parts for Windows are run on GitHub's Windows machines. |
| 18 | Platforms | XVIII | The same code everywhere but for the rights of files. CI runs the same tests on all three, without a key service. |
| 19 | Within core scope | Scope | Yes: a primitive of the core. |
| 20 | Quality targets | Targets | Startup: unchanged on macOS and Linux. |
| 21 | Merge gates | Gates | All present gates apply; `deny` and `audit` pass again. None new. |
| 22 | arc42 | Docs | 05, 07, 08, 09, 11, 12. No diagram changes. |

## Contracts

Details: [library](contracts/library-api.md), [what operators see](contracts/cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `StoreId` | domain | public type, new | The permanent name of a store |
| `KeySourceSettings` | domain | public type, changed | `Standard` in place of `Platform` |
| `SecretsStore` | application | port, changed | Lock as a value, head, load, save |
| `KeySource` | application | port, changed | Each key belongs to a store's ID |
| `ready_store` | application | use case, new | A store and a key that opens it |
| `set_secret`, `keep_certificate` | application | use cases, changed | Say where a new key is |
| `StandardKeys`, `windows_rights` | adapter-secrets | public, new | Keys in the standard place; who may read a file |
| `standard_keys_folder` | adapter-config | public fn, new | The folder on each system |
| `whisper secret`, `whisper serve`, `whisper init` | whisper | CLI | New words; status codes as before |
| `InsertionMarkup::snippet`, cleaning of content | adapter-markup | port, repaired | No crash on styles |

## Dependency Register

| Crate | Used by | Purpose | Why this crate |
| ----- | ------- | ------- | -------------- |
| `rustix` (in the workspace already) | `adapter-secrets`, Unix only | The user this program runs as | `adapter-sandbox` uses it already; `std` has no such function |
| `ammonia` 4.2.9 | `adapter-markup` | As before | Repairs RUSTSEC-2026-0756 |
| *Gone*: `secret-service`, `security-framework`, `keyring-core`, `windows-native-keyring-store` | `adapter-secrets` | The systems' key stores | With them `zbus` (RUSTSEC-2026-0752), both `zruntime`, and an exception in `deny.toml` |

## Data Store Register

| Store | Class | Engine, and why | Owner | Backup or rebuild |
| ----- | ----- | --------------- | ----- | ----------------- |
| Secrets store (format 2) | Authoritative | One sealed file, as before (AD-047) | `adapter-secrets` | Copy `secrets/store`, and the key file apart from it |

## New decisions, risks, and debt (arc42 09 and 11)

- **AD-191**: One key file on every system, found by the store's ID. Replaces what AD-047 says of the key.
- **TD-16** (no key store on Android) is settled. **TD-39** stays for the key of a certificate alone.
- **New debt**: The form of `icacls /save` is not documented by Microsoft; if it changes, Windows warns instead of judging.

## Project Structure

### Documentation (this feature)

```text
specs/088-one-key-file/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── contracts/           # library-api.md, cli.md
├── checklists/
└── tasks.md             # by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/secrets*, configuration/settings.rs
├── application/src/secrets/{ports,use_cases,error}.rs, certificates/automatic.rs, configuration/validate.rs
├── testkit/src/{fakes,conformance}/{key_source,secrets_store}.rs
├── adapter-secrets/src/{format,store,keys}.rs, keys/{standard,rights}.rs   # keys/{apple,linux,windows,unsupported}.rs go
├── adapter-config/src/{location,render}.rs
├── adapter-markup/                                                       # the new version, and tests
└── whisper/src/{secret,certificate,make}.rs
.github/actions/check/action.yml, .github/workflows/scheduled.yml, deny.toml, Cargo.toml
docs/guide/{secrets,configuration,https}.md, docs/contributing/engineering-standards.md, CONTRIBUTING.md, docs/changelog.md, docs/arc42/
```

**Structure Decision**: No new crate and no new edge. The rights of files are a module of `adapter-secrets`, pure but for the calls that fetch them.

## Complexity Tracking

None.
