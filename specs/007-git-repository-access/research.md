# Research: Git Repository Access

Decisions for feature 07, each with its rationale and the alternatives rejected. Probes were run
against the workspace on 2026-12-17 and then reverted.

## R1. Git library and its features

- **Decision:** Keep `gix` 0.91 (already used by `adapter-git` for `whisper init`, feature 04 R8)
  and enable `blocking-network-client`, `blocking-http-transport-reqwest-rust-tls`, `index`,
  `fsck`, and `credentials`, with default features still off. Every repository is opened with
  `gix::open::Options::isolated()`, so neither the user's nor the system's Git configuration is
  read (FR-016).
- **Rationale:** One Git implementation for the whole adapter; pure Rust apart from the TLS crypto
  backend (R3). The probe added 282 crates to `adapter-git`'s tree (shared with the existing
  telemetry stack where possible); advisories and sources pass.
- **Not enabled:** `worktree-mutation` (it pulls in `gix-status`, `gix-diff`, attributes and
  filters, 110 more crates, and its checkout applies the repository's filters, which FR-016 forbids;
  see R6) and `status` (R7 needs only the index).
- **Alternatives:** `git2` (libgit2, C, OpenSSL on Linux; rejected for the C dependency and
  `unsafe` surface); shelling out to `git` for everything (rejected: a runtime dependency on the
  Git CLI for remote access and parsing its output).

## R2. Dependency policy consequences

- **Decision:** Three reviewed `deny.toml` changes, each with a reason, recorded in
  `docs/contributing/engineering-standards.md` in the same change:
  - a licence exception for the single crate `webpki-root-certs` (CDLA-Permissive-2.0: Mozilla's
    root certificate data, used by `rustls-platform-verifier` on platforms without a usable system
    store). It is an exception for that crate, not a new allowed licence.
  - `skip` `hashbrown@0.14`: `gix-tempfile` uses `dashmap` 6, which uses `hashbrown` 0.14,
    whenever `gix`'s network client is on; remove when `gix` moves off `dashmap` 6.
  - `skip` `windows-link@0.100`: `rustls-platform-verifier` uses `jni` 0.22, which uses it (the
    Android verifier path); remove when `jni` follows `windows-sys`.
- **Alternatives:** the curl transport (`blocking-http-transport-curl-rustls`): libcurl is C and
  brings its own TLS build; rejected. Allowing CDLA-Permissive-2.0 globally: rejected in favour of a
  one-crate exception.

## R3. TLS and trusted roots

- **Decision:** `reqwest` 0.13 with rustls (already in the tree through `opentelemetry-otlp`), its
  default `aws-lc-rs` provider, and `rustls-platform-verifier`, so certificates are checked against
  the platform's trust store. `GixRepositories::with_trusted_certificate(pem)` adds one more root
  certificate for a self-hosted Git server with a private certificate authority. The binary sets it
  from the optional local setting `repository_certificate`, a PEM file relative to the settings
  file (an unreadable or invalid file exits 78), and the HTTPS tests, including the `whisper pull`
  process tests, use it for their throwaway authority (R11). Amended during implementation, with
  the user's approval: without the setting no process test could reach a token-protected remote. It is
  applied through `gix`'s reqwest `configure_client` hook, a closure, so no trait object is written
  in workspace code.
- **Rationale:** `gix`'s reqwest backend ignores `http.sslCAInfo` (checked in
  `gix-transport` 0.63 `reqwest/remote.rs`), so the hook is the only way to trust an extra root.
  `aws-lc-sys` builds from C; the probe built in 18 s on macOS, and CI builds it on Linux and
  Windows already for nothing else, so the first CI run confirms it there.
- **Alternatives:** `ring` as the provider (needs `rustls-no-provider` plus a preconfigured TLS
  client; more code for no safety gain); `GIT_SSL_CAINFO` (ignored by the reqwest backend).

## R4. Remote addresses and credentials

- **Decision:** Local paths and `https://` addresses are supported. SSH addresses (`ssh://`,
  `user@host:path`) are refused before any network or process activity with
  `GitError::UnsupportedRemote` (exit 78), naming HTTPS with a stored token as the alternative
  (clarification). Credentials are supplied through `gix`'s credentials callback, so the token is
  read **only when the server asks for credentials** (an HTTP 401). The application passes a
  `RemoteCredentials` value that reads `git.remote.token` for the chosen environment with
  `read_secret(TrustedReader::GitRemote, …)` on demand; the adapter receives the token as a
  `SecretValue` and gives it to `gix` as the password, with the fixed user name `x-access-token`
  (accepted by GitHub, GitLab, Gitea, Forgejo, and Azure DevOps for personal and project tokens).
- **Rationale:** A public or local remote never touches the secrets store or its key. The token is
  never written into a URL, the repository's configuration, or a credential helper; `gix`'s
  credential helpers are not consulted because the callback replaces them.
- **Before the first clone (spec FR-016b, amended):** with no repository in the site directory there
  is no `site.toml`, so `whisper secret` loads the instance settings alone (`load_settings`), accepts
  any valid environment name, and requires `--environment`. The application's secrets use cases
  take `SiteEnvironments::Defined(&[EnvironmentName])` or `SiteEnvironments::Unknown` instead of a
  slice; `Unknown` accepts any name and has no default. Once a repository exists, both commands
  check environments against its `site.toml` exactly as before. After a clone, a `--environment`
  the new `site.toml` does not define gives a warning on stderr; the exit status is unchanged.
- **Limitation (recorded in docs):** Bitbucket repository tokens need the user name
  `x-token-auth`; a user-name setting can come with SSH support later.
- **Alternatives:** embedding the token in the URL (leaks into errors and the remote config);
  reading the token eagerly (opens the secrets store for public remotes).

## R5. Local-path remotes need the `git` program

- **Decision:** A local path is fetched through `gix`'s file transport, which runs Git's own
  `git-upload-pack`. `docs/guide/usage.md` states that a local-path repository needs Git installed; a
  missing program is reported as `GitError::Unreachable` (exit 69) naming it.
- **Rationale:** `gix` has no server-side pack negotiation; this is how `gix` (and `git` itself)
  fetches from a path. The program is found on `PATH`, not configured by the repository, so FR-016
  holds.
- **Alternatives:** copying object directories (no integrity or negotiation); rejected.

## R6. Writing the working copy ourselves

- **Decision:** `adapter-git` writes working-copy files from a commit's tree with its own small
  routine: each blob is written exactly as committed, through a temporary file and a rename;
  executable blobs get mode 0755 on Unix; a link is written as a regular file holding its target (as
  Git does with `core.symlinks=false`), never as a link; submodule entries are skipped and reported.
  The index is then rebuilt from the tree with `gix`'s `index` feature, so `git status` agrees.
  - **Clone:** fetch, then write the default branch's tree into the empty working copy.
  - **Pull:** for the checked-out branch, if it moved, write only the paths that differ between the
    old and new trees (added or changed files written, removed files deleted, emptied directories
    removed), then rebuild the index.
- **Crash safety:** before changing any file, the adapter records the target commit in
  `.git/whisper/checkout`; it removes the record after the index is written. When `open` finds the
  record, the previous update was interrupted, and the next pull rewrites every tracked path to the
  recorded commit before anything else (FR-007). A pull refuses to update a working copy whose
  tracked files differ from the checked-out commit when no such record exists, so an operator's
  edits are never overwritten (reported as `GitError::WorkingCopyChanged`, exit 65).
- **Rationale:** No filters, attributes, hooks, or LFS are ever run (FR-016), by construction.
  Fewer dependencies (R1). One code path for clone and pull.
- **Alternatives:** `gix` `worktree-mutation` (applies filters; heavy); checking out into a fresh
  directory and swapping (the working copy holds `.git`, so a swap is not atomic either).

## R7. Integrity

- **Decision:** `SiteRepository::verify` runs three checks and returns every problem:
  1. **Branches:** each environment's branch resolves to a commit (`MissingBranch`).
  2. **Objects:** one walk from each environment's head visits every commit, tree, and blob in its
     history once: a missing object is `MissingObject`, naming the environment and kind; an object
     that cannot be read, whose content does not hash to its id, or that does not decode is
     `DamagedObject`. (Changed during implementation: the walk replaces `verify_integrity` and
     `gix-fsck`, so it checks exactly the objects that can be served, decodes them too, and needs
     no `fsck` feature; a damaged pack is found through the objects read from it.)
  3. **Working copy:** every tracked path of the checked-out commit's tree is hashed from disk and
     compared with its blob id; changed and missing files are reported (`ChangedFile`,
     `MissingFile`), untracked files are ignored, and an interrupted-update record is reported
     (`UnfinishedUpdate`).
- **Rationale:** Covers FR-008 exactly, read-only by construction (opened read-only; nothing
  written). SC-004's 5,000-commit, 10,000-file target is checked by a timing test (R12).
- **Alternatives:** shelling out to `git fsck` (Git CLI at runtime, output parsing); `gix-status`
  (heavier, applies filters).

## R8. Branches, remote refs, and fast-forwards

- **Decision:**
  - Clone fetches the remote's default branch first (its `HEAD`), checks it out, reads `site.toml`
    from it to learn the environments, then fetches each environment branch. Each environment branch
    gets a local branch `refs/heads/<branch>`; the remote's are mirrored under
    `refs/remotes/origin/<branch>` with forced refspecs, so they always show the remote's state.
  - Pull fetches the environment branches named by the current `site.toml` (so a newly mapped branch
    is fetched), then the **use case** decides each branch: current (same commit), fast-forward (the
    local commit is an ancestor of the remote's), or refused (otherwise). The adapter answers the
    ancestry question and then moves all accepted local branches in **one reference transaction**,
    so a failure leaves every branch at its old commit (FR-007). The working copy is updated after
    the transaction (R6).
  - The decision rule is pure code in `application`, tested exhaustively with the fake.
- **Rationale:** Rewritten history never replaces a local branch (SC-002); remote-tracking refs keep
  the evidence for the report. The review branch is not mapped to an environment and is not fetched.
- **Alternatives:** `git pull`-style merging (never wanted on a server); deciding fast-forwards in
  the adapter (puts policy outside the application circle).

## R9. Reading environments

- **Decision:** `RepositoryPath` (domain) is a validated relative path: 1–4,096 bytes of UTF-8,
  components separated by `/`, none empty, `.` or `..`, no `\`, no NUL, not absolute, no drive
  prefix. Reads resolve the environment's branch to its head commit, walk the tree to the path, and
  return the blob's bytes or the directory's entries (name, kind: file, executable file, directory,
  link, submodule), sorted by name. Links are reported as entries but never followed or read
  (`NotAFile`). Files over 16 MiB are refused from the object header, before the blob is read
  (`TooLarge { size }`).
- **Rationale:** FR-012–FR-015; reading from commits keeps the working copy out of the read path
  (spec User Story 3).

## R10. Exit statuses

| Status | `whisper pull` | `whisper integrity` |
| ------ | -------------- | ------------------- |
| 0 | every branch moved or current | sound |
| 1 | I/O failure | I/O failure |
| 2 | usage, unknown or missing `--environment` | usage |
| 65 | a branch refused (rewritten history) or missing on the remote, working copy changed, or repository damaged | unsound |
| 66 (new: `NoInput`) | — | no repository in the site directory |
| 69 | remote unreachable, or `git-upload-pack` missing for a local path; a secrets key unavailable | — |
| 73 | clone destination exists and is not an empty directory | — |
| 77 | credentials refused by the remote; wrong secrets key | — |
| 78 | invalid settings or site configuration; no `repository` to clone from; SSH remote | invalid settings or site configuration |

66 is new (`EX_NOINPUT`); it goes into `docs/contributing/observability.md`'s outcome list (`no_input`).

## R11. Testing remotes

- **Decision:**
  - **Fixtures:** `testkit::git` builds repositories with the `git` program (isolated with
    `GIT_CONFIG_NOSYSTEM=1`, an empty `GIT_CONFIG_GLOBAL`, and fixed identity and dates): commits on
    named branches, history rewrites, corrupt objects. `git` is already on every CI runner and is
    required for local-path remotes anyway (R5).
  - **HTTPS server:** `testkit::git::HttpsServer` serves a bare repository with Git's
    `git http-backend` (smart HTTP) through `tiny_http` 0.12 on loopback, behind a small rustls 0.23
    TLS front, with a throwaway certificate authority and server certificate made by `rcgen` 0.14.
    It requires Basic authentication with a given token, and records whether credentials were sent.
    `tiny_http`'s own TLS feature is not used (it pins rustls 0.20).
  - These are dev-only: `testkit` is used only as a dev-dependency.
- **Rationale:** Real smart-HTTP negotiation and authentication on all three platforms, offline.
  Covers credentials refused, credentials accepted, no token stored, and an untrusted certificate.
- **Alternatives:** a public test remote (network in CI, flaky); mocking `gix` (tests the mock).

## R12. Performance

- **Decision:** A release-mode timing test, as in features 05 and 06, builds a repository with
  5,000 commits and 10,000 files, checks integrity in under 30 s, and reads 1 MiB files from an
  environment, asserting p95 under 50 ms (SC-004). Debug-mode runs use the same relaxed bound as
  earlier timing tests.

## R13. Telemetry

- **Decision:** Span `whisper.git.operation` with `operation` (`open`, `clone`, `pull`, `verify`,
  `read`, `list`), `outcome`, and, where relevant, `environment` and `branch`; counter
  `whisper.git.operations` (`operation`, `outcome`); histogram `whisper.git.duration` in seconds
  (`operation`) for `clone`, `pull`, and `verify`. Paths, file contents, remote credentials, and
  remote addresses with user information are never recorded. Added to the telemetry catalogue and
  `docs/contributing/observability.md`.
