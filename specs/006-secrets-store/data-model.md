# Data Model: Secrets Store

## Domain types (`domain::secrets`)

| Type | Fields / values | Rules |
| ---- | --------------- | ----- |
| `SecretName` | text | 1–128 characters: `a`–`z`, `0`–`9`, `.`, `-`, `_`; starts with a letter (FR-003). Errors name the rule, never the text. Not secret: may be displayed and logged. |
| `SecretValue` | bytes, zeroized on drop | 1 byte to 64 KiB (FR-004). Every text form is `[redacted]`. Not `Clone`, `PartialEq`, or serializable. Read with `expose()`. |
| `ProtectionKey` | 32 bytes, zeroized on drop | Parsed from 64 hexadecimal characters (either case), or generated. Text forms are `[redacted]`. Not `Clone` or `PartialEq`; `matches(&KeyCheck)` compares in constant time. |
| `KeyCheck` | 32 bytes | SHA-256 of `"WhisperCMS secrets key check v1"` and the key (research R1). Not secret. |
| `SecretRecord` | `environment: EnvironmentName`, `name: SecretName`, `changed: Timestamp` | What listing shows (FR-011). `EnvironmentName` is feature 04's. |
| `Secrets` | ordered map `(EnvironmentName, SecretName) → (SecretValue, Timestamp)` | At most 1,024 entries. `records()` gives `SecretRecord`s sorted by name, then environment. `get(env, name)` never falls back to another environment (FR-009). `set` replaces and stamps the time; `remove` reports whether the entry existed. |

`InvalidValue` (feature 04) gains `SecretValueSize` and `ProtectionKeyText`. A bad `SecretName`
reuses feature 04's `Empty`, `TooLong`, and `Malformed`, and a full set gives `TooMany { max }`.
None of them carries the rejected text.

## Settings (local instance settings, feature 04 schema)

| Setting | Type | Required | Default | Rule |
| ------- | ---- | -------- | ------- | ---- |
| `secrets` | table | no | — | |
| `secrets.key` | string | no | `platform` | `platform`, `file`, or `environment` (research R5) |
| `secrets.key_file` | path | when `key = "file"` | — | absolute, or relative to the settings file; must not be inside the site directory; on Unix, refused when the file is readable or writable by group or others (FR-006) |

Variable: `WHISPER_SECRETS_KEY` holds the key when `key = "environment"`. It is read once and is
never echoed or logged.

## Application (`application::secrets`)

- `KeySourceSettings` (in `domain::configuration`, beside `InstanceSettings`): `Platform` |
  `File(path)` | `Environment`. The platform key's account is the site directory.
- `TrustedReader`: `GitRemote` (feature 07), `CommitSigner` (feature 45), `ModelGateway` (the
  agent features). It is the only list of components that may read values (FR-012).
- `SecretsError` (typed, `thiserror`), with the exit status `whisper` maps it to
  (`crates/whisper/src/secret.rs`):

| Variant | Meaning | Exit |
| ------- | ------- | ---- |
| `KeyUnavailable { reason }` | no platform store, the platform entry is missing while a store exists, the variable is unset, or the key file is unreadable | 69 |
| `KeyInvalid { origin }` | the key text is not 64 hexadecimal characters | 78 |
| `WrongKey` | the key check does not match | 77 |
| `Damaged { reason }` | the store was altered, or could not be decrypted or parsed | 65 |
| `UnsupportedVersion { version }` | the format version is newer than this release | 65 |
| `Missing { environment, name }` | a read, or a remove, names a secret that is not stored | 65 |
| `UnknownEnvironment { environment, defined }` | the site configuration does not define that environment | 2 |
| `KeyFileExposed { path }` | the key file is readable or writable by group or others (Unix) | 78 |
| `Full { max }` | the store already holds 1,024 secrets | 73 |
| `KeyNotReplaceable` | a re-key without a new key, when the key is supplied by a file or variable | 2 |
| `Io { path, reason }` | the store cannot be read or written | 1 |

## Store states

```text
absent ──set──▶ present(n ≥ 1) ──remove last──▶ present(0)
   │                 │  ▲
   │ list/read:      │  └── set / remove / rekey (atomic: old or new, never between)
   │ empty / Missing ▼
   └───────────── open: KeyUnavailable | WrongKey | Damaged | UnsupportedVersion | ok
```

- **Absent:** no `secrets/store`. Listing shows nothing, reads are `Missing`, and the first `set`
  creates the store. With `key = "platform"`, it also creates the key.
- **Present:** every open checks the version, then the key check, then decrypts and parses.
  Nothing is returned unless all three pass (FR-018).
- **Re-key:** open with the old key, seal with the new one, and replace the store atomically. With
  `key = "platform"` it runs in two phases:
  1. the new key is saved as the *pending* entry;
  2. the store is re-sealed with it;
  3. the pending key is promoted to *current*, and the pending entry removed.

  A crash at any point leaves a store that the current or the pending key opens. An open that
  meets `WrongKey` with a pending key whose check matches uses that key, and finishes the
  promotion.

## Store file (research R2)

```text
"WHISPERSECRETS" (14 bytes) | version u16 BE (=1) | key check (32) | nonce (24) | ciphertext+tag
associated data = every byte before the ciphertext
plaintext = u32 count, then per entry:
            u16 len | environment | u16 len | name | i64 seconds | u32 nanoseconds | u32 len | value
```
