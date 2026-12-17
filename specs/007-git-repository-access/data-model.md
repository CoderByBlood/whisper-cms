# Data Model: Git Repository Access

Types are grouped by circle. Every type in `domain` is built only through checked constructors and
holds no I/O. Errors name the rule broken and the offending value (never a credential).

## Domain (`domain::repository`)

### `CommitId`

- A commit's object id: 40 lowercase hexadecimal characters (SHA-1; `gix` is built with `sha1`).
- `CommitId::parse(&str) -> Result<CommitId, InvalidValue>`; `as_str()`; `short()` (first 12
  characters, for messages).
- Rule: `InvalidValue::CommitId` for anything else.

### `RepositoryPath`

- A path inside a commit's tree (research R9).
- Rules: 1–4,096 bytes of UTF-8; components separated by `/`; no empty component (so no leading,
  trailing, or doubled `/`); no component `.` or `..`; no `\`, NUL, or `:`; not starting with a
  drive prefix.
- `RepositoryPath::new(&str) -> Result<RepositoryPath, InvalidValue>` (`InvalidValue::RepositoryPath
  { reason }`); `RepositoryPath::root()` for the top of the tree; `join(&str)`; `components()`;
  `as_str()`. `Display` shows the path.

### `EntryKind`

- `File`, `ExecutableFile`, `Directory`, `Link`, `Submodule`.

### `TreeEntry`

- `name: String` (one component), `kind: EntryKind`.
- Lists are sorted by name (byte order).

### `EnvironmentHead`

- `environment: EnvironmentName`, `branch: BranchName`, `commit: Option<CommitId>` (`None` when
  the branch does not exist).

### `BranchUpdate`

- `environment: EnvironmentName`, `branch: BranchName`, `before: Option<CommitId>`,
  `after: Option<CommitId>`, `status: UpdateStatus`.
- `UpdateStatus`: `Current` (before = after), `Created` (before is `None`), `FastForward`,
  `Refused` (the remote's commit does not contain `before`; `after` holds the remote's commit, and
  the local branch stays at `before`), `Missing` (the remote has no such branch; local unchanged).

### `PullOutcome`

- `updates: Vec<BranchUpdate>` in environment-name order; `working_copy: WorkingCopyUpdate`
  (`Unchanged`, `Updated { from, to }`, `Finished { to }` for an interrupted update completed).
- `refused() -> impl Iterator<Item = &BranchUpdate>`; `is_clean()` when nothing was refused or
  missing.

### `IntegrityProblem`

| Variant | Fields | Meaning |
| ------- | ------ | ------- |
| `MissingBranch` | `environment`, `branch` | the branch does not resolve to a commit |
| `MissingObject` | `environment`, `object` (hex id), `kind` | an object in the environment's history is absent |
| `DamagedObject` | `object`, `reason` | the object cannot be read (as from a corrupt pack), its content does not hash to its id, or it does not decode |
| `ChangedFile` | `path` | a tracked file differs from the checked-out commit |
| `MissingFile` | `path` | a tracked file is absent from the working copy |
| `UnfinishedUpdate` | `target: CommitId` | an interrupted working-copy update is recorded |

### `IntegrityReport`

- `heads: Vec<EnvironmentHead>`, `checked_out: Option<(BranchName, CommitId)>`,
  `problems: Vec<IntegrityProblem>` (in the order found: branches, objects, working copy).
- `is_sound()` when `problems` is empty.

### `InvalidValue` additions

- `CommitId`, `RepositoryPath { reason }`.

## Application (`application::repository`)

### Ports

```rust
pub trait SiteRepositories {
    type Repository: SiteRepository;
    /// The repository at `path`, or `None` when there is none. Never contacts a remote.
    fn open(&self, path: &Path) -> Result<Option<Self::Repository>, GitError>;
    /// Clones `source` into `path` (which must not exist or be an empty directory): its default
    /// branch, checked out, then `branches`. Nothing is left at `path` on failure.
    fn clone_from(
        &self,
        source: &RepositorySource,
        path: &Path,
        branches: impl Fn(&Self::Repository) -> Result<Vec<BranchName>, GitError>,
        credentials: &impl RemoteCredentials,
    ) -> Result<Self::Repository, GitError>;
}

pub trait SiteRepository {
    fn head(&self, branch: &BranchName) -> Result<Option<CommitId>, GitError>;
    fn checked_out(&self) -> Result<Option<(BranchName, CommitId)>, GitError>;
    /// Fetches `branches` from `source` into the remote-tracking refs; returns each remote commit.
    fn fetch(&self, source: &RepositorySource, branches: &[BranchName],
             credentials: &impl RemoteCredentials)
        -> Result<Vec<(BranchName, Option<CommitId>)>, GitError>;
    fn contains(&self, descendant: &CommitId, ancestor: &CommitId) -> Result<bool, GitError>;
    /// Moves every branch in one transaction: all or none.
    fn move_branches(&self, moves: &[(BranchName, Option<CommitId>, CommitId)]) -> Result<(), GitError>;
    /// Makes the working copy match the checked-out branch's commit (research R6).
    fn update_working_copy(&self) -> Result<WorkingCopyUpdate, GitError>;
    fn verify(&self, environments: &Environments) -> Result<IntegrityReport, GitError>;
    fn list(&self, commit: &CommitId, path: &RepositoryPath) -> Result<Vec<TreeEntry>, GitError>;
    fn read(&self, commit: &CommitId, path: &RepositoryPath, limit: u64) -> Result<Vec<u8>, GitError>;
}

/// Supplies a credential only when a remote asks for one (research R4).
pub trait RemoteCredentials {
    fn token(&self) -> Result<Option<SecretValue>, GitError>;
}
```

All methods are statically dispatched; the fakes and the `gix` adapter implement them.

### `GitError` (`thiserror`)

| Variant | Exit | Meaning |
| ------- | ---- | ------- |
| `NoRepository { path }` | 66 | no repository at the site directory |
| `NoSource` | 78 | nothing to clone from: no `repository` setting |
| `UnsupportedRemote { address }` | 78 | an SSH address (research R4) |
| `DestinationNotEmpty { path }` | 73 | clone target exists and is not an empty directory |
| `Unreachable { address, reason }` | 69 | the remote cannot be reached, or `git-upload-pack` is missing |
| `CredentialsRefused { address, token_stored: bool }` | 77 | the remote refused the credentials (or asked for some when none is stored) |
| `Credentials(SecretsError)` | per `SecretsError` | the token could not be read |
| `WorkingCopyChanged { paths }` | 65 | a pull would overwrite tracked files changed outside Git |
| `Damaged { reason }` | 65 | the repository cannot be read (corrupt objects or refs) |
| `UnknownEnvironment { environment }` | 2 | not in `site.toml` |
| `EnvironmentRequired { defined }` | 2 | a token is needed, the site defines several environments, and `--environment` was not given |
| `RefusedPath { environment, path, reason }` | 65 | a read path is not a `RepositoryPath` (FR-014, FR-015) |
| `MissingBranch { environment, branch }` | 65 | the environment's branch does not exist |
| `NotFound { environment, path }` | 65 | no such path in the environment's head |
| `NotAFile { environment, path, kind }` / `NotADirectory { … }` | 65 | wrong kind; links are never read |
| `TooLarge { environment, path, size }` | 65 | over the 16 MiB read limit |
| `Io { path, reason }` | 1 | file system failure |
| `InvalidCertificate { reason }` | 78 | `with_trusted_certificate` was given text that is not a PEM certificate |

Addresses in errors are the `RemoteAddress` display, which carries no password (feature 04 refuses
user information in HTTPS addresses).

### Use cases

- `InstanceSettings::repository_certificate() -> Option<&Path>` (`domain::configuration`): the
  optional local setting `repository_certificate`, a PEM file of one more certificate authority to
  trust for HTTPS remotes, resolved against the settings file's directory (research R3).
- `load_settings(files, metrics, location, overrides) -> Result<InstanceSettings, Invalid>`
  (`application::configuration`): the instance settings alone, with the same validation, span, and
  metrics as `load`, for a site directory that has no repository yet.
- `open_or_clone(repositories, settings, credentials, metrics) -> Result<(R, bool), GitError>`:
  opens; else clones (FR-001–FR-003); `bool` is whether it cloned. A clone fetches the remote's
  default branch and checks it out; the other environment branches arrive at the first pull,
  once `site.toml` names them. A remote `HEAD` that is detached or names something other than a
  branch is `Damaged`. The callers load `site.toml` with `load_site` afterwards.
- `pull(repository, source, environments, credentials, metrics) -> Result<PullOutcome, GitError>`:
  fetches; decides each branch with `decide(before, after, contains)` (pure: `Current`, `Created`,
  `FastForward`, `Refused`, `Missing`); moves the accepted ones in one transaction; updates the
  working copy, which also finishes an unfinished update (`WorkingCopyUpdate::Finished`). A pull
  with any `Refused` or `Missing` branch is not clean (`PullOutcome::is_clean`; exit 65).
- `check_integrity(repository, environments, metrics) -> Result<IntegrityReport, GitError>`.
- `environment_head(repository, environments, name) -> Result<EnvironmentHead, GitError>`.
- `list_environment(repository, environments, name, path: &str) -> Result<Vec<TreeEntry>, GitError>`,
  `read_environment(repository, environments, name, path: &str) -> Result<Vec<u8>, GitError>`
  (limit 16 MiB, `READ_LIMIT`). The path is checked as a `RepositoryPath` first; a refused path is
  `GitError::RefusedPath`, naming the environment.
- `SecretCredentials { store, keys, metrics, environment }` implements `RemoteCredentials` with
  `read_secret(TrustedReader::GitRemote, environment, "git.remote.token")`; `SecretsError::Missing`
  becomes `Ok(None)`.

### `SiteEnvironments` (`application::secrets`, changed from feature 06)

- `Defined(&[EnvironmentName])`: the site's environments, from `site.toml`; a name outside them is
  `SecretsError::UnknownEnvironment`, and one environment is the default (unchanged).
- `Unknown`: no repository yet; any valid `EnvironmentName` is accepted and there is no default.
  An invalid name is the new `SecretsError::InvalidEnvironment { environment, reason }` (exit 2,
  kind `invalid_environment`).
- `set_secret`, `site_environment`, and the `whisper secret` commands take it in place of
  `&[EnvironmentName]` (research R4).

### Telemetry catalogue

- `GIT_OPERATIONS: Counter` (`whisper.git.operations`; labels `operation`, `outcome`).
- `GIT_DURATION: Histogram` (`whisper.git.duration`, seconds; label `operation`).
- Span name `whisper.git.operation`.

## Adapter (`adapter-git`)

- `GixRepositories` (existing, gains `SiteRepositories`) and `GixRepository` (`SiteRepository`).
- `GixRepositories::with_trusted_certificate(pem: &str) -> Result<Self, GitError>` (research R3).
  The binary passes the file named by the `repository_certificate` setting.
- `GixRepositories::interrupted(after_files: usize) -> Self`: every working-copy update stops with
  `GitError::Io` after the record is written and `after_files` files are changed, as a crash would; for
  crash tests only, never used by binaries (as `FileSecretsStore::interrupted`, feature 06).
- Working-copy record: `.git/whisper/checkout`, holding the target commit id (research R6). The
  commit the working copy holds is kept in `.git/whisper/working-copy`. A directory where a file
  is to be written is removed only when empty; untracked files in it stop the update (`Io`).

## CLI (`whisper`)

- `whisper pull [--environment NAME] [--format text|json]` and
  `whisper integrity [--format text|json]`, with the common `--settings`, `--site-dir`, and
  logging options (contracts/whisper-cli.md).
- `ExitStatus::NoInput` (66, outcome `no_input`).

## State transitions

```text
Branch on pull:  before ──(remote = before)──────────────▶ Current
                 None   ──(remote present)───────────────▶ Created
                 before ──(remote contains before)───────▶ FastForward (moved)
                 before ──(remote does not contain it)───▶ Refused (unchanged)
                 before ──(remote has no such branch)────▶ Missing (unchanged)

Working copy:    clean ──record target──▶ updating ──index written, record removed──▶ clean
                 updating ──(crash)──▶ record found by the next pull's update ──rewrite all──▶ clean
```
