# Implementation Plan: Secrets Store

**Branch**: `006-secrets-store` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/006-secrets-store/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow. It is the WhisperCMS project override of the Spec Kit core template and follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Give each instance an encrypted store for its credentials. Only trusted core components can read it,
and extensions can never reach it.

- **Domain types:** `domain::secrets` holds secret names, values that are redacted, not comparable,
  and wiped on drop, the 32-byte protection key and its key check, and the `Secrets` collection,
  keyed by the site's environments.
- **Application:**
  - **Ports:** `application::secrets` declares two ports: `SecretsStore` (load, and atomic update
    under a lock) and `KeySource` (get or create the key, plus a two-phase re-key).
  - **Use cases:** set, list, remove, read and re-key, each recorded with its operation and outcome
    and never a value.
  - **Readers:** reads take a `TrustedReader`, the one reviewed list of components that may read
    values.
- **Adapter:**
  - **New crate:** `adapter-secrets` seals the whole store with XChaCha20-Poly1305 under the
    protection key, with a key check that tells a wrong key from an altered file.
  - **Writes:** atomic (temporary file, sync, rename) under a file lock, with owner-only
    permissions.
  - **Keys:** platform keys go in macOS or iOS Keychain, Windows Credential Manager or the Linux
    Secret Service. On servers the key comes from a key file or `WHISPER_SECRETS_KEY`.
- **Settings:** a `[secrets]` table in the local instance settings chooses the key source.
- **Commands:** `whisper secret set | list | remove | rekey | new-key`. A value comes from standard
  input or a prompt that doesn't echo, and is never printed.
- **Test support:** fakes and conformance suites for both ports in `testkit`. Adapter tests cover:
  - tampering with every byte (SC-002);
  - a crash at every step (SC-006);
  - concurrent updates;
  - restoring from a copy;
  - the real platform store.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**:
- **`domain`:** `zeroize`.
- **`adapter-secrets`:**
  - `chacha20poly1305` 0.11 and `zeroize`, plus `sha2` and `tempfile`, which are already in the workspace;
  - per platform: `security-framework` 3 (Apple), `keyring-core` 1 with `windows-native-keyring-store` 1 (Windows), and `secret-service` 6 (Linux).
- **`whisper`:** `rpassword` 7.

See the Dependency Register.

**Storage**: One new authoritative, per-instance store, `<site directory>/secrets/store`, in its own encrypted file format (research R2, R12). The protection key lives outside it, in the platform's credential store, a key file, or a variable.

**Testing**:
- **Contract tests** live in each crate's `tests/` and in doctests (Principle XVI), with 100 % coverage merged across platforms (Principle XVII).
- **Conformance:** `SecretsStore` and `KeySource` suites run against the fakes and the adapters.
- **Adapter tests:** a format round trip, every single-byte change detected, wrong key versus altered file, a crash at every write step, concurrent updates, permissions, and restoring from a copy.
- **Platform stores:** tested for real on each CI platform; Linux runs a Secret Service inside `dbus-run-session` (research R7).
- **Other tests:** a redaction sweep over all captured output and telemetry (SC-001), and process tests for every `whisper secret` subcommand.

**Target Platform**:
- `whisper`: macOS, Windows, Linux.
- `adapter-secrets` joins `admin-client-crates`, so it builds for Android, iOS and iPadOS too. The iOS Keychain works; Android has no platform key store until feature 41 (research R6, TD-16).

**Project Type**: domain (secret types), application (ports, use cases, settings), new adapter `adapter-secrets`, testkit, binary (`whisper`), xtask (unchanged rules; the store adapter is unreachable from other adapters by the existing edge rule)

**Performance Goals**: open a store of 1,000 secrets in under 100 ms and read a secret in under 1 ms (SC-003), checked by a timing test with the same release and debug bounds as feature 05; nothing on the request path

**Constraints**:
- Offline only.
- Values never reach output, telemetry, errors, Git, or extensions.
- No global state, including `keyring-core`'s default store.
- A crash never loses the store or the key that opens it.

**Scale/Scope**: up to 1,024 secrets of up to 64 KiB each per instance; three platform stores plus two server key sources

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: credentials leave the repository, settings, and telemetry, are encrypted at rest with tamper detection, and are structurally out of extensions' reach. Performance: no request-path work; opening is bounded by SC-003. No other effect. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Both ports are generic and statically dispatched. `AnyKeySource` is an enum, not `dyn`. Reads are a map lookup in an already-decrypted set. Timing test for SC-003; benchmarks start with feature 10. |
| 3 | Crates added or changed, circle of each, edges inward | I | `domain` (domain); `application` (→ domain); new `adapter-secrets` (adapter → application, domain); `testkit` (→ application, domain); `whisper` (binary → adapters, application, domain). All edges inward. No adapter may depend on `adapter-secrets` (existing adapter-to-adapter rule), so only binaries compose it. |
| 4 | New `dyn` uses | II | None in workspace code. `keyring-core` uses trait objects internally (Windows only); the workspace never names them. |
| 5 | New dependencies | III | Dependency Register: `zeroize`, `chacha20poly1305`, `security-framework`, `keyring-core`, `windows-native-keyring-store`, `secret-service`, and `rpassword`. Probes passed licences, advisories and bans with no duplicate versions (research R6). The keyring crates' Secret Service backends were rejected because of unmaintained advisories and `libdbus`. |
| 6 | Data stores | IV | New **authoritative** per-instance store (research R12). The rest of this row lists what IV.7 requires. Engine: an encrypted file of its own format (R2). Owner: `adapter-secrets`, behind the `SecretsStore` port. Durability: atomic rename with sync (R3). Format version with forward-only migrations. Backup: copy the store while no `secret` command runs, and back up the key separately; restore is tested. **IV.8 (primary instance owns authoritative stores) read as not applying, because the data belongs to the instance, not the site — see Complexity Tracking.** |
| 7 | Extension write paths | V | None added. Extensions never receive secrets (IX.4). |
| 8 | No model on the request path | VI | Yes: no model code. The model gateway will read model keys through `TrustedReader::ModelGateway` off the request path. |
| 9 | Trust boundaries and capabilities | IX | Implements IX.4. Values are reachable only through the `read_secret` use case with a `TrustedReader`, and only binaries can compose the store adapter; extension adapters are cut off by the dependency-graph guardrail. Values are `Sensitive`, cannot be compared, serialized or cloned, and are zeroized. Store files are untrusted input: size-bounded, authenticated before parsing, and every name and environment goes through domain constructors. No network except the local D-Bus session on Linux. |
| 10 | Content/configuration only through Git | X | Yes: secrets are not content or site configuration and never enter Git (FR-002). The key source is a local instance setting, as Principle X allows for instance settings. |
| 11 | Deterministic, no global mutable state | XI | Yes: the use cases are pure, with the time passed in; randomness (nonces, new keys) and I/O live in the adapter. No `keyring-core` default store or other globals. |
| 12 | Administration local-first | XII | Yes: fully offline. iOS Keychain works now; the Android key store arrives with the admin client in feature 41 (TD-16). |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.secrets.operation` (operation, outcome, environment, name, reader) and counter `whisper.secrets.operations` (operation, outcome). `SecretsError` uses `thiserror` and maps to exit statuses. 77 is new and goes into `docs/contributing/observability.md`. |
| 14 | New `unsafe` | XIV | None in workspace code. The platform crates contain the FFI. |
| 15 | Pure logic, no panics, documented | XV | Yes: the names, values, key check, `Secrets`, and use cases are pure. The format codec is pure and lives in the adapter; file and OS I/O are in the adapter. |
| 16 | Contracts and their tests | XVI | `contracts/library-api.md`, `contracts/whisper-cli.md`. Two new ports, each with a `testkit` fake and conformance suite run against the fake and the adapters. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. Failures are reached through the ports: tampered files, wrong keys, a failing change, a missing store. Each platform-store module is covered on its own CI platform, merged by region (AD-042). Crash points come from `FileSecretsStore::interrupted`, a public constructor in the contract; there is no `cfg(test)`. |
| 18 | Platforms and how each is built and tested | XVIII | Tests on macOS, Windows and Linux in CI. Linux CI gains a Secret Service (research R7). `domain`, `application` and `adapter-secrets` build for every mobile target. The Android platform key is missing until feature 41 — see Complexity Tracking. |
| 19 | Within core scope | Scope | Yes: IX.4 requires secrets to stay in the trusted core. |
| 20 | Quality targets affected | Targets | Startup (opening the store, SC-003), security (SC-001, SC-002, SC-005), durability (SC-006), coverage. |
| 21 | Merge gates switched on / not applicable | Gates | **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds (with `adapter-secrets` added), dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (10), restore tests of the operational store (its feature; this store's restore is covered by a contract test), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`adapter-secrets` in the crate structure; Secrets Manager row); 06 (startup: the store is opened when a trusted component first needs a secret; security table); 07 (deployment: where the store and the key live on servers, desktops and containers); 08.2 (rewritten Secret Management); 09 (new AD-047 "Seal each instance's secrets in one authenticated file under a platform or operator key"); 11 (TD-16 Android key store); 12 (glossary: protection key, key check, trusted reader). No diagram changes. |

## Spec amendments

One, approved by the user on 2026-12-17 during analysis:
- **FR-006:** the Android keystore applies once the admin client exists in feature 41; until then
  an Android client uses a key file. This matches Complexity Tracking (Principle XVIII, TD-16).

Research otherwise kept the spec as approved.
- **US5 (wrong key versus an altered store):** the key check (R1) makes the two distinguishable.
- **FR-020 (re-key):** the two-phase platform re-key in data-model.md makes it crash-safe.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `SecretName`, `SecretValue`, `ProtectionKey`, `KeyCheck`, `SecretRecord`, `Secrets`; `InvalidValue` additions | domain | public types | data-model.md; errors name the rule, never the value |
| `KeySource`, `SecretsStore` | application | port traits | conformance suites in `testkit` |
| `set_secret`, `list_secrets`, `remove_secret`, `read_secret`, `rekey`, `TrustedReader`, `SecretsError` | application | use cases | data-model.md, contracts/library-api.md |
| `secrets.key`, `secrets.key_file` in `SETTINGS_SCHEMA`; `KeySourceSettings` | application, domain | settings | data-model.md Settings; docs/guide/configuration.md |
| `SECRETS_OPERATIONS` | application | catalogue entry | research R11 |
| `FileSecretsStore`, `PlatformKeys`, `FileKey`, `EnvironmentKey`, `AnyKeySource`, `write_new_key` | adapter-secrets | adapters | research R1–R7 |
| `FakeSecretsStore`, `FakeKeySource`, `conformance::{secrets_store, key_source}` | testkit | fakes / conformance | port behavior |
| `whisper secret set, list, remove, rekey, new-key` | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `zeroize` 1 | domain, adapter-secrets | Wipe values and keys on drop | RustCrypto; MIT OR Apache-2.0; no dependencies; already in the tree via RustCrypto crates; small, audited `unsafe` (volatile writes) |
| `chacha20poly1305` 0.11 (default features off; `alloc`, `getrandom`, `zeroize`) | adapter-secrets | Authenticated encryption, random nonces; the cipher wipes its copy of the key | RustCrypto, maintained, audited (NCC 2020); MIT OR Apache-2.0; no advisories; shares `sha2` 0.11's generation, so no duplicates |
| `security-framework` 3 (default features off) | adapter-secrets (Apple targets) | Keychain generic passwords | kornelski, widely used (also by `native-tls`); MIT OR Apache-2.0; FFI to Security.framework |
| `keyring-core` 1, `windows-native-keyring-store` 1 | adapter-secrets (Windows) | Credential Manager | the `keyring` project's maintained split crates; MIT OR Apache-2.0; FFI in the store crate; used with explicit stores only |
| `secret-service` 6 (`crypto-rust`) | adapter-secrets (Linux) | Secret Service over D-Bus | on `zbus` 6 (pure Rust, no `libdbus`); MIT OR Apache-2.0; no advisories (the older zbus versions are flagged unmaintained); about 75 crates on Linux only |
| `rpassword` 7 | whisper | Read a value from the terminal without echo | maintained, small; Apache-2.0; uses `libc` or `windows-sys` |
| `portable-pty` 0.9 (dev-dependency) | whisper tests | Give the prompt test a terminal on every platform: a pty on Unix, a pseudo-console (ConPTY) on Windows, so the prompt is covered on Windows too | wezterm's crate, maintained; MIT; `cargo deny` passes; test-only, never in the product. Added during implementation with the user's approval, after Windows CI showed the prompt uncovered there |
| `sha2`, `tempfile` | adapter-secrets | Key check; atomic replace | already in the workspace |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| — | — | — | — |

No `dyn` and no `unsafe` in workspace code. The prompt test uses `portable-pty`'s boxed trait objects (`Box<dyn MasterPty>` and others) through type inference only; no trait-object type is written in workspace code, so the `allowlist` guardrail has nothing to match and needs no entry (an entry that matches nothing fails it).

## Project Structure

### Documentation (this feature)

```text
specs/006-secrets-store/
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
│   ├── src/secrets.rs, src/secrets/{name,value,key,collection}.rs
│   ├── src/configuration/{settings,invalid}.rs        # KeySourceSettings; InvalidValue additions
│   └── tests/secrets.rs
├── application/
│   ├── src/secrets.rs, src/secrets/{ports,error,use_cases}.rs
│   ├── src/configuration/{schema,validate}.rs         # [secrets] settings
│   ├── src/telemetry/catalogue.rs                     # + SECRETS_OPERATIONS
│   └── tests/secrets.rs, secrets_telemetry.rs, configuration.rs
├── adapter-secrets/                                    # new adapter crate
│   ├── Cargo.toml
│   ├── src/lib.rs, format.rs, store.rs, keys.rs, keys/{apple,windows,linux,unsupported}.rs
│   └── tests/format.rs, store.rs, tamper.rs, crash.rs, keys.rs, platform_keys.rs, conformance.rs, timing.rs, redaction.rs
├── testkit/
│   ├── src/fakes/{secrets_store,key_source}.rs, src/conformance/{secrets_store,key_source}.rs
│   └── tests/secrets_conformance.rs
└── whisper/
    ├── src/cli.rs (secret subcommands), src/secret.rs, src/main.rs
    └── tests/secret.rs
.github/workflows/ci.yml                                # Linux: Secret Service for tests
docs/
├── secrets.md                                          # new: commands, key sources, backup, exit statuses
├── configuration.md                                    # [secrets] settings
├── observability.md                                    # exit status 77; catalogue row
├── engineering-standards.md                            # dependencies; Linux Secret Service for tests
└── arc42/05, 06, 07, 08, 09, 11, 12
Cargo.toml, deny.toml
```

**Structure Decision**: One new adapter crate, `adapter-secrets`, implementing both new ports, with
each platform's key store in its own module selected by target. Everything that decides what is
allowed lives in `domain` and `application`, so it is testable with fakes and builds everywhere.

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|-----------|------------|--------------------------------------|
| Principle IV.8 says one primary instance owns a site's authoritative stores, but the secrets store is per instance (research R12) | Secrets belong to the instance, not the site. Each server holds only its own environments' credentials (FR-009), and copying a production key to every instance would spread it to the very places FR-009 keeps it from. IV.8 is about site data, such as proposals and the audit log, that every instance shares. This plan reads it so, and asks plan review to confirm. | A primary-owned store replicated to other instances would give staging servers production credentials. Keeping secrets in the operational store would mix instance credentials into site data and make them depend on a store that doesn't exist yet. |
| Principle XVIII: admin clients on Android cannot keep the key in the platform store until feature 41 (TD-16) | The Android keystore is reached through JNI with an application context, which only exists in the admin client app (41). `adapter-secrets` still builds for Android, and a key file works there in the meantime. | Adding JNI plumbing now, with no app to provide a context, would be untestable. A software-only key on Android would be weaker than the platform store the clarification chose. |
