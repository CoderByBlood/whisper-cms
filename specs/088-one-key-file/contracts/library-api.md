# Contracts: library

## `domain`

```rust
impl StoreId {
    pub const fn from_bytes(bytes: [u8; 16]) -> Self;
    pub const fn as_bytes(&self) -> &[u8; 16];
}
impl Display for StoreId; // 32 lowercase hexadecimal characters
pub enum KeySourceSettings { Standard, File(PathBuf), Environment }
```

## `application::secrets`

```rust
pub trait SecretsStore {
    /// Held while the store or its key changes; let go when dropped.
    type Lock;
    fn lock(&self) -> Result<Self::Lock, SecretsError>;
    /// A new random ID, for a store that does not exist yet.
    fn new_id(&self) -> StoreId;
    /// `None` when there is no store.
    fn head(&self) -> Result<Option<StoreHead>, SecretsError>;
    /// An empty set when there is no store. `WrongKey`, `Damaged`, `UnsupportedVersion`, `Io`.
    fn load(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError>;
    /// Replaces the store in one step. When it fails, the old one is unchanged.
    fn save(&self, lock: &Self::Lock, id: StoreId, key: &ProtectionKey, secrets: &Secrets)
        -> Result<(), SecretsError>;
}

pub trait KeySource {
    /// The key of the store `store`; never makes one. `KeyUnavailable` names the place.
    fn key(&self, store: Option<StoreId>) -> Result<ProtectionKey, SecretsError>;
    /// A key for the new store `store`. A source of the operator gives its own. Overwrites nothing.
    fn create(&self, store: StoreId) -> Result<NewKey, SecretsError>;
    /// A new key beside the current one; its place is where it will be. `KeyNotReplaceable` for a source of the operator.
    fn stage(&self, store: StoreId) -> Result<NewKey, SecretsError>;
    fn pending(&self, store: StoreId) -> Result<Option<ProtectionKey>, SecretsError>;
    /// Makes the pending key the current one, in one step. Nothing pending: does nothing.
    fn promote(&self, store: StoreId) -> Result<(), SecretsError>;
}
```

`exists`, `check_key`, and `update` go from `SecretsStore`.

| Use case | Change |
| --- | --- |
| `set_secret`, `keep_certificate` | Return `Option<String>`: where the key was made, if it was made now |
| `ready_store` (new, in place of `existing_or_new_key`) | Makes sure that there is a store with a key that opens it; the server calls it before it asks an authority |
| `rekey` | Returns `Option<String>`: where the new key is, if it was made now; finishes an interrupted re-key under the lock |
| `read_secret`, `list_secrets`, `remove_secret` | Same results; finish an interrupted re-key under the lock |

New error: `KeyFileForeign { path, owner, user }`, a key file of another user (exit status 78). `KeyFileExposed` says what is wrong and how to repair it. `KeyUnavailable` for a store without an ID says that its key may be in the system's key store.

## `adapter-secrets`

```rust
/// Keys that WhisperCMS makes by itself, in `folder`, or none when the user has no such folder.
pub struct StandardKeys;
impl StandardKeys { pub fn new(folder: Option<PathBuf>, site_directory: &Path) -> Self; }
pub enum AnyKeySource { Standard(StandardKeys), File(FileKey), Environment(EnvironmentKey) }
/// Who may read a file with this list of rights of Windows; pure.
pub fn windows_rights(list: &str, user: &str) -> Rights;
/// Who may read a file with this owner and mode, for a program of `user`, on macOS and Linux; pure.
pub const fn unix_rights(owner: u32, mode: u32, user: u32) -> Rights;
/// Makes and checks private files; tests give it another user, or on Windows another folder of programs.
pub struct Privacy;
```

`PlatformKeys` and `SERVICE` go. `write_new_key` stays. `FileKey::new` also takes the site's folder, to warn of a key within it. The rules are pure, so that the cases of `root` and of Windows can be tested everywhere.

## `adapter-config`

```rust
pub fn standard_keys_folder(platform: Platform, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf>;
```

## Tests of the contracts

| Contract | Tests |
| --- | --- |
| `SecretsStore` | Suite in `testkit`, run against the fake and `FileSecretsStore`: lock excludes, `save` replaces in one step, head without a key |
| `KeySource` | Two suites: one that makes keys (`StandardKeys`, the fake), one of the operator (`FileKey`, `EnvironmentKey`, the fake) |
| Crash | Every step of making and re-keying is interrupted, in `application` with fakes and in `adapter-secrets` with files |
| Rights | Every owner and mode of R5 that a test can make; `root`'s files through the pure rule |
| `windows_rights` | Lists of rights as text, on every system; real files on Windows |
