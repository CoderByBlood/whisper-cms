# `[#b5795b]` Eliminate Per-Edit Tantivy Full-Index CRC32 Rescans, Fix Container `chmod(0o700)` `EPERM` & Surface Compaction Failures

| Field | Value |
| --- | --- |
| **ID** | `[#b5795b]` |
| **Slug** | `tantivy-index-io-container-perms-and-compaction` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Operations & Storage — Content Index & Container Compatibility (`adapter-index`, `adapter-ops`, `whisper`) |
| **Affected Crates / Files** | `adapter-index`, `adapter-ops` (`crates/adapter-index/src/{store,sitemap,folders,rebuild}.rs`, `crates/adapter-ops/src/note.rs`) |
| **Vendor Consensus** | **3-Vendor Consensus** (Neon-Run caught 2×–3× per-edit `validate_checksum()` rescans, `chmod(0o700)` PVC `EPERM`, missing `SiteIndexes::take` dirsync & hardlink optimization; Claude caught NFSv4 write-only shared lock; Codex caught silent compaction/cleanup failures) |
| **Evidence Class** | `READ` (all cited code verified directly), `INFERRED` (large-index I/O storm, K8s `fsGroup` `EPERM` & NFSv4 `EINVAL`/`EBADF`) |
| **Effort** | **M (2–3 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 2×–3× full-index CRC32 disk rescans on every 1-line live content update
`SiteIndex::lists()` unconditionally runs `index.validate_checksum()` — reading and CRC32-hashing **every byte of every segment file on disk** — every time an index reader is opened (`READ`: [crates/adapter-index/src/store.rs](../../crates/adapter-index/src/store.rs), `L131-L143`, `L271-L276`):

```rust
// crates/adapter-index/src/store.rs:131-137
    pub(crate) fn lists(&self) -> Result<Lists, IndexError> {
        self.opened()
            .and_then(|index| {
                index.validate_checksum().and_then(|wrong| {
                    if wrong.is_empty() {
                        reader(&index).and_then(|reader| Lists::new(&reader.searcher()))
```

```rust
// crates/adapter-index/src/store.rs:271-276
    fn update(&self, types: &ContentTypes) -> Result<SiteRebuild, IndexError> {
        let committed = { self.committed() }.and_then(|state| state.ok_or(IndexError::Missing));
        // Under the lock, what is found to be right stays so.
        let locked = committed.and_then(|_| self.locked());
        let whole = locked.and_then(|lock| self.content().map(|_| lock));
```

On a single 1-line live post edit:
1. `SiteIndex::update` calls `self.content()` → `self.lists()` → **full-index CRC32 scan #1** (`store.rs:275`, `READ`).
2. `Follower::serve` opens the updated index (`follow.rs:321`) → **full-index CRC32 scan #2** (`READ`).
3. Background `tidy()` merges segments and reopens → **full-index CRC32 scan #3** (`READ`), while `SiteSitemap::current()` runs `validate_checksum()` under a blocking `Mutex` on the first visitor HTTP request after any sitemap write (`crates/adapter-index/src/sitemap.rs:84-100`, `READ`).
On a 10,000–100,000 post index (100–500 MB), a sub-millisecond incremental edit turns into gigabytes of disk reads (`INFERRED`).

### 1.2 Unconditional `fs::set_permissions(..., 0o700)` breaks Kubernetes `fsGroup` PVCs & bind mounts, and write-only shared lock fails on POSIX/NFSv4
Both `adapter-index` and `adapter-ops` call `fs::set_permissions(folder, 0o700)` on **every** write, even when `folder` already exists (`READ`: [crates/adapter-index/src/store.rs](../../crates/adapter-index/src/store.rs), `L243-L247`; `crates/adapter-ops/src/note.rs:112-115`):

```rust
// crates/adapter-index/src/store.rs:243-247
#[cfg(unix)]
pub fn private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(folder)
        .and_then(|()| fs::set_permissions(folder, fs::Permissions::from_mode(0o700)))
}
```

- On Kubernetes PVCs mounted with `securityContext.fsGroup` or root-owned bind mounts writable by the container GID, the directory is owned by `root:<fsGroup>`, so `chmod(0o700)` by the non-root container UID fails with **`EPERM`** — breaking every `served.toml`, `told.toml`, and `index/` write (`INFERRED`).
- In `crates/adapter-index/src/folders.rs:78-79`, `in_use` opens the lock file **write-only** (`options.write(true)`) and calls `.try_lock_shared()` (`READ`). POSIX `fcntl(F_RDLCK)` / NFSv4 requires a file descriptor opened with **read** access (`read(true)`) for a shared lock (`INFERRED`).
- `SiteIndexes::take` (`folders.rs:101-114`, `READ`) renames `present.new` → `present` without `sync_all()` on the parent directory (unlike `note.rs:101`), and `SiteIndex::copy_to` (`store.rs:70-89`, `READ`) copies every immutable Tantivy segment byte-for-byte via `fs::copy` instead of attempting `fs::hard_link` first, causing 2×–4× disk & page-cache amplification across active + building + 2 retiring blue-green instances (`INFERRED`).

### 1.3 Silent compaction and directory garbage-collection failures
`rebuild.rs:397-417` (`drop(merged.and_then(|()| writer.garbage_collect_files().wait()))`) and `folders.rs:137-138` (`drop(fs::remove_dir_all(...))`) silently discard compaction and retired-folder deletion errors (`READ`). Under low disk headroom, unmerged segments and orphaned index generations accumulate silently until FD limits (`EMFILE`) or disk exhaustion crash updates (`INFERRED`).

---

## 2. Real-World Impact

- **Out-of-the-Box Failure on Hardened Non-Root Kubernetes PVCs**: `chmod(0o700)` `EPERM` prevents `whisper serve` from writing `ops/` and `index/` on standard `fsGroup` container volumes (`INFERRED`).
- **Severe I/O Amplification on Medium/Large Sites**: Full-disk CRC32 rescans on every live edit and 2×–4× physical segment copies during swaps waste IOPS, page cache, and disk capacity (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Validate full-index CRC32 checksums on cold open / CLI `integrity` only, not on in-process incremental updates** (`crates/adapter-index/src/{store,sitemap}.rs`):
   - Validate all segment checksums once when `whisper serve` starts (cold open) and in `whisper integrity` / `whisper health`.
   - For subsequent in-process incremental updates written and fsynced under `self.locked()` by the running server itself (and in `SiteSitemap` after its own write), open the reader directly without re-reading every unchanged historical segment from disk.
2. **Fix `private_folder` for container mounts, open shared lock files with `read(true)`, add parent dirsync, and hardlink immutable segments** (`crates/adapter-index/src/{store,folders}.rs`, `crates/adapter-ops/src/note.rs`):
   - When `folder` does not yet exist, create it with `std::os::unix::fs::DirBuilderExt::mode(0o700)`. When `folder` already exists (e.g., a mounted PVC subPath or pre-provisioned directory), inspect `metadata()`: only call `set_permissions(0o700)` if `uid == current_euid` and world permissions (`0o007`) are set; if owned by `root` with `0o070` group access (`fsGroup`) and `mode & 0o007 == 0`, accept it cleanly!
   - Open `IN_USE` lock files in `folders.rs:78-79` with `.read(true).write(true).create(true)` so POSIX `F_RDLCK` shared locks always have read permission.
   - Add parent-directory `sync_all()` after `fs::rename` in `SiteIndexes::take`, and add Windows retry resilience (`patiently`) to `adapter-ops/src/note.rs:99` matching `adapter-index`.
   - In `SiteIndex::copy_to`, attempt `fs::hard_link(from, to)` for immutable Tantivy segment files (not `meta.json` or `.managed.json` or lock files), falling back cleanly to `fs::copy` on `EXDEV`/unsupported filesystems — cutting swap index disk duplication and page-cache pressure to near zero!
3. **Log and count compaction & generation-cleanup failures** (`crates/adapter-index/src/{rebuild,folders}.rs`):
   - Replace silent `drop(...)` on segment merge, `garbage_collect_files()`, and old-generation `remove_dir_all()` with `tracing::warn!` + an operational metric counter (and surface segment count + retained index generation count/bytes in `whisper health`).

---

## 4. Verification & Contract Tests

1. **Pre-existing `root:fsGroup`-style directory test** (`crates/adapter-ops/tests/` & `crates/adapter-index/tests/`): verify `private_folder` creates new folders at `0o700` and does not fail on pre-existing non-world-accessible mount points, while warning/refusing world-writable (`0o777`) folders.
2. **Hardlink `copy_to` isolation test**: clone a `SiteIndex` via `copy_to`, incrementally update and compact the clone, and assert the original `SiteReader` / `SiteIndex` remains 100% byte-intact and readable throughout.
3. **Shared lock `read(true)` & compaction warning test**: verify shared `in_use` locking succeeds under strict POSIX `fcntl` semantics and failed cleanup logs a structured warning rather than silently dropping errors.
