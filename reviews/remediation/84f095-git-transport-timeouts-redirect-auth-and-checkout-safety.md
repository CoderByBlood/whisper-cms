# `[#84f095]` Fix Git HTTPS 30s Total-Transfer Cutoff, Cross-Host Redirect Token Leak, Working-Copy Traversal & Swap Full-History Re-Hashing

| Field | Value |
| --- | --- |
| **ID** | `[#84f095]` |
| **Slug** | `git-transport-timeouts-redirect-auth-and-checkout-safety` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Security & Reliability — Git Adapter (`adapter-git`, `domain`) |
| **Affected Crates / Files** | `domain`, `application`, `adapter-git` (`crates/adapter-git/src/{remote,working_copy,verify}.rs`, `crates/domain/src/repository/path.rs`, `crates/application/src/serving/start.rs`) |
| **Vendor Consensus** | **3-Vendor Convergence** (Gemini Neon XHigh Security caught `reqwest` 30s total timeout, working-copy traversal/case-collision & full-history swap re-hashing; Grok 4.7 xhigh caught cross-host redirect Git token leak; Claude Opus xhigh caught server working-copy edit blocking live swaps) |
| **Evidence Class** | `READ` (WhisperCMS + `gix-transport 0.63` / `gix-protocol 0.69` verified), `INFERRED` (>30s clone abort & redirect token leak) |
| **Effort** | **M (2–4 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 `reqwest::ClientBuilder::timeout(silent)` sets a 30-second *total* HTTP cutoff, breaking real clones and fetches
`Patience::default()` configures `silent = 30s` (intended for an idle server sending zero bytes) and `whole = 10m` (or `Duration::MAX` for initial `clone_into`) (`READ`: [crates/adapter-git/src/remote.rs](../../crates/adapter-git/src/remote.rs), `L165-L179`, `L280-L282`):

```rust
// crates/adapter-git/src/remote.rs:165-179
/// The `reqwest` options that give up a server that sends nothing for as long as `silent`, and that trust the PEM root
/// certificate `pem`, if there is one, as well as the platform's.
fn client(pem: Option<Arc<[u8]>>, silent: Duration) -> http::reqwest::Options {
    http::reqwest::Options {
        configure_client: Some(Box::new(
            move |builder: reqwest::blocking::ClientBuilder| -> gix::Result<_> {
                let certificates =
                    { pem.iter() }.flat_map(|pem| reqwest::Certificate::from_pem_bundle(pem));
                Ok({ builder.timeout(silent) }.tls_certs_merge(certificates.flatten()))
            },
        )),
        // With one, no redirect would be followed.
        configure_request: None,
    }
}
```

In `reqwest::blocking::ClientBuilder`, `.timeout(silent)` sets the **total end-to-end HTTP request deadline** (connect + headers + entire packfile body), **not** an idle socket read timeout (`READ`). Any HTTPS `clone_into` or `fetch` whose `/git-upload-pack` download takes longer than 30 seconds aborts with `GitError::Unreachable` (`INFERRED`). (`crates/adapter-git/tests/it/time_limits.rs:25-30` missed this because it only tested `silent = 5m, whole = 300ms`.)

### 1.2 Cross-host HTTPS redirect leaks `git.remote.token` (`Action::Get` ignores `context.url`)
Redirects are left enabled (`configure_request: None`), and `answer()` hands out the stored PAT/deploy token without inspecting `context.url` (`READ`: [crates/adapter-git/src/remote.rs](../../crates/adapter-git/src/remote.rs), `L181-L197`):

```rust
// crates/adapter-git/src/remote.rs:181-196
fn answer(action: Action, asked: &Asked, credentials: &impl RemoteCredentials) -> Option<Outcome> {
    match action {
        Action::Get(context) => {
            asked.requested.set(true);
            match credentials.token() {
                Ok(Some(token)) => {
                    asked.given.set(true);
                    Some(Outcome {
                        credentials: Credentials::UsernamePassword {
                            username: TOKEN_USER.to_owned(),
                            password: String::from_utf8_lossy(token.expose()).into_owned(),
                            oauth_refresh_token: None,
                        },
                        next: context.into(),
                    })
                }
```

When an unauthenticated initial `info/refs` request encounters a cross-host HTTPS redirect (`FollowRedirects::Initial` in `gix-transport 0.63`) and the redirected host responds `401 Unauthorized`, `gix-protocol` invokes `Action::Get(context)` with the **redirected** `context.url`, and `answer()` transmits the site's `git.remote.token` to that foreign origin (`READ` / `INFERRED`).

### 1.3 Unvalidated working-copy path joins, symlink traversal & permanent case-collision checkout wedge
`working_copy::on_disk` performs raw `Path::join` without `RepositoryPath::new` validation, symlink-free parent traversal, or case-folded tree collision checks (`READ`: [crates/adapter-git/src/working_copy.rs](../../crates/adapter-git/src/working_copy.rs), `L90-L94`):

```rust
// crates/adapter-git/src/working_copy.rs:90-94
fn on_disk(clone: &GixRepository, path: &BString) -> PathBuf {
    path.split_str("/").fold(clone.path.clone(), |disk, part| {
        disk.join(part.to_str_lossy().as_ref())
    })
}
```

1. Initial `clone_into` checks out `trusted` before path verification runs; any `..`, `.git/...`, backslash, or pre-existing parent directory symlink writes outside the working copy or into `.git/` (`INFERRED`).
2. Two case-colliding paths in a Git tree (`content/Post.md` and `content/post.md`) overwrite each other on macOS APFS / Windows NTFS, causing `differences()` to fail permanently with `GitError::WorkingCopyChanged` (`INFERRED`).
3. `RepositoryPath::component` (`crates/domain/src/repository/path.rs:133`, `READ`) blocks `.git` and `git~1`, but misses Windows 8.3 `git~2`..`git~9` and Unicode `Cf` format characters (`\u{200C}`, `\u{200D}`, `\u{FEFF}`).

### 1.4 Full-history SHA-1 blob re-hashing & working-copy blocking on live blue-green swaps
Every live blue-green swap (`Branches::Followed`) runs `check_integrity()`, which walks and re-hashes **every historical commit, tree, and media blob ever committed** (`READ`: [crates/adapter-git/src/verify.rs](../../crates/adapter-git/src/verify.rs), `L40-L62`; [crates/application/src/serving/start.rs](../../crates/application/src/serving/start.rs), `L494-L499`, `L725-L735`), and treats a stray hand-edited file in the server's unused working copy (`verify.rs:61`) as fatal `StartError::Damaged`, blocking emergency policy revocations (`INFERRED`).

---

## 2. Real-World Impact

- **Broken Initial Clone / Large Media Fetch Over Real Networks**: Any repository taking >30 seconds over HTTPS fails to clone or pull (`INFERRED`).
- **Git Token Exfiltration & Cross-Platform Wedge**: Cross-host redirects can leak `git.remote.token`, and macOS/Windows repositories permanently wedge on case collisions (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Use idle socket timeouts instead of a 30s total transfer cutoff** (`crates/adapter-git/src/remote.rs`):
   - Replace `builder.timeout(silent)` with `builder.connect_timeout(silent).read_timeout(silent)` (or `reqwest`'s idle-read wrapper / bounded chunk progress), leaving total transfer time governed solely by `within(limit, &late, ...)` (`whole = 10m` for fetches, `Duration::MAX` for initial `clone_into`).
2. **Pin `Action::Get(context)` credentials strictly to the configured remote origin** (`crates/adapter-git/src/remote.rs`):
   - Parse the configured `RepositorySource::Remote` origin (`scheme == "https"`, normalized `host`, explicit/default `port`) and verify `context.url` matches `(scheme, host, port)` before returning `git.remote.token`. Return `None` (and log a warning) on any cross-origin credential prompt.
3. **Harden `working_copy` and `RepositoryPath`** (`crates/adapter-git/src/working_copy.rs`, `crates/domain/src/repository/path.rs`):
   - Validate every tracked path through `RepositoryPath::new` inside `working_copy`, reject case-folded collisions across any tree before checkout/commit verification, verify every ancestor directory component from `clone.path` via `symlink_metadata` (`!file_type().is_symlink()`), and extend `RepositoryPath::component` to block `git~[0-9]+` and Unicode `Cf` format characters.
4. **Scope live-swap integrity walks and warn on unused server working-copy drift** (`crates/adapter-git/src/verify.rs`, `crates/application/src/serving/start.rs`):
   - On live swaps (`Branches::Followed`), stop `verify::walk` at already-verified ancestor commits (checking only newly reachable commits/trees/blobs), reserving full-history object re-hashing for cold startup and `whisper integrity`.
   - Since `whisper serve` reads configuration, extensions, and content directly from verified Git commit trees (`CommitContent`, `CommitPackages`, `CommitFiles`) and never from the checked-out working tree, downgrade `WorkingCopyChanged` during live `serve` swaps to a warning + metric rather than blocking configuration/policy swaps.

---

## 4. Verification & Contract Tests

1. **Slow-but-active >30s transfer test** in `crates/adapter-git/tests/it/time_limits.rs`: configure `silent = 200ms, whole = 5s` and stream packfile chunks every `80ms` for `600ms` total; assert `fetch` and `clone_into` succeed while a `300ms` stall still fails.
2. **Cross-host redirect credential test**: serve a `302` redirect from `https://origin-a.test/repo.git/info/refs` to `https://origin-b.test/repo.git/info/refs` returning `401`; assert `origin-b.test` never receives `Authorization`.
3. **Working-copy symlink, `git~2`, and case-collision tests**: assert symlinked parent dirs and `Post.md`/`post.md` collisions are cleanly rejected without writing outside `clone.path` or wedging future updates.
