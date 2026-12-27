# Contract: Library API (feature 06)

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Every fallible function documents its errors.

## `domain::secrets`

```rust
pub struct SecretName(..);        // new(&str) -> Result<Self, InvalidValue>; as_str; Display; Ord
pub struct SecretValue(..);       // new(Vec<u8>) -> Result<Self, InvalidValue>; expose() -> &[u8]
                                  // Debug/Display "[redacted]"; zeroized on drop; no Clone/Eq/Serialize
pub struct ProtectionKey(..);     // parse_hex(&str) -> Result<Self, InvalidValue>;
                                  // from_bytes([u8; 32]); expose() -> &[u8; 32]; check() -> KeyCheck;
                                  // to_hex() -> Sensitive<Zeroizing<String>>; redacted; zeroized; no Clone/Eq
pub struct KeyCheck([u8; 32]);    // from_bytes; as_bytes; matches(&ProtectionKey) -> bool, constant time
pub struct SecretRecord { pub environment: EnvironmentName, pub name: SecretName,
                          pub changed: jiff::Timestamp }
pub struct Secrets { .. }         // default (empty); get(&EnvironmentName, &SecretName) -> Option<&SecretValue>;
                                  // set(env, name, value, now) -> Result<(), InvalidValue> (TooMany { max: 1024 });
                                  // remove(&env, &name) -> bool; take(self, &env, &name) -> Option<SecretValue>;
                                  // records() -> Vec<SecretRecord>; entries() (record and value, sorted);
                                  // len; is_empty; MAX = 1024
```

## `application::secrets`

```rust
/// Port: where the protection key lives. Implemented by `adapter-secrets` per platform and source.
pub trait KeySource {
    /// The key, or `KeyUnavailable`. Never creates one.
    fn key(&self) -> Result<ProtectionKey, SecretsError>;
    /// The key, creating and saving a new random one if none is saved (platform source only;
    /// file and environment sources behave like `key`).
    fn key_or_create(&self) -> Result<ProtectionKey, SecretsError>;
    /// Generates a new key and saves it as the pending key, beside the current one (platform
    /// source only; file and environment sources give `KeyNotReplaceable`).
    fn stage_new(&self) -> Result<ProtectionKey, SecretsError>;
    /// The pending key, if a re-key was started and not finished.
    fn pending(&self) -> Result<Option<ProtectionKey>, SecretsError>;
    /// Makes the pending key current and removes the pending entry; nothing when none is pending.
    fn promote(&self) -> Result<(), SecretsError>;
}

/// Port: the encrypted store. All or nothing; serialized by a lock (research R3).
pub trait SecretsStore {
    /// Whether a store exists.
    fn exists(&self) -> Result<bool, SecretsError>;
    /// Whether `key` matches the store's key check, from the header alone; true when no store
    /// exists.
    fn check_key(&self, key: &ProtectionKey) -> Result<bool, SecretsError>;
    /// The secrets, or an empty set when no store exists.
    fn load(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError>;
    /// Opens with `key` (or starts empty), applies `change`, and seals the result with `seal_with`
    /// (usually the same key) atomically, under an exclusive lock. If `change` fails, nothing is
    /// written. Returns `change`'s output.
    fn update<T>(&self, key: &ProtectionKey, seal_with: &ProtectionKey,
                 change: impl FnOnce(&mut Secrets) -> Result<T, SecretsError>) -> Result<T, SecretsError>;
}

pub enum TrustedReader { GitRemote, CommitSigner, ModelGateway,
                         CertificateKeeper,                             // since 2026-12-20, feature 19
                         EndpointProofs,                                // since 2026-12-24, feature 27
                         ServiceKeys, OutboundProxy }                   // since 2026-12-24, feature 28
pub enum SecretsError { /* data-model.md, with exit statuses */ }

/// Use cases. `environments` are the site configuration's; `now` comes from the caller's clock.
pub struct NewSecret<'a> { pub environment: &'a str, pub name: SecretName,
                           pub value: SecretValue, pub now: Timestamp }
pub fn set_secret(store: &impl SecretsStore, keys: &impl KeySource, metrics: &impl Metrics,
    environments: &[EnvironmentName], secret: NewSecret<'_>) -> Result<(), SecretsError>;
pub fn site_environment(environments: &[EnvironmentName], name: &str)
    -> Result<EnvironmentName, SecretsError>;          // UnknownEnvironment, naming the defined ones
pub fn list_secrets(store, keys, metrics) -> Result<Vec<SecretRecord>, SecretsError>;
pub fn remove_secret(store, keys, metrics, environment: &EnvironmentName, name: &SecretName)
    -> Result<(), SecretsError>;                       // Missing when not stored
pub fn read_secret(store, keys, metrics, reader: TrustedReader, environment: &EnvironmentName,
    name: &SecretName) -> Result<SecretValue, SecretsError>;
pub fn rekey(store, keys, metrics, new: Option<ProtectionKey>) -> Result<(), SecretsError>;
    // None: generate a key, stage it, re-seal, promote (platform source; data-model.md Re-key)
```

`list_secrets` and `remove_secret` use `KeySource::key`, so a missing key is `KeyUnavailable`, or
an empty list when no store exists either. `set_secret` uses `key_or_create`.

`application::configuration` gains `secrets.key` and `secrets.key_file` in `SETTINGS_SCHEMA`, and
`InstanceSettings::secrets() -> &KeySourceSettings`.

`application::telemetry::catalogue` gains `SECRETS_OPERATIONS` (counter: `operation`, `outcome`).

## `adapter-secrets` (new)

```rust
pub struct FileSecretsStore { .. }   // new(site_directory: &Path); impl SecretsStore
pub enum Interruption { AfterWrite, AfterSync, AfterRename }
                                     // FileSecretsStore::interrupted(site_directory, Interruption):
                                     // a store whose next update stops with `Io` at that step, as a
                                     // crash would; for crash tests (SC-006), never used by binaries
pub struct PlatformKeys { .. }       // new(site_directory: &Path) -> Self; impl KeySource
                                     // (service name overridable for tests: with_service(&str))
pub struct FileKey { .. }            // new(path: &Path); impl KeySource; on Unix refuses a file
                                     // readable or writable by group or others (KeyFileExposed)
pub struct EnvironmentKey { .. }     // from_variable(Option<String>); impl KeySource
pub fn write_new_key(path: &Path) -> Result<ProtectionKey, NewKeyError>;
                                     // 0600; NewKeyError::Exists for an existing file, Io otherwise
pub fn generate_key() -> ProtectionKey; // from the operating system's random number generator
// PlatformKeys::forget(): removes every entry it saved, for tests
pub enum AnyKeySource { Platform(PlatformKeys), File(FileKey), Environment(EnvironmentKey) }
                                     // impl KeySource by delegation; static dispatch, no dyn
```

Tests: format round trip; every single-byte change detected (SC-002); wrong key versus altered
store; unsupported version; atomic replace under a simulated crash (SC-006); two concurrent
updates both applied; permissions; restore from a copied store (Principle IV); the platform store
on the host platform (research R7); both conformance suites.

## `testkit`

```rust
pub mod fakes { pub struct FakeSecretsStore { .. }; pub struct FakeKeySource { .. } }
pub mod conformance {
    pub mod secrets_store { pub fn check(store: &impl SecretsStore) -> Result<(), String>; }
    pub mod key_source {
        pub fn check_platform(source: &impl KeySource) -> Result<(), String>;
        pub fn check_supplied(source: &impl KeySource) -> Result<(), String>;
    }
}
```

The `SecretsStore` suite checks, through the port: an empty load before any write; a round trip;
the wrong key refused as `WrongKey`; a failing change writes nothing; `seal_with` replaces the key
(the old key is then `WrongKey`). The `KeySource` suite checks: `key_or_create` is stable across
calls; `key` returns what `key_or_create` created; `stage_new` sets `pending` without changing `key`;
`promote` makes the staged key current and clears `pending`. For a supplied source, `stage_new`
is `KeyNotReplaceable` and nothing is ever pending. Both run against the fakes and the
adapters. The use cases' open step retries with `pending()` on `WrongKey` and then promotes it,
which completes an interrupted re-key.
