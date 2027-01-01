# Contracts: what operators see

| Command | Output or error | Status |
| --- | --- | --- |
| first `secret set` | `stored NAME for ENV`, and before it on standard error: `made the protection key PATH; nothing opens this site's secrets without it, so back it up, apart from the secrets` | 0 |
| later `secret set` | `stored NAME for ENV` | 0 |
| `serve` that makes the store | the same words as a warning in the log | – |
| `secret rekey` | `re-sealed STORE with a new key in PATH; the old key is gone, and a copy of this site's folder that uses it no longer opens` | 0 |
| `secret rekey` with the operator's key | as today: needs `--new-key-file` | 2 |
| `secret rekey --new-key-file`, key in the standard place | as today: the store is sealed with that key, and the words say to name the file in `secrets.key_file`; the file in the standard place no longer opens it | 0 |
| key file missing, standard place | `PATH cannot be read by user UID: …; bring it back from a backup, or run this as the user who stored the secrets` | 69 |
| no home folder | names `secrets.key_file` and `WHISPER_SECRETS_KEY` | 69 |
| store of version 1 without a key | its key may be in the Keychain, the Credential Manager, or the Secret Service, which this version does not read; remove `secrets/store` and enter the secrets again | 69 |
| `secrets.key = "platform"` | `cannot be "platform" any more, as the keys are in files now: remove this line, …`, with file, line, and column | 78 |
| key file that others can read or write, or its group can write | what is wrong, `chmod 600`, and for Kubernetes `defaultMode: 0440` | 78 |
| key file of another user | names both users | 78 |
| key file within the site's folder, found through a link or the standard place | warning: a copy of the folder carries the key too | 0 |
| key file that others can read, on Windows | warning | 0 |

No output holds a key. `--format json` of `secret list` does not change.
