# Research: One key file for secrets

## R1. Where the key file is

- **Decision**: One folder per user, and in it one file per store, named after the store's ID:

  | System | Folder |
  | --- | --- |
  | macOS | `$HOME/Library/Application Support/WhisperCMS/keys/` |
  | Windows | `%LOCALAPPDATA%\WhisperCMS\keys\` |
  | Linux and others | `$XDG_DATA_HOME/whispercms/keys/`, else `$HOME/.local/share/whispercms/keys/` |

- **Rationale**: These are the places for a program's own data of one user. `adapter-config` finds the settings file by the same rules (`location.rs`), so the function is its neighbour. On Windows the local folder is taken, as the other one is copied to every computer of a domain.
- **Alternatives**: Beside the settings file: the folder of the settings is often kept in a repository of "dotfiles". A folder for the whole machine, such as `/etc`: needs an administrator.
- Without a home folder there is no place: an error that names `secrets.key_file` and `WHISPER_SECRETS_KEY`. Android, iOS, and iPadOS get a folder from the app in feature 41.

## R2. Where the ID is

- **Decision**: In the head of the store's file, as format version 2: 16 random bytes after the version. The whole head is authenticated with the contents, as before.
- **Rationale**: ID and store are then replaced in one step and travel together in a backup. An altered ID leads to no key, or to `Damaged`, never to other contents.
- **Alternatives**: A file of its own, `secrets/id`: two files that can part. A hash of the key as the name: it changes with each re-key, so a crash needs more cases.
- Version 1 is still read. It has no ID, so only a supplied key opens it; the next change writes version 2. The cipher, the key check, and the body stay byte for byte.

## R3. One lock for choosing, making, and changing

- **Decision**: The port `SecretsStore` gives a lock as a value, and `save` demands it. The use cases take it first, then look at the store, choose or make the key, and save.
- **Rationale**: Today the key is chosen before `update` locks, so two first commands can make two keys. With the lock as an argument, the compiler refuses a save without it.
- **Order when a store is made**: lock, new ID, new key file (synced, and its folder), store. A crash before the store leaves a key file that nothing uses; the next command makes a new ID. It is harmless and is not searched for.
- Reading takes no lock, as the store is replaced in one step. If the key does not fit, the reader tries the pending one. If that opens the store, it takes the lock, looks once more, and finishes the re-key; if it cannot take the lock, such as in a folder that it may only read, it still reads. If neither fits, it looks once more at store and keys, as a re-key may have ended between its two looks.

## R4. The steps of a re-key

| Step | Stored key | Pending | Store | After a crash |
| --- | --- | --- | --- | --- |
| 0 | old | – | old | – |
| 1. write `<id>.pending`, synced | old | new | old | old key opens; the next re-key replaces the pending one |
| 2. save the store with the new key | old | new | new | the pending key opens; it is renamed over the old one |
| 3. rename pending over the key | new | – | new | done |

- The pending key is tried whenever the stored one is missing or does not fit, so a folder that holds only the pending one works too.
- Renaming replaces the old key, so it is gone when the re-key is done.

## R5. Who may read a key file (macOS, Linux)

- **Decision**: Accepted are a file of this user with no right for the group and others, and a file of `root` that its group may at most read, with no right for others. This user is the effective one, from `rustix`, which `adapter-sandbox` uses already.
- **Rationale**: Kubernetes mounts secrets as `root`, and with `fsGroup` adds the right of the group to read, whatever mode was asked for; a server that does not run as `root` can read them in no other way. If the mode says 0644, everybody can read it: refused, and the message names `defaultMode: 0440`.
- The open file is looked at, not its path, so links, which Kubernetes uses, do not matter and nothing can be exchanged in between.
- The rule for the key of a certificate (AD-070) stays as it is.

## R6. Windows

- **Decision**: Windows' own programs `icacls` and `whoami`, started by their full path under `%SystemRoot%\System32`. The file is made empty, `icacls FILE /inheritance:r /grant:r *SID:F` leaves only its owner, and only then is the key written. To look at a file, `icacls FILE /save OUT` writes its list of rights in Microsoft's text form, which does not depend on the language of Windows. A small pure function judges it, and is tested on every system.
- Owner, `SYSTEM`, and administrators count as allowed: they can read any file anyway.
- If a program is missing or its answer cannot be read: making a key fails, as its rights are not known; using one gives a warning and goes on.
- **Rationale**: Safe Rust has no function for this. The crates that wrap it are unmaintained for years (`windows-acl`, `windows-permissions`), not yet stable and for everything else too (`winsafe` 0.0), or new and unknown (`secret-write`, `entropa-winsec`). Our own FFI would be the first `unsafe` beside encryption, which XIV.1 permits only without an alternative.
- **Cost**: Two programs when a key is made, one or two when a server starts. About 0.1 s, on Windows only.
- **Open**: Microsoft does not document the form of the file that `/save` writes. Our tests on GitHub's Windows machines show whether it holds; nothing else depends on it, and if it fails there is a warning.

## R7. Settings

- `secrets.key` is `"file"` (the default) or `"environment"`. `secrets.key_file` names a file of the operator; without it, `"file"` means the file in the standard place.
- `"platform"` is refused: the value no longer exists, the line can go, and the secrets have to be entered again. `whisper init` writes `key = "file"`.
- `"file"` without `key_file` was an error and becomes the default. No setting that worked changes its meaning.

## R8. What goes

`secret-service`, `security-framework`, `keyring-core`, and `windows-native-keyring-store` as direct dependencies; with the first also `zbus` and both `zruntime`; the exception in `deny.toml`; GNOME Keyring and the D-Bus session in the actions `check` and `scheduled`; the modules `keys/{apple,linux,windows,unsupported}.rs`. `security-framework` may stay in the tree below other libraries.

## R9. RUSTSEC-2026-0756 (`ammonia`)

- Reproduced with 4.2.7: about 76 times `a(` within each other in a permitted `style` ends the thread. With 4.2.9 nothing ends at 10 to 1,000, with `(`, `a(`, `[`, and `{`.
- 4.2.9 also lets only functions through that it knows. `rgb()`, `calc()`, `min()`, and the gradients stay. `var()` and unknown functions are cut off, with what follows them in that `style`. Our repository has no such use. The guide says it.
- `Cargo.toml` demands at least 4.2.9, so that no older one comes back.

## R10. What the user chose

- No command that moves old stores (2027-01-01).
- No passphrase, and admin devices rely on their own protection (2026-12-29).
