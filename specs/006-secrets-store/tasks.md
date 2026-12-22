---

description: "Tasks for feature 006: secrets store"
---

# Tasks: Secrets Store

**Input**: Design documents from `/specs/006-secrets-store/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US5 in spec.md), in priority order: US1 and
US4 (P1), US2 and US3 (P2), US5 (P3). The domain secret types, both ports, their fakes and
conformance suites, `SecretsError`, and the `[secrets]` settings are foundational, because every
story uses them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/` directory or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option` and never
  use `unwrap`, `expect`, `panic!` or indexing.
- **Target `cfg`:**
  - `domain` and `application` have none, tests included (`source-rules`).
  - `adapter-secrets` selects each platform's key store by target in `src/keys/`.
  - Platform tests use `#[cfg]` only on the test functions that need a specific platform.
- **Coverage:**
  - Generic functions stay free of branches; decisions live in non-generic functions.
  - A generic function must run every path in one instantiation, because llvm-cov scores a
    generic by its best-covered instantiation (feature 05 lesson).
  - Library errors that cannot be provoked are not given their own arms: platform-store failures
    map through one function to `KeyUnavailable` or `Io`.
- **`whisper` tests:** run the process with the `tests/support/site.rs` sandbox.
- **Rustdoc:** every public item states its behavior, errors and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`; the rule lives there and is
  not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies, the new crate, and guardrails

- [x] T001 Add to `[workspace.dependencies]` in `Cargo.toml`:
  - the crates: `zeroize = "1"`, `chacha20poly1305 = { version = "0.11", default-features = false, features = ["alloc", "getrandom"] }`, `security-framework = { version = "3", default-features = false }`, `keyring-core = "1"`, `windows-native-keyring-store = "1"`, `secret-service = { version = "6", features = ["crypto-rust"] }`, and `rpassword = "7"` (plan Dependency Register, research R1, R6, R10);
  - the new crate `crates/adapter-secrets/`:
    - `Cargo.toml` with the workspace lints;
    - dependencies `application`, `domain`, `chacha20poly1305`, `sha2`, `tempfile`, `zeroize`, `tracing`, `thiserror`;
    - platform dependencies by target: `security-framework` for `target_vendor = "apple"`, `keyring-core` and `windows-native-keyring-store` for `windows`, and `secret-service` for Linux but not Android;
    - dev-dependencies `testkit`, `proptest`, `tempfile`;
    - `src/lib.rs` with crate docs;
  - the edges: add `zeroize` to `crates/domain/Cargo.toml`, and `adapter-secrets` and `rpassword` to `crates/whisper/Cargo.toml`;
  - the mobile builds: add `adapter-secrets` to `admin-client-crates`.
- [x] T002 Run `cargo xtask check --only deny`, `--only audit`, `--only dependency-graph` and `--only mobile`, and add any `deny.toml` skip they need, each with a reason. Confirm that `adapter-secrets` builds for every mobile target (research R6).
- [x] T003 [P] Give Linux CI a Secret Service in `.github/workflows/ci.yml`: install `gnome-keyring` and `dbus-x11`, then run `cargo xtask check` inside `dbus-run-session` after unlocking a default keyring with an empty password. macOS and Windows are unchanged (research R7).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Domain types, ports, fakes, conformance suites, errors, and settings used by every story

- [x] T004 [P] Write contract tests in `crates/domain/tests/secrets.rs` and doctests for:
  - `data-model.md SecretName`: every rule, with errors that never contain the text;
  - `data-model.md SecretValue`: the size bounds, every text form is `[redacted]`, and `expose`;
  - `data-model.md ProtectionKey`: hexadecimal parsing in either case, bad lengths and characters refused without echo, `to_hex` round trip, redaction;
  - `data-model.md KeyCheck`: fixed for a key, different for another key, and `matches`;
  - `data-model.md Secrets`: `get` with no fallback to another environment, `set` replacing a value and stamping the time, `remove`, `records` order, and the 1,024-entry limit (`TooManySecrets`);
  - `data-model.md SecretRecord`;
  - `compile_fail` doctests: `SecretValue` and `ProtectionKey` cannot be cloned, compared or serialized.
- [x] T005 Implement `domain::secrets` in `crates/domain/src/secrets.rs` and `crates/domain/src/secrets/{name,value,key,collection}.rs`:
  - `data-model.md SecretName`, `data-model.md SecretValue`, `data-model.md ProtectionKey`, `data-model.md KeyCheck`, `data-model.md SecretRecord` and `data-model.md Secrets`, using `zeroize::Zeroizing` and `Sensitive`;
  - the `InvalidValue` variants `SecretName`, `SecretValueSize`, `ProtectionKeyText` and `TooManySecrets` in `crates/domain/src/configuration/invalid.rs`;
  - re-exports from `crates/domain/src/lib.rs` (contracts/library-api.md `domain::secrets`).
- [x] T006 [P] Define the ports and errors:
  - `KeySource`, `SecretsStore`, `TrustedReader` and `SecretsError` (with `exit_status()` per `data-model.md SecretsError`) in `crates/application/src/secrets.rs` and `crates/application/src/secrets/{ports,error}.rs`, re-exported from `crates/application/src/lib.rs`;
  - `SECRETS_OPERATIONS` in `crates/application/src/telemetry/catalogue.rs` (research R11).
- [x] T007 [P] Write contract tests in `crates/application/tests/configuration.rs` for the new local settings:
  - `data-model.md Settings.secrets.key`: its default and its three values; any other value is `invalid-value`;
  - `data-model.md Settings.secrets.key_file`: required when `key = "file"`, and refused inside the site directory;
  - `data-model.md Application.KeySourceSettings`: one variant per key source;
  - `InstanceSettings::secrets()` returns the right `KeySourceSettings`;
  - the docs-sync test in `crates/application/tests/configuration_docs.rs` keeps passing once `docs/guide/configuration.md` gains the rows (T037).
- [x] T008 Add `data-model.md Settings.secrets.key` and `data-model.md Settings.secrets.key_file` to `SETTINGS_SCHEMA` in `crates/application/src/configuration/schema.rs`, validate them in `crates/application/src/configuration/validate.rs`, and add `KeySourceSettings` and `InstanceSettings::secrets()` in `crates/domain/src/configuration/settings.rs`.
- [x] T009 [P] Implement the fakes and conformance suites:
  - the conformance suites `crates/testkit/src/conformance/secrets_store.rs` and `crates/testkit/src/conformance/key_source.rs` (contracts/library-api.md `testkit`);
  - `FakeSecretsStore` in `crates/testkit/src/fakes/secrets_store.rs`, which keeps the sealing key with the set and can be told to fail a step;
  - `FakeKeySource` in `crates/testkit/src/fakes/key_source.rs`, with current and pending keys and a switch that makes it unavailable.
- [x] T010 Run both suites against the fakes in `crates/testkit/tests/secrets_conformance.rs`, plus implementations that break each rule, which the suites must reject.

**Checkpoint**: domain types, ports, fakes, and settings ready.

---

## Phase 3: User Story 1 — Store a credential so the instance can use it (Priority: P1) 🎯 MVP

**Goal**: an operator stores a secret; a trusted component reads it back by name; it survives restarts.

**Independent Test**: `whisper secret set` a value; the store file does not contain it; `read_secret` returns it in a new process.

### Tests for User Story 1 ⚠️

- [x] T011 [P] [US1] Write tests in `crates/application/tests/secrets.rs` with the fakes and `FakeMetrics`:
  - `set_secret` then `read_secret` round-trips;
  - `set_secret` creates the key on first use (`key_or_create`);
  - `read_secret` of an absent name is `Missing { environment, name }` (FR-014);
  - the reader is recorded;
  - `SECRETS_OPERATIONS` is recorded with `operation` and `outcome`.
- [x] T012 [P] [US1] Write `crates/adapter-secrets/tests/format.rs`:
  - encoding round trips through the public store, for 0, 1 and 1,024 entries, and for values of 1 byte and 64 KiB (`data-model.md` Store file);
  - the file holds no value or name in readable form;
  - a second write uses a new nonce.
- [x] T013 [P] [US1] Write `crates/adapter-secrets/tests/conformance.rs`, running both `testkit` suites:
  - `SecretsStore` against `FileSecretsStore` in a temporary directory;
  - `KeySource` against `FileKey`, `EnvironmentKey`, `PlatformKeys` with a per-run service name (research R7), and `AnyKeySource` wrapping each;
  - on Unix, `FileKey` refuses a key file with group or other permission bits as `KeyFileExposed` (`data-model.md Settings.secrets.key_file`).
- [x] T014 [P] [US1] Write `crates/adapter-secrets/tests/platform_keys.rs`:
  - on the host platform, `PlatformKeys` creates a key, a second instance in a new process finds the same key, `stage`/`pending`/`promote` behave as the contract says, and every entry is removed at the end;
  - the Android module (`unsupported.rs`) is built by the mobile gate but not run until device tests arrive with feature 41 (TD-16).
- [x] T015 [P] [US1] Write `crates/whisper/tests/secret.rs`:
  - `whisper secret set NAME` with the value piped on standard input prints `stored NAME for ENV` and exits 0;
  - the value reaches the store: with `secrets.key = "environment"` and a known `WHISPER_SECRETS_KEY`, the test opens the store through `adapter-secrets` (a dev-dependency of `whisper`) and reads the value back;
  - `set` with no `--environment` works on a one-environment site;
  - `set` run in a pseudo-terminal (`portable-pty`: a pty on Unix, ConPTY on Windows) prompts on standard error, does not echo what is typed, and stores the value (SC-004); this covers the prompt branch on every platform. (First written with `script` on Unix only; changed after Windows CI showed the prompt uncovered there.);
  - the store is written under `<site directory>/secrets/`, nothing under `<site directory>/repository/` or in the settings file changes, and `git status` in the repository stays clean (FR-002);
  - there is no option that takes a value (contracts/whisper-cli.md).

### Implementation for User Story 1

- [x] T016 [US1] Implement `set_secret` and `read_secret`, with the shared open step that retries the pending key on `WrongKey` and then promotes it (`data-model.md` Re-key), in `crates/application/src/secrets/use_cases.rs`. Add the `whisper.secrets.operation` span and the metric.
- [x] T017 [US1] Implement the format and the store:
  - the codec in `crates/adapter-secrets/src/format.rs` (research R1, R2; `data-model.md` Store file);
  - `FileSecretsStore` in `crates/adapter-secrets/src/store.rs`: lock, temporary file, `sync_all`, rename, directory sync on Unix, modes `0700` and `0600` (research R3, R4), and `Interruption` for crash tests (contracts/library-api.md);
  - every plaintext buffer (the encoded body before sealing, the decrypted body) is `Zeroizing` (FR-017).
- [x] T018 [US1] Implement the key sources:
  - `FileKey` (with the permission check of `data-model.md Settings.secrets.key_file`), `EnvironmentKey`, `AnyKeySource` and `write_new_key` in `crates/adapter-secrets/src/keys.rs`;
  - `PlatformKeys` with `crates/adapter-secrets/src/keys/{apple,windows,linux,unsupported}.rs`, using explicit `keyring-core` stores and no global state (research R5, R6).
- [x] T019 [US1] Add `whisper secret set` in `crates/whisper/src/cli.rs` and `crates/whisper/src/secret.rs`:
  - it finds the instance as `validate` does, loads the configuration, and builds `AnyKeySource` from `InstanceSettings::secrets()` and `WHISPER_SECRETS_KEY`;
  - it reads the value from standard input, or from an `rpassword` prompt when standard input is a terminal;
  - it passes `jiff::Timestamp::now()` as the time.

**Checkpoint**: credentials can be stored and read by trusted components.

---

## Phase 4: User Story 4 — Secrets never reach extensions or leave the trusted core (Priority: P1)

**Goal**: no value appears in any output, telemetry, error, or file in readable form, and nothing outside the trusted list can read one.

**Independent Test**: the redaction sweep over every operation and failure finds no value anywhere.

### Tests for User Story 4 ⚠️

- [x] T020 [P] [US4] Write `crates/adapter-secrets/tests/redaction.rs` (SC-001):
  - run every operation and every failure through the use cases with the real adapters and a captured `tracing` subscriber and `FakeMetrics`;
  - assert that no value appears in any event, span field, metric label, error `Display` or `Debug`, or store file;
  - assert that each operation opened one `whisper.secrets.operation` span carrying its operation and outcome (FR-019).
- [x] T021 [P] [US4] Extend `crates/whisper/tests/secret.rs` with the process-level sweep: run every subcommand and failure, then search standard output, standard error and the exported telemetry from the test collector (feature 03) for the values.
- [x] T022 [P] [US4] Extend `crates/xtask/tests/dependency_graph.rs`:
  - a fixture where an adapter depends on `adapter-secrets` is refused, which documents FR-016's structural guarantee (research R8);
  - add a sentence to `docs/contributing/engineering-standards.md` naming the guarantee.

### Implementation for User Story 4

- [x] T023 [US4] Review every `SecretsError` message, span field and event in `crates/application/src/secrets/` and `crates/adapter-secrets/src/` until T020–T021 pass. Values are only ever reached through `expose()`, and each `expose()` call site carries a comment saying why.

**Checkpoint**: values provably stay inside the trusted core.

---

## Phase 5: User Story 2 — See and manage what is stored without revealing it (Priority: P2)

**Goal**: list, rotate, and remove secrets, never showing a value.

**Independent Test**: add three secrets, list them, replace one, remove one, list again.

### Tests for User Story 2 ⚠️

- [x] T024 [P] [US2] Extend `crates/application/tests/secrets.rs`:
  - `list_secrets` returns records sorted by name and then environment, and is empty when no store exists, even with no key;
  - `set_secret` on an existing name replaces the value and the time, and the old value is gone;
  - `remove_secret` removes the secret, or reports `Missing` when it isn't stored;
  - a failing store step leaves the store unchanged (FR-005).
- [x] T025 [P] [US2] Write `crates/adapter-secrets/tests/store.rs`:
  - two concurrent updates from two threads and from two processes are both applied (research R3);
  - a group- or world-readable store logs a `warn` on Unix (FR-008).
- [x] T026 [P] [US2] Extend `crates/whisper/tests/secret.rs` for `list`:
  - the human table, `no secrets`, and the `--format json` shape, with no value, length, or hash of a value in either (FR-011);
  - `remove` output, and exit 65 when the secret isn't stored;
  - a replaced value is the one read back.

### Implementation for User Story 2

- [x] T027 [US2] Implement `list_secrets` and `remove_secret` in `crates/application/src/secrets/use_cases.rs`.
- [x] T028 [US2] Add `whisper secret list` and `remove` in `crates/whisper/src/cli.rs` and `crates/whisper/src/secret.rs` (contracts/whisper-cli.md).

**Checkpoint**: secrets can be managed without revealing them.

---

## Phase 6: User Story 3 — Keep secrets apart by environment (Priority: P2)

**Goal**: each secret belongs to one site environment; reads never cross environments.

**Independent Test**: `model.key` set for production and staging; each read returns its own; a production-only secret is `Missing` for staging.

### Tests for User Story 3 ⚠️

- [x] T029 [P] [US3] Extend `crates/application/tests/secrets.rs`:
  - `set_secret` for an environment the site doesn't define is `UnknownEnvironment`, naming the defined ones;
  - reads never fall back to another environment (SC-005), as a property test over random sets of environments and names in `crates/application/tests/secrets_properties.rs`.
- [x] T030 [P] [US3] Extend `crates/whisper/tests/secret.rs`:
  - `--environment` is required when the site has more than one environment (exit 2, naming them);
  - an unknown environment exits 2;
  - the same name in two environments holds two values.

### Implementation for User Story 3

- [x] T031 [US3] Add the environment checks to `set_secret` and the `--environment` resolution to `crates/whisper/src/secret.rs`, taking the environments from the loaded `SiteConfiguration`.

**Checkpoint**: environments are isolated.

---

## Phase 7: User Story 5 — Know at once when the store cannot be opened (Priority: P3)

**Goal**: a missing key, a wrong key, an altered store, and an unsupported version are each refused with their own message and status before any secret is used; re-keying is safe.

**Independent Test**: change one byte, use a wrong key, remove the key, bump the version: four distinct refusals.

### Tests for User Story 5 ⚠️

- [x] T032 [P] [US5] Write `crates/adapter-secrets/tests/tamper.rs` (SC-002):
  - changing each byte of a small store, header included, one at a time, makes `load` fail; a header change gives `WrongKey` or `UnsupportedVersion` as appropriate, and any other change gives `Damaged`;
  - a wrong key gives `WrongKey`;
  - a version above 1 gives `UnsupportedVersion`;
  - a truncated or oversized file gives `Damaged`.
- [x] T033 [P] [US5] Write `crates/adapter-secrets/tests/crash.rs` (SC-006, FR-005):
  - with `FileSecretsStore::interrupted`, stop an update after each `Interruption` step (temporary file written, synced, renamed);
  - after each stop, the store opens with the old or the new contents;
  - the restore case: a copied store opens elsewhere with the same key (Principle IV, research R12).
- [x] T034 [P] [US5] Extend `crates/application/tests/secrets.rs` for `rekey`:
  - with a new key, the old key afterwards is `WrongKey`;
  - with none, the platform flow stages, re-seals and promotes;
  - an interrupted re-key (staged and re-sealed, not promoted) is completed by the next open;
  - a file or environment source with no new key is a usage error.
- [x] T035 [P] [US5] Extend `crates/whisper/tests/secret.rs`:
  - exit 65 for an altered store, 77 for a wrong key, 69 for an unavailable key, and 78 for a malformed key or bad `[secrets]` settings;
  - `rekey` with and without `--new-key-file`;
  - `new-key` creates an owner-only file, and exits 73 when the file exists.

### Implementation for User Story 5

- [x] T036 [US5] Implement `rekey` in `crates/application/src/secrets/use_cases.rs`, and `rekey` and `new-key` in `crates/whisper/src/secret.rs`. Map every `SecretsError` to its exit status in `crates/whisper/src/main.rs` (`data-model.md SecretsError`).

**Checkpoint**: every failure is clear and safe; keys can be replaced.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [x] T037 [P] Update the docs:
  - write `docs/guide/secrets.md`: the commands, the key sources and how to choose one, backup and restore, exit statuses, and what never leaves the store;
  - update `docs/guide/configuration.md` (the `[secrets]` rows and a link), `docs/contributing/observability.md` (exit status 77, the catalogue row, the span), `docs/contributing/engineering-standards.md` (dependency notes, the Linux Secret Service for tests, `adapter-secrets` in `admin-client-crates`), `README.md`, `CONTRIBUTING.md` and `docs/changelog.md`.
- [x] T038 [P] Update arc42 per plan row 22:
  - `05_building_block_view.md`, `06_runtime_view.md`, `07_deployment_view.md` and `08_crosscutting_concepts.md` (8.2);
  - `09_architecture_decisions.md` (an index row and section AD-047);
  - `11_risks_and_technical_debt.md` (TD-16) and `12_glossary.md`.
- [x] T039 [P] Write `crates/adapter-secrets/tests/timing.rs`: opening 1,000 secrets and reading one stay within SC-003's bounds in builds without debug assertions, and within ten times those bounds otherwise.
- [x] T040 Run `quickstart.md` sections 2–5 on macOS and record the results in `progress.md` Notes.
- [x] T041 Run `cargo llvm-cov clean --workspace && cargo xtask check`, and fix anything it finds until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Setup (T001–T003)** → **Foundational (T004–T010)** → user stories.
- **US1 (T011–T019)** first: the store, the keys, and `set`.
- **US4 (T020–T023)** needs US1; its sweeps grow as the later stories add operations, so rerun them at the end.
- **US2 (T024–T028)** and **US3 (T029–T031)** need US1 and are independent of each other.
- **US5 (T032–T036)** needs US1.
- **Polish (T037–T041)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: User Story 1

```text
T011 use-case tests   ┐
T012 format tests     │
T013 conformance      ├─ in parallel (different files)
T014 platform keys    │
T015 process tests    ┘
then T016 → T017 → T018 → T019
```

## Implementation Strategy

1. Setup and Foundational, then US1: the store holds and returns credentials (MVP for features 07,
   45, and the model gateway).
2. US4 immediately after, so the redaction guarantees are proven before more operations exist.
3. US2 and US3 together: management and environments.
4. US5: failures and re-keying.
5. Polish and the full guardrail run.
