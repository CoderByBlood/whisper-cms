# Data model: One key file for secrets

## Store file, version 2

```text
"WHISPERSECRETS" (14) | version u16 BE = 2 | store ID (16) | key check (32) | nonce (24) | ciphertext + tag (16)
```

Everything before the ciphertext is associated data. Body, cipher, and key check are those of version 1 (specs/006-secrets-store/data-model.md). Version 1, without the ID, is read and never written.

## Values

| Type | Crate | Rule |
| --- | --- | --- |
| `StoreId` | `domain::secrets` | 16 bytes; shown as 32 lowercase hexadecimal characters; no secret |
| `StoreHead { id: Option<StoreId>, check: KeyCheck }` | `application::secrets` | What is known of a store without its key. `id` is `None` for version 1 |
| `NewKey { key: ProtectionKey, place: Option<String> }` | `application::secrets` | A key for a new store; `place` only if it was made now |
| `KeySourceSettings` | `domain::configuration` | `Standard` (default), `File(PathBuf)`, `Environment` |

## Files

| File | Owner | Rights | Lifetime |
| --- | --- | --- | --- |
| `<keys>/<id>.key` | `adapter-secrets` | 0600; on Windows its owner alone | Made with the store; replaced by a re-key; never removed |
| `<keys>/<id>.pending` | `adapter-secrets` | the same | During a re-key |
| `<keys>/` | `adapter-secrets` | 0700; on Windows those of the user's own folder | Made with the first key |
| The operator's key file | the operator | R5 | Never written by WhisperCMS, but by `whisper secret new-key` |

A key file holds 64 hexadecimal characters and a newline, as before.

## Classification (Principle IV)

The store is authoritative data of one server. Its key file is part of what has to be backed up, but apart from it: a backup with both is as secret as the contents.
