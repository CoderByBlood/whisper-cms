# `[#c3d120]` Serialize Secrets Key Lifecycle Under Store Lock & Harden Platform Key-File / Path Checks

| Field | Value |
| --- | --- |
| **ID** | `[#c3d120]` |
| **Slug** | `secrets-atomic-locking-and-platform-key-hygiene` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Security & Reliability — Secrets Store (`adapter-secrets`, `application::secrets`) |
| **Affected Crates / Files** | `domain`, `application`, `adapter-secrets` (`crates/application/src/secrets/{use_cases,ports}.rs`, `crates/adapter-secrets/src/{store,keys}.rs`, `crates/domain/src/configuration/settings.rs`, `crates/application/src/configuration/validate.rs`) |
| **Vendor Consensus** | **4-Vendor Convergence** (Neon-Sec + Codex independently proved unlocked initial-key & `rekey` lockout races; Claude caught Kubernetes `0440` Secret volume rejection; Grok + Codex flagged Windows ACL check gap; Neon-Sec caught `SiteDirectory` / `key_file` path normalization bypass) |
| **Evidence Class** | `READ` (all cited code verified directly), `INFERRED` (concurrent multi-process race & K8s mount failure) |
| **Effort** | **S–M (2 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Unlocked initial key creation, unlocked `rekey` staging/promotion, and broken empty-store crash recovery
`FileSecretsStore::update` acquires `secrets/lock` **only** around reading and rewriting `secrets/store`, leaving `exists()`, `key_or_create()`, `stage_new()`, and `promote()` completely outside the exclusive lock (`READ`: [crates/application/src/secrets/use_cases.rs](../../crates/application/src/secrets/use_cases.rs), `L295-L308`, `L369-L405`; [crates/adapter-secrets/src/keys.rs](../../crates/adapter-secrets/src/keys.rs), `L125-L148`):

```rust
// crates/application/src/secrets/use_cases.rs:295-308
    let result = store
        .exists()
        .and_then(|exists| exists.then(|| current_key(store, keys)).transpose())
        .and_then(|old| {
            let staged = new.is_none();
            new.map_or_else(|| keys.stage_new(), Ok)
                .map(|new| (old, new, staged))
        })
        .and_then(|(old, new, staged)| {
            store
                .update(old.as_ref().unwrap_or(&new), &new, |_| Ok(()))
                .map(|()| staged)
        })
        .and_then(|staged| if staged { keys.promote() } else { Ok(()) });
```

```rust
// crates/application/src/secrets/use_cases.rs:369-390
pub(crate) fn existing_or_new_key(
    store: &impl SecretsStore,
    keys: &impl KeySource,
) -> Result<ProtectionKey, SecretsError> {
    store.exists().and_then(|exists| {
        if exists {
            current_key(store, keys)
        } else {
            keys.key_or_create()
        }
    })
}

fn current_key(
    store: &impl SecretsStore,
    keys: &impl KeySource,
) -> Result<ProtectionKey, SecretsError> {
    let key = keys.key()?;
    if store.check_key(&key)? {
        return Ok(key);
    }
    keys.pending() ...
```

Three permanent lockout modes result (`INFERRED` from `READ`):
1. **Concurrent initial-write lockout**: Two first-time writers (e.g., `whisper secrets set` racing with `whisper serve` automatic ACME account registration, or two CLI commands in deployment automation) both observe `store.exists() == false` and call `PlatformKeys::key_or_create()`. Both observe `read == None`; Process B overwrites Process A's OS keyring entry with `K2`, while Process A wins `secrets/lock` and seals `secrets/store` under `K1`. The acknowledged store is permanently unreadable (`SecretsError::WrongKey`).
2. **Concurrent `rekey` lockout**: Process A stages `K2` into `(pending)`, seals `secrets/store` under `K2`, and releases `secrets/lock`; before Process A calls `promote()`, Process B calls `stage_new()`, overwriting `(pending)` with `K3`. `K2` is destroyed forever.
3. **Empty-store `rekey` crash lockout**: If `rekey` runs when no store/key exists yet, seals `secrets/store` under `(pending)`, and crashes before `promote()`, `current_key()` on restart executes `let key = keys.key()?;` (`L385`), returning `Err(KeyUnavailable)` immediately and **never checking `keys.pending()`**.

### 1.2 Kubernetes `0440` Secret volume rejection & Windows no-op `exposed()`
On Unix, `FileKey` rejects any key file with group or world bits set (`READ`: [crates/adapter-secrets/src/keys.rs](../../crates/adapter-secrets/src/keys.rs), `L215-L227`):

```rust
// crates/adapter-secrets/src/keys.rs:217-226
#[cfg(unix)]
pub(crate) fn exposed(file: &File) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o077 != 0)
}

#[cfg(not(unix))]
pub(crate) const fn exposed(_: &File) -> bool {
    false
}
```

In standard non-root Kubernetes pods using `securityContext.fsGroup` and `defaultMode: 0440`, kubelet mounts Secret files owned by `root:<fsGroup>` with mode `0440` so the non-root container UID can read them via group membership — which `mode & 0o077 != 0` unconditionally refuses with `KeyFileExposed` (`INFERRED`). Conversely, on Windows `exposed()` unconditionally returns `false` (`TD-39`, `READ`).

### 1.3 Unnormalized `SiteDirectory` and `secrets.key_file` bypass containment and drift Keychain accounts
`KeySourceSettings::file` checks `path.starts_with(site_directory.path())` lexically without resolving `.`, `..`, or symlinks, and `PlatformKeys::new` sets the OS Keychain account to raw `site_directory.display().to_string()` (`READ`: [crates/domain/src/configuration/settings.rs](../../crates/domain/src/configuration/settings.rs), `L220-L231`; [crates/adapter-secrets/src/keys.rs](../../crates/adapter-secrets/src/keys.rs), `L65-L70`). Passing `--site-dir ./site` vs `--site-dir /abs/site` looks up **two different OS keyring entries**, and `/var/whisper/other/../site/key` bypasses the outside-site-directory guardrail (`INFERRED`).

---

## 2. Real-World Impact

- **Irreversible Loss of Encrypted Credentials & ACME Keys**: Automation running initial `whisper secrets set` alongside first boot can permanently brick `secrets/store` (`INFERRED`).
- **Broken Non-Root Kubernetes Secret Mounts**: Standard hardened K8s pods (`runAsNonRoot: true` + `fsGroup` + `0440` Secret volume) cannot read their mounted protection key (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Execute all key selection, creation, staging, store update, and promotion inside one exclusive `SecretsStore` lock transaction** (`crates/application/src/secrets/{ports,use_cases}.rs`, `crates/adapter-secrets/src/store.rs`):
   - Extend `SecretsStore` with a transactional lock method (e.g., `with_lock<T>(&self, f: impl FnOnce(&mut dyn LockedSecretsStore) -> Result<T, SecretsError>)` or a generic closure over `&Self::Locked`, preserving zero `dyn`!) that acquires `secrets/lock` **before** checking `exists()`, calling `key_or_create()`, calling `stage_new()`, updating `secrets/store`, and calling `promote()`, releasing `secrets/lock` only after `promote()` finishes.
   - Fix `current_key()` so `Err(SecretsError::KeyUnavailable { .. })` from `keys.key()` falls through to `keys.pending()` recovery instead of returning early via `?`.
2. **Permit root-owned read-only group mounts (`0440`) on Unix and warn/check on Windows** (`crates/adapter-secrets/src/keys.rs`):
   - On Unix, reject any world permissions (`mode & 0o007 != 0`) and any group write/exec (`mode & 0o030 != 0`), and allow group read (`0o040`) **only** when `metadata.uid() == 0` (root-mounted container secret read via `fsGroup`) or `metadata.uid() == current_euid` with explicit read-only mode `0440`.
   - Document and provide a `whisper health` / startup warning on Windows when `secrets/` or `key_file` inherits permissive `Users`/`Everyone` ACEs.
3. **Canonicalize / normalize `SiteDirectory` and `secrets.key_file` at configuration load** (`crates/application/src/configuration/validate.rs`, `crates/domain/src/configuration/settings.rs`):
   - Normalize `.` and `..` components and canonicalize existing directory ancestors before constructing `SiteDirectory`, checking `KeySourceSettings::file` containment, or deriving `PlatformKeys::account`.

---

## 4. Verification & Contract Tests

1. **Multi-thread / multi-process initial write & `rekey` race test** (`crates/adapter-secrets/tests/it/`): spawn 8 concurrent workers initializing an empty `FileSecretsStore` + `KeySource` and running interleaved `set_secret` and `rekey`; assert all acknowledged writes succeed and the final store opens cleanly with every secret intact.
2. **Empty-store `rekey` crash-recovery test**: stage a key into `pending` and write `secrets/store` without calling `promote()` (with primary key absent); assert the next `get_secret` / `list_secrets` recovers and promotes `pending` automatically.
3. **Unix `0440` root-mounted key-file test & `../` containment test**: test permission bitmasks in `exposed()` unit/contract tests (`0600` allowed, `0644`/`0660` rejected, root-owned `0440` allowed) and verify `/srv/other/../site/key` is rejected as inside `/srv/site`.
