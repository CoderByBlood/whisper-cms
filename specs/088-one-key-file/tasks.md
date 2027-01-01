# Tasks: One key file for secrets

**Input**: Design documents from `/specs/088-one-key-file/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY (Principles XVI and XVII). Every story has its contract tests, written before its implementation. Tests live in `crates/<crate>/tests/` or in doctests, never in `src/`.

**Organization**: By user story, in the order of their priority. R1 to R10 are the sections of [research.md](research.md).

## Phase 1: Setup

- [X] T001 Keep what has to stay readable: a store of format version 1 with a fixed key, made by the present program, as `crates/adapter-secrets/tests/fixtures/version-1.store`, with its key and its secrets named in `crates/adapter-secrets/tests/it/format.rs` (FR-014)
- [X] T002 `rustix` with its feature `process` in `Cargo.toml`, and as a dependency of `crates/adapter-secrets/Cargo.toml` on Unix only (Dependency Register)

---

## Phase 2: Foundational

**Purpose**: IDs, the lock as a value, and keys that belong to a store. Both ports change at once, so nothing else compiles before this is done

### Contract tests

- [X] T003 [P] `StoreId` in `crates/domain/tests/it/secrets.rs`: bytes there and back, and how it is shown (data-model.md, `StoreId`)
- [X] T004 [P] `KeySourceSettings::Standard` as the default in `crates/domain/tests/it/` and `crates/application/tests/it/secrets_settings.rs`: `key = "file"` with and without `key_file`, `"environment"`, nothing at all, and `key_file` with `"environment"` (data-model.md, `KeySourceSettings`; R7)
- [X] T005 [P] The suite of `SecretsStore` in `crates/testkit/src/conformance/secrets_store.rs`: `head` without a key, before and after the first `save`; `save` replaces in one step and keeps the old store when it fails; a second `lock` waits until the first is dropped; `new_id` gives another one each time; an altered ID gives `Damaged` (data-model.md, `StoreHead`; FR-005, FR-011)
- [X] T006 [P] The suites of `KeySource` in `crates/testkit/src/conformance/key_source.rs`: *makes keys* (`create` names its place once and overwrites nothing, `key` never makes one, `stage`, `pending`, and `promote` in one step, keys of two stores apart) and *of the operator* (`create` gives the supplied key and no place, `stage` is refused) (data-model.md, `NewKey`; FR-004, FR-006)

### Implementation

- [X] T007 `StoreId` in `crates/domain/src/secrets.rs` or its module (data-model.md, `StoreId`), and `KeySourceSettings` in `crates/domain/src/configuration/settings.rs` (data-model.md, `KeySourceSettings`)
- [X] T008 The two ports in `crates/application/src/secrets/ports.rs`, with `StoreHead` and `NewKey` (data-model.md, `StoreHead.id`, `StoreHead.check`, `NewKey.key`, `NewKey.place`; [library-api.md](contracts/library-api.md)), and the error `KeyFileForeign` in `crates/application/src/secrets/error.rs`
- [X] T009 The fakes `crates/testkit/src/fakes/{secrets_store,key_source}.rs`: with a lock, IDs that are counted, keys by ID, and a stop after a chosen step; `crates/testkit/tests/it/secrets_conformance.rs` runs the suites against them
- [X] T010 The use cases in `crates/application/src/secrets/use_cases.rs` on the new ports, with the same results, spans, and counters as today: everything that writes takes the lock first and then looks; `ready_store` takes the place of `existing_or_new_key`, also in `crates/application/src/certificates/automatic.rs` (R3)
- [X] T011 Format version 2 in `crates/adapter-secrets/src/format.rs`, and `head`, `lock`, `new_id`, and `save` in `crates/adapter-secrets/src/store.rs`; version 1 is read and never written (data-model.md, *Store file, version 2*; R2)
- [X] T012 `secrets.key` and `secrets.key_file` in `crates/application/src/configuration/validate.rs`, and as `whisper init` writes them in `crates/adapter-config/src/render.rs` (R7)

**Checkpoint**: The suites pass against the fakes and `FileSecretsStore`

---

## Phase 3: User Story 1 - The first secret makes its key (Priority: P1) 🎯 MVP

**Goal**: A key file of its own on every system, without any setting

**Independent Test**: [quickstart.md](quickstart.md), step 1

### Contract tests for User Story 1 (MANDATORY) ⚠️

- [X] T013 [P] [US1] `standard_keys_folder` in `crates/adapter-config/tests/it/location.rs`: each system, each variable set, empty, relative, and missing (R1)
- [X] T014 [P] [US1] `crates/adapter-secrets/tests/it/standard_keys.rs`, new: the suite *makes keys*; rights of file and folder; a file that is there already and holds no key stays as it is; no folder; a folder that cannot be written; a key that was made by one process is found by another; on Windows `icacls` itself shows that only the owner is left; `crates/adapter-secrets/tests/redaction.rs` also makes and changes a key of its own (FR-001 to FR-004)
- [X] T015 [P] [US1] `set_secret` and `keep_certificate` in `crates/application/tests/it/{secrets,keep_certificate}.rs`: the place is given once, and never when the key is the operator's; no key is made while a store exists; no store without a key that was kept; the new outcome `key_file_foreign` in `crates/application/tests/secrets_telemetry.rs` (FR-003, FR-004)
- [X] T016 [P] [US1] `crates/whisper/tests/it/secret.rs` and `serve_automatic.rs`: the words of [cli.md](contracts/cli.md) for the first and the second secret, for a missing key, and for a user without a home folder; two sites have two keys; a server finds the key of `secret set`; the log of `serve` names a key that it made; no output holds a key (SC-001, FR-015)

### Implementation for User Story 1

- [X] T017 [US1] `standard_keys_folder` in `crates/adapter-config/src/location.rs`, beside the place of the settings
- [X] T018 [US1] `StandardKeys` in the new `crates/adapter-secrets/src/keys/standard.rs`, and `AnyKeySource::Standard` in `crates/adapter-secrets/src/keys.rs`: files are synced, and their folder too (data-model.md, *Files*)
- [X] T019 [US1] Windows: the new `crates/adapter-secrets/src/keys/windows_rights.rs` asks `whoami` and `icacls` by their full path, and only makes files here: it leaves only the owner before the key is written; the folder of these programs is a parameter, so that tests can give one without them (R6, FR-002)
- [X] T020 [US1] `key_source`, `set`, and the exit statuses in `crates/whisper/src/secret.rs`, and the warning of a server in `crates/whisper/src/certificate.rs`

**Checkpoint**: A new site keeps secrets on each system without a setting

---

## Phase 4: User Story 2 - The site's folder can move (Priority: P1)

**Goal**: The key is found by the store's ID

**Independent Test**: quickstart.md, step 2

### Contract tests for User Story 2 (MANDATORY) ⚠️

- [X] T021 [P] [US2] `crates/whisper/tests/it/secret.rs`: a folder that was moved, a new site at the old place, and store and key brought to another home folder (SC-002)
- [X] T022 [P] [US2] `crates/adapter-secrets/tests/it/{format,tamper}.rs`: every byte of the head altered, the ID of another store, and a store of version 2 cut short at every length; each is refused (FR-005)

### Implementation for User Story 2

- [X] T023 [US2] What T021 and T022 find in `crates/adapter-secrets/src/{format,store}.rs`; nothing in the program uses the path of the site's folder for a key any more

---

## Phase 5: User Story 6 - Two known weaknesses are closed (Priority: P1)

**Goal**: `main` and pull requests pass again

**Independent Test**: quickstart.md, steps 7 and 8

### Contract tests for User Story 6 (MANDATORY) ⚠️

- [X] T024 [P] [US6] `crates/adapter-markup/tests/it/attacks.rs`: a permitted `style` with 10 to 1,000 brackets of each kind within each other, with and without a name before them, in content and in an insertion, ends without a crash; seen to fail with `ammonia` 4.2.7 first (SC-007, FR-017)
- [X] T025 [P] [US6] `crates/adapter-markup/tests/it/markdown.rs`: `rgb()`, `calc()`, `min()`, and gradients stay as they were; what becomes of `var()` and of what follows it (FR-019)

### Implementation for User Story 6

- [X] T026 [US6] `ammonia` at least 4.2.9 in `Cargo.toml`, and `Cargo.lock`; compare the HTML of the published examples with before (`crates/adapter-markup/tests/it/schema_version.rs`)
- [X] T027 [US6] Remove `PlatformKeys`, `SERVICE`, `crates/adapter-secrets/src/keys/{apple,linux,windows,unsupported}.rs`, `crates/adapter-secrets/tests/it/platform_keys.rs`, and the four libraries from `Cargo.toml` and `crates/adapter-secrets/Cargo.toml` (FR-007, R8)
- [X] T028 [US6] Remove `zruntime` from `deny.toml`, and every other exception that no longer applies; `deny` and `audit` pass without an exemption (SC-006, FR-018)
- [X] T029 [P] [US6] Remove GNOME Keyring and the D-Bus session from `.github/actions/check/action.yml` and `.github/workflows/scheduled.yml`, so that the same step runs on every system (SC-005)

---

## Phase 6: User Story 3 - The operator supplies the key (Priority: P2)

**Goal**: Accept what Kubernetes mounts, and refuse what everybody can read

**Independent Test**: Each owner and mode of R5

### Contract tests for User Story 3 (MANDATORY) ⚠️

- [X] T030 [P] [US3] The rule of R5 as a pure function in the new `crates/adapter-secrets/tests/it/rights.rs`: every mode from 0000 to 0777 for a file of this user, of `root`, and of another user, and for a server that is `root` itself (FR-008)
- [X] T031 [P] [US3] `windows_rights` in `crates/adapter-secrets/tests/it/rights.rs`, on every system: lists of rights with the owner, `SYSTEM`, administrators, everyone, inherited rights, rights that deny, none at all, and text that is no list; on Windows also real files, with and without the programs of R6 (FR-009)
- [X] T032 [P] [US3] Key files in `crates/adapter-secrets/tests/it/conformance.rs` and `crates/whisper/tests/it/secret.rs`: modes that this user can make, through links as Kubernetes has them, one that leads into the site's folder, the standard place within the site's folder, and a file by path that does not exist (FR-006, FR-010; [cli.md](contracts/cli.md))

### Implementation for User Story 3

- [X] T033 [US3] Who owns a key file and who may read it, from the open file, in the new `crates/adapter-secrets/src/keys/rights.rs`; `FileKey` and `StandardKeys` use it; on Windows `windows_rights` judges what `icacls /save` gives, in `crates/adapter-secrets/src/keys/windows_rights.rs`, and others who can read, or an answer that cannot be read, give a warning (FR-008, FR-009). The key of a certificate in `crates/adapter-secrets/src/pem.rs` keeps its own rule (R5, R6)
- [X] T034 [US3] The warning for a key within the site's folder in `crates/adapter-secrets/src/keys.rs`, by the real path of both; a path that says so plainly stays refused in `crates/domain/src/configuration/settings.rs` (FR-010)

---

## Phase 7: User Story 4 - A change of the key survives a crash (Priority: P2)

**Goal**: No crash and no second command loses a key

**Independent Test**: quickstart.md, steps 3 and 6

### Contract tests for User Story 4 (MANDATORY) ⚠️

- [X] T035 [P] [US4] `crates/application/tests/it/secrets.rs`: a stop after each step of making and of changing a key (R3, R4), then each use case; only the pending key is left; the pending key does not fit either; a reader that cannot take the lock still reads with the pending key; a re-key between the two looks of a reader (FR-012)
- [X] T036 [P] [US4] `crates/adapter-secrets/tests/it/standard_keys.rs`: the same steps with real files, and a program that is ended while it changes keys (SC-003)
- [X] T037 [P] [US4] `crates/whisper/tests/it/secret.rs`: ten first commands at once leave ten secrets and one key that opens the store (FR-011); the 100 tries of SC-004 with threads and real files in `crates/adapter-secrets/tests/it/standard_keys.rs`
- [X] T038 [P] [US4] `secret rekey` in `crates/whisper/tests/it/secret.rs`: its words, the old key no longer opens the store, one file is left, a copy of the site's folder no longer opens and is told why, a key of the operator as today, and `--new-key-file` for a store whose key is in the standard place (FR-013; [cli.md](contracts/cli.md))

### Implementation for User Story 4

- [X] T039 [US4] `rekey` and the search for the key that fits in `crates/application/src/secrets/use_cases.rs` (R3, R4)
- [X] T040 [US4] `stage` and `promote` in `crates/adapter-secrets/src/keys/standard.rs`: written beside, synced, renamed
- [X] T041 [US4] The words of `secret rekey` in `crates/whisper/src/secret.rs`

---

## Phase 8: User Story 5 - Clear words for whoever has an old store (Priority: P3)

**Goal**: Nobody is left with an unexplained error

**Independent Test**: quickstart.md, step 5

### Contract tests for User Story 5 (MANDATORY) ⚠️

- [X] T042 [P] [US5] `"platform"` in `crates/application/tests/it/secrets_settings.rs` and `crates/whisper/tests/it/secret.rs`: refused with file, line, column, and what to do (FR-007)
- [X] T043 [P] [US5] The store of T001 in `crates/whisper/tests/it/secret.rs`: without a key it is told where the key may be; with its key from a file and from the variable it opens, and has an ID after the next change (FR-014)

### Implementation for User Story 5

- [X] T044 [US5] The refusal in `crates/application/src/configuration/validate.rs`, and the words for a store without an ID in `crates/adapter-secrets/src/keys/standard.rs`

---

## Phase 9: Documents, and verification

- [X] T045 [P] `docs/guide/secrets.md`: where the key is on each system, backups, a copy of a site, Kubernetes with `fsGroup` and `defaultMode: 0440`, Windows, what the key does not protect, and the statuses; the key settings in `docs/guide/configuration.md`, and the start of a server in `docs/guide/https.md` (FR-016)
- [X] T046 [P] What cleaning a `style` leaves out in `docs/guide/content.md` and at `[html]` in `docs/guide/configuration.md` (FR-019)
- [X] T047 [P] `docs/contributing/engineering-standards.md` (Android, exceptions, `adapter-secrets`, CI), `CONTRIBUTING.md`, and `docs/changelog.md`; no rule stops being enforced
- [X] T048 [P] arc42 05, 07, 08, 09 (AD-191, and AD-047 points to it), 11 (TD-16 settled, TD-39 only for certificates, and the new debt), and 12
- [X] T049 Remove what no contract reaches any more, and search the whole repository for `platform` keys, Keychain, Credential Manager, and Secret Service
- [X] T050 Steps 1 to 7 of quickstart.md on this Mac, with a home folder of their own; step 8 is what the checks on Linux do after T029
- [X] T051 The reference tests of `crates/adapter-secrets/tests/it/reference.rs`, as the ports change, by name with `cargo xtask reference`; and the builds for Windows as far as this Mac can check them
- [X] T052 The fast local checks: `cargo llvm-cov clean --workspace`, then `cargo xtask check --except performance benchmarks`, with 100 % coverage of what this system can run

---

## Dependencies & Execution Order

- Phase 1, then phase 2; both block everything, apart from T024 to T026, which depend on nothing.
- US1 comes before US2, US3, US4, and US5, as they use its key file. T019 makes files on Windows, and T033 reads their rights.
- T027 needs US1; T028 needs T026 and T027; T029 needs T027.
- Within a story: tests, which fail first; then `domain`, `application`, adapters, `whisper`.
- Phase 9 comes last. T045 to T048 can run together.

## Parallel Example: User Story 3

```bash
Task: "The rule of R5 for every mode in crates/adapter-secrets/tests/it/rights.rs"   # T030, then T031 in the same file
Task: "Key files in crates/adapter-secrets/tests/it/conformance.rs and crates/whisper/tests/it/secret.rs"   # T032
```

## Implementation Strategy

1. Phases 1 and 2, then US1: a working key file everywhere.
2. US2 and US6: the repository's checks pass again.
3. US3, US4, US5, then documents and checks. Everything is one pull request.
