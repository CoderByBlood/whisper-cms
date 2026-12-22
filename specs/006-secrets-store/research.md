# Research: Secrets Store

Probes ran on 2026-12-17 on macOS with the pinned toolchain (1.100.1), in throwaway crates checked
with this repository's `deny.toml` (`cargo deny check licenses advisories bans`).

## R1. Encryption: XChaCha20-Poly1305 over the whole store, with a key check

- **Decision:** The store's contents are serialized into one body and sealed with
  XChaCha20-Poly1305 (`chacha20poly1305` 0.11, RustCrypto) under the 32-byte protection key, with a
  fresh random 24-byte nonce on every write. The file's header (magic, format version, nonce, key
  check) is the associated data, so changing any byte of the file, header included, makes the
  next open fail (FR-001, SC-002). The header also holds a **key check**: SHA-256 of a fixed
  context string and the key (`sha2`, already a workspace dependency). A different check means
  the key is wrong; a matching check with a failed decryption means the file was altered. This
  separates the two failures of US5 and makes the scheme key-committing, which a bare AEAD is
  not.
- **Rationale:** One sealed body hides names and environments on disk too, and a single
  authentication tag covers the whole file, so entries cannot be swapped, dropped, or replayed one
  at a time. XChaCha20's 192-bit nonces are safe to draw at random for any number of writes, and
  ChaCha20 is constant-time in software on every platform, including phones without AES
  instructions. Opening 1,000 small secrets is one decryption of a few hundred kilobytes, well
  inside SC-003.
- **Alternatives:** AES-256-GCM (96-bit nonces make random nonces riskier, and it is only
  constant-time with hardware AES); encrypting each entry separately (leaves names, count, and
  order unauthenticated unless a second MAC covers them); `age` (a file format for people, with
  scrypt and X25519 we do not need); a separate data key wrapped by the protection key (re-keying
  must replace the data key anyway, or an old key and an old copy of the file would still open
  the new one, so the wrapping adds nothing).

## R2. File format and location

- **Decision:** The store is `secrets/store` in the instance's site directory, beside
  `repository/`, so never inside the Git working tree (FR-002). Layout: magic `WHISPERSECRETS`,
  format version (u16, `1`), the key check (32 bytes), the nonce (24 bytes), then the ciphertext.
  The body is a length-prefixed binary encoding: the number of entries, then for each its
  environment, name, time of last change (seconds and nanoseconds since the Unix epoch), and value.
  Every name and environment read back goes through the domain constructors, so a decrypted but
  malformed body is reported as damaged rather than trusted. The file is at most 80 MiB: 1,024
  values of 64 KiB plus overhead.
- **Rationale:** A hand-written encoding of four fields adds no dependency and is fully covered by
  tests; the format version leaves room for forward-only migrations (Principle IV.6).
- **Alternatives:** JSON or TOML inside the ciphertext (values are bytes, so they would need
  base64, and the parser is dead weight for four fields); an embedded database (no queries are
  needed, and Principle III asks for the least).

## R3. Durability and concurrency

- **Decision:** Every change runs read-modify-write under an exclusive lock on `secrets/lock`
  (`std::fs::File::lock`, stable since Rust 1.89); reads take a shared lock. The new store is
  written to a temporary file in `secrets/`, flushed with `sync_all`, renamed over `store`
  (`tempfile`'s `persist`, already in the dependency tree), and on Unix the directory is synced
  too. A crash leaves the old or the new file, never a mix (FR-005, SC-006).
- **Rationale:** The rename is atomic on every supported file system. The lock serializes
  concurrent `whisper secret` commands, so neither change is lost.
- **Alternatives:** Write in place (a crash corrupts the store); lock the store file itself (the
  rename replaces it, so a lock on the old file protects nothing).

## R4. Permissions

- **Decision:** On Unix, `secrets/` is created with mode `0700` and each store file with `0600`.
  When an open finds the store readable by group or others, it logs a `warn` naming the path and
  continues. On Windows, files inherit the ACL of the site directory, which is under the user's
  profile by default; no warning is given (FR-008).
- **Rationale:** The protection key, not the file mode, is what keeps the secrets safe, so a
  readable file is worth a warning, not a refusal.

## R5. Where the protection key comes from

- **Decision:** A new `[secrets]` table in the local instance settings:
  - `key = "platform"` (the default): the platform's credential store holds the key. On the first
    write, WhisperCMS generates 32 random bytes and saves them there under the service
    `WhisperCMS secrets` and an account naming the site directory, so each site on a machine
    has its own key.
  - `key = "file"`, with `key_file = "<path>"`: the key is 64 hexadecimal characters in a file
    outside the site directory, such as a mounted container secret. `whisper secret new-key
    <PATH>` creates one, readable by its owner only.
  - `key = "environment"`: the key is in the `WHISPER_SECRETS_KEY` variable, as 64 hexadecimal
    characters.

  The platform store holds two entries per site: the current key and, only while a re-key is in
  progress, a pending one (data-model.md, Re-key). The settings file and site configuration never
  hold a key. A key read from a file or a variable
  is zeroized after use (R9).
- **Rationale:** This follows the clarification: credential stores where a person's session has
  one, and operator-supplied keys on servers and containers, both unattended.

## R6. Platform credential stores

| Platform | Store | Crate |
| -------- | ----- | ----- |
| macOS, iOS, iPadOS | Keychain, generic password | `security-framework` 3 (`passwords` API) |
| Windows | Credential Manager | `windows-native-keyring-store` 1 with `keyring-core` 1, using `Entry::new_in_store` (no global default store) |
| Linux | Secret Service over D-Bus (GNOME Keyring, KWallet) | `secret-service` 6 (`blocking` API, `crypto-rust`), on `zbus` 6 |
| Android | none yet | the Android keystore needs an app context, which feature 41 brings (TD-16) |

- **Probe:**
  - The combination builds for `aarch64-apple-darwin`, `aarch64-apple-ios` and
    `aarch64-linux-android` without platform SDKs. On the mobile targets nothing is linked, as in
    the `mobile` guardrail.
  - Licences, advisories and bans pass, with no duplicate versions: `chacha20poly1305` 0.11,
    `aes` 0.9 and `hkdf` 0.13 share `sha2` 0.11's RustCrypto generation.
  - The Linux tree adds about 75 crates. Windows and macOS add fewer than 40.
- **Rejected:**
  - the `keyring` 3 and 4 crates' Secret Service stores: the zbus ones use zbus 4 or 5, whose
    `zvariant`, `zbus_names` and `zvariant_derive` are unmaintained (RUSTSEC-2026-0370, -0371,
    -0372; merged into zbus 6), and the D-Bus one links the C library `libdbus`, which needs its
    headers to build;
  - Linux keyutils: kernel keyrings do not survive a reboot;
  - calling the Windows and Apple APIs ourselves: that needs `unsafe` FFI, which the maintained
    crates already contain.
- **Note:** `keyring-core`'s default-store functions use a global `RwLock`. We never call them;
  every entry is made with an explicit store (Principle XI).

## R7. Testing the platform stores

- **Decision:**
  - **Tests:** the adapter's platform tests use the real store with a service name unique to the
    test run, and remove every entry they create.
  - **CI:** the macOS and Windows runners have a usable Keychain and Credential Manager. The Linux
    job installs `gnome-keyring` and `dbus`, and runs `cargo xtask check` inside
    `dbus-run-session` with an unlocked default keyring (`.github/workflows`, and
    `docs/contributing/engineering-standards.md` names the requirement).
  - **Linux developers:** they need a running Secret Service to reach 100 % coverage locally,
    which every desktop session has.
  - **Coverage:** each platform's module is covered on its own platform, merged by source region
    (AD-042).
- **Rationale:** A fake cannot show that the real store keeps the key across processes. Unique
  names and cleanup keep developers' keychains tidy.
- **Risk:** a Keychain prompt on a developer's Mac would block the test. Items a process creates
  and reads itself do not prompt; the test never reads an item it did not create.

## R8. Trusted readers and keeping secrets from extensions

- **Decision:**
  - **Reading:** only `application::secrets::read_secret` reads values, and it takes a
    `TrustedReader`. That is a closed enum, the one reviewed place of FR-012: `GitRemote`,
    `CommitSigner`, `ModelGateway`, each documented with the feature that will use it.
  - **Telemetry:** every read is recorded with its reader, never its value.
  - **Who can reach the store:** only `adapter-secrets` implements the store and key ports.
    `dependency-graph` already forbids one adapter depending on another, so the future extension
    host (an adapter) cannot reach it; only a binary can compose it.
  - **Values:** a value is a `domain::secrets::SecretValue`, which is `Sensitive` (every text form
    is `[redacted]`), cannot be compared, serialized or cloned, and zeroizes on drop (FR-015–017).
- **Rationale:** Dependency rules that CI already checks enforce FR-016 structurally, with no new
  runtime check that could be bypassed.

## R9. Memory hygiene

- **Decision:** `zeroize` 1 (no dependencies, used by the RustCrypto crates already in the tree)
  in `domain`. Values and keys are held in `Zeroizing<Vec<u8>>` or `Zeroizing<[u8; 32]>` and wiped
  on drop. Decryption writes into a buffer of exact capacity, so it is never reallocated, and the
  decrypted body is wiped once parsed (FR-017).
- **Limits:** copies made by the operating system (swap, the platform credential store's own
  memory) are outside the process's control.

## R10. Commands

- **Decision:**
  - **Commands:** `whisper secret set <NAME>`, `list`, `remove <NAME>`, `rekey`, and
    `new-key <PATH>`. They find the instance as `whisper validate` does (settings file,
    `--settings`, `--site-dir`, variables) and load the configuration, so environment names come
    from `site.toml`.
  - **Choosing the environment:** `--environment <NAME>` picks it, and may be left out when the
    site defines exactly one.
  - **Entering a value:** `set` reads the value from standard input. When standard input is a
    terminal, it prompts without echo using `rpassword` 7 (Apache-2.0, probe passed) and reads a
    single line. There is no option that takes a value.
  - **Re-keying:** `rekey` with `key = "platform"` generates and stores a new key. With a file or
    an environment-variable key, it takes `--new-key-file <PATH>`, a file created by `new-key`, and
    tells the operator to update the settings. Either way the old key no longer opens the store
    (FR-020).
- **Exit statuses:**
  - 69: the key is unavailable (no platform store, an entry missing while a store exists, or an
    unset variable);
  - 77 (new, `EX_NOPERM`): the key is wrong;
  - 65: the store is altered or damaged, its version is unsupported, or a name to remove is not
    stored;
  - 78: invalid configuration;
  - 2: usage, including bad names and environments.

  77 is added to `docs/contributing/observability.md` (FR-018).

## R11. Observability

- **Decision:** span `whisper.secrets.operation` with `operation` (`set`, `list`, `remove`,
  `read`, `rekey`), `outcome`, `environment`, and `name` (names are not secret). Counter
  `whisper.secrets.operations` with the labels `operation` and `outcome` only, so names never
  become label values. Reads add `reader`. No value, length, or hash is ever recorded (FR-019).

## R12. Classification as a data store (Principle IV)

- **Decision:** The secrets store is **authoritative**: its contents cannot be rebuilt from Git.
  - **Engine:** the R2 file format.
  - **Owner:** `adapter-secrets`, reached only through the `SecretsStore` port.
  - **Durability:** R3.
  - **Versioning:** a format version with forward-only migrations; version 1 has none.
  - **Backup and restore:** copy `secrets/store` while no `whisper secret` command runs, and back
    up the protection key separately (a platform key with the platform's own backup, a key file
    with the operator's secret manager). A contract test restores a copied store on another path
    with the same key and checks every secret.
- **Per instance, not per site:** Principle IV.8 makes one primary instance own a site's
  authoritative stores. That rule is about site data, which every instance shares. Secrets belong
  to the instance: each server holds the credentials of its own environments, and copying them to
  other instances would defeat FR-009. The store is therefore local to its instance and is never
  replicated or forwarded. Plan review should confirm this reading.
