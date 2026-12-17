# Data Model: Commit Signer Verification

Types are listed by crate. "New" types are added; "changed" types gain what is listed. Every type is
immutable once built, and every constructor that can fail returns `InvalidValue` (domain) or a typed
error (application).

## Domain (`domain`)

### Policy (`domain::policy`)

- **`SigningKey`** (new): a validated OpenSSH public key.
  - `parse(text: &str) -> Result<SigningKey, InvalidValue>`: `<type> <base64> [comment]`; `type` is
    one of `ssh-ed25519`, `sk-ssh-ed25519@openssh.com`, `ecdsa-sha2-nistp256`,
    `ecdsa-sha2-nistp384` (research R1, R10); the base64 decodes; the blob's first field names the
    same type. RSA and every other type: `InvalidValue::UnsupportedKey`.
  - `from_blob(blob: Vec<u8>) -> Result<SigningKey, InvalidValue>`: the same checks on a key's wire
    form, as a signature carries it.
  - `fingerprint() -> &KeyFingerprint`, `kind() -> &str`, `blob() -> &[u8]`. The comment is not kept.
- **`KeyFingerprint`** (new): `SHA256:` and the unpadded base64 of the blob's SHA-256;
  `Display` gives that text. Ordered and hashable.
- **`AdminIdentity`** (changed): `keys: Vec<SigningKey>` (empty by default) and `keys()`.
- **`PolicySet`** (changed): `signer(&KeyFingerprint) -> Option<&AdminIdentity>`. `PolicySet::new`
  takes the signer rules as a fifth argument, keeps them (`signer_rules() -> &[SignerRule]`), and
  refuses a key held by two admins (`InvalidValue::DuplicateKey { key, first, second }`) and a rule
  naming a role or admin that is not defined (`UnknownRole`, `UnknownAdmin { admin }`).
- **`Grant::new`** (changed): refuses `repository.change` (`InvalidValue::PathActionInRole`), so a
  role can never grant it.
- **`SignerRule`** (new): `paths: Vec<PathPattern>`, `roles: BTreeSet<RoleName>`,
  `admins: BTreeSet<IdentityName>`, `source: String` (its file) and its index; `rule() -> RuleId`
  (`<file>#rules[<index>]`). At least one path and at least one role or admin.
- **`PathPattern`** (new): `parse(&str)`: non-empty, at most 4,096 bytes, no leading `/`, no `\`;
  `*` matches any characters including `/` (research R9). `as_str()`.
- **`Action::RepositoryChange`** (new, `repository.change`, kind admin, scope `Path`).
- **`Scope::Path`** and **`Resource::Path(String)`** (new): the path a `repository.change` question
  is about.
- **`InvalidValue`** (changed): `UnsupportedKey`, `InvalidKey`, `DuplicateKey`, `InvalidPattern`,
  `NoSigners`, `UnknownAdmin`, `PathActionInRole`.

### Repository (`domain::repository`)

- **`RefusalReason`** (new), in the order checked (spec edge case):
  - `ReversedMerge` — found before any commit is judged: the branch's last verified commit is not
    on the first-parent line of its new commit (research R5 "Main line").
  1. `UnrelatedHistory` — no parent in the verified history (research R3).
  2. `Unsigned`.
  3. `UnsupportedSignature` — not an SSH signature, or an RSA or unknown key type.
  4. `BadSignature` — not valid for the commit's content, or not in the `git` namespace.
  5. `UnknownSigner` — no admin in the parent's policy holds the key.
  6. `DisabledSigner`.
  7. `InvalidParentPolicy` — the policy judging the commit is invalid (only the trusted commit's can
     be; research R4).
  8. `RefusedPath { path: String }` — a changed path `RepositoryPath` refuses (research R8).
  9. `NotAuthorized { path: String, rule: Option<RuleId> }` — the first changed path the signer may
     not change, and the forbidding rule if one decided it.
  10. `InvalidPolicy` — the commit's own `policy/` is invalid (FR-011).

  `kind() -> &'static str`: `reversed_merge`, `unrelated_history`, `unsigned`, `unsupported_signature`,
  `bad_signature`, `unknown_signer`, `disabled_signer`, `invalid_parent_policy`, `refused_path`,
  `not_authorized`, `invalid_policy`.
- **`CommitVerdict`** (new): `Accepted { signer: IdentityName, key: KeyFingerprint }` or
  `Refused(Refusal)`.
- **`Refusal`** (new): `commit: CommitId`, `signer: Option<IdentityName>`,
  `key: Option<KeyFingerprint>`, `reason: RefusalReason`. `Display` gives the report text, with
  control characters in paths escaped.
- **`BranchUpdate`** (changed): `verified: usize` (commits accepted on the way to where the branch
  now is), `refusal: Option<Refusal>` (the first refused commit after it, if any), and
  `remote: Option<CommitId>` (the remote's commit, which a stopped branch did not reach).
- **`UpdateStatus`** (changed): `remote()` moves to `BranchUpdate.remote`; `Restored { from, to }`
  (`restored`) is a branch moved back from an unverified commit to its stop. A branch stopped by a refusal is `FastForward` to its stop, or
  `Current`/`Created` when it did not move past it.
- **`PullOutcome::is_clean`** (changed): also false when any update has a refusal.
- **`IntegrityProblem::UnverifiedBranch { environment, branch, commit }`** (new, kind
  `unverified_branch`): the branch's head is not a verified commit (FR-019).
- **`VerifiedRecord`** (new): `BTreeMap<BranchName, CommitId>`; `get`, `with(branch, commit)`.

## Configuration (`domain::configuration`, `application::configuration`)

- **`InstanceSettings`** (changed): `trusted_commit: Option<CommitId>`, `with_trusted_commit`,
  `trusted_commit()`. Schema field `trusted_commit` (string, optional at load; summary "The full id
  of the commit this instance trusts as-is; every later commit must be signed by an authorized
  signer."). A value that is not 40 lowercase hexadecimal characters is a problem at its position.
- **`ConfigurationFiles::parse(&self, path: &Path, bytes: &[u8]) -> Result<SourceFile, ReadError>`**
  (new port method): parses bytes read from somewhere other than the file system (a commit), with
  the same encoding and syntax checks as `read`, naming `path` in problems.
- **`ConfigurationFiles::parse_text(&self, bytes: &[u8]) -> Result<String, ReadError>`** (new port
  method): the same for a Cedar file, as `read_text`.
- **`ConfigurationFiles::write_signers(&self, path, rules: &[SignerRule])`** (new port method): as
  `write_roles`, for `whisper init`.

## Application (`application`)

### Ports

- **`SignatureVerifier`** (new, `application::repository`):
  - `verify(&self, signature: &[u8], payload: &[u8]) -> Result<SigningKey, SignatureError>`:
    the key that made `signature` over `payload` in the `git` namespace.
  - **`SignatureError`**: `Unsupported` (not an SSH signature, or an unaccepted key type) and
    `Bad` (malformed, wrong namespace, or not valid for the payload).
- **`SiteRepository`** (changed):
  - `commits(&self, hidden: &[CommitId], tip: &CommitId) -> Result<Vec<CommitRecord>, GitError>`
    (research R3), in any order.
  - `first_parents(&self, tip: &CommitId, until: &CommitId) -> Result<Vec<CommitId>, GitError>`: the
    first-parent line from `tip` back to `until`, both included, or to its root when `until` is not
    on it (research R5 "Main line").
  - `holds(&self, commit: &CommitId) -> Result<bool, GitError>`: whether the commit is present.
  - `changed_paths(&self, commit: &CommitId) -> Result<Vec<ChangedPath>, GitError>` (research R8).
  - `verified(&self) -> Result<VerifiedRecord, GitError>`; an unreadable record is
    `GitError::Damaged`, which `pull` and `verify_environments` treat as an empty record, with a
    `WARN` event, so everything after the trusted commit is verified again (spec edge case).
  - `record_verified(&self, record: &VerifiedRecord) -> Result<(), GitError>`, atomic.
  - `verify` (changed): also reports `UnverifiedBranch` (it reads the record and the trusted commit
    it is given: `verify(&self, environments, trusted: Option<&CommitId>)`).
- **`CommitRecord`** (new): `id`, `parents: Vec<CommitId>` (first parent first),
  `signature: Option<Vec<u8>>`, `payload: Vec<u8>`.
- **`ChangedPath`** (new): `Valid(RepositoryPath)` or `Refused(String)` (lossy text, for the report).
- **`SiteRepositories::clone_from`** (changed): takes `start: &CommitId` (research R6).
- **`ConfigurationFiles::parse`** (above).

### Use cases (`application::repository`)

- **`Verification<'a, S, F, E>`** (new): what verification needs, borrowed: the verifier, the
  configuration parser, the policy engine, the trusted commit, and metrics.
- **`verify_commits(repository, verification, hidden, tips) -> Result<Chain, GitError>`**: the
  verdict of every new commit up to each of `tips`, parents first, stopping each path at its first
  refusal (research R3–R5, R9); `Chain::stop(&tip) -> Stop { commit: Option<CommitId>, verified:
  usize, refusal: Option<Refusal> }`. A commit is refused as `InvalidPolicy` here, last, because
  only a commit accepted otherwise has its own policy read.
- **`judge(engine, metrics, commit, evidence) -> CommitVerdict`** (new): the other rules of FR-010
  in the order of `RefusalReason`, from `Evidence { signature, policy, paths }`; each path is
  decided by `authorize`. When the governing policy is invalid, the signer cannot be looked up, so
  `InvalidParentPolicy` follows `BadSignature`.
- **`load_policy_at(repository, files, engine, commit) -> Result<Result<LoadedPolicy<_>, Invalid>,
  GitError>`** (new): the policy of `commit`'s tree, checked exactly as `load_policy` checks files
  (research R4); the outer error is a repository that cannot be read.
- **`pull`** (changed): takes `&Verification`; fetches, verifies each branch's new commits, decides
  with the stop instead of the remote commit, records the verified heads, then moves branches and
  updates the working copy. Records operation `signers` around verification.
- **`open_or_clone`** (changed): requires `settings.trusted_commit()` before cloning
  (`GitError::NoTrustedCommit`), and clones to it.
- **`verify_environments(repository, environments, verification) -> Result<PullOutcome, GitError>`**
  (new, research R12).
- **`check_integrity`** (changed): passes the trusted commit to `verify`.
- **`GitError`** (changed): `NoTrustedCommit` (kind `no_trusted_commit`, exit 78) and
  `TrustedCommitMissing { commit }` (kind `trusted_commit_missing`, exit 65).
- **Catalogue** (changed): `GIT_COMMITS: Counter` (`whisper.git.commits`; labels `outcome`,
  `reason`).

### Policy (`application::policy`)

- `SIGNERS_KIND = "signers"` and `SIGNERS_SCHEMA` (new): `schema`, `kind`, `rules` (array of
  tables with `paths`, `roles`, `admins`).
- `IDENTITIES_SCHEMA` (changed): `admins.<name>.keys`.
- `validate_policy_files` (changed): reads `signers` files and keys, and reports unknown roles and
  admins in signer rules at their positions.
- `Identities::starter` (changed) and `default_signers()` (new): `whisper init` writes
  `policy/signers.toml` granting `*` to `administrator`, and the admin's key when
  `--signing-key` is given.

## Adapters

- **`adapter-signing`** (new crate): `SshSignatures` implements `SignatureVerifier` (research R1).
- **`adapter-git`** (changed): `commits`, `changed_paths`, `verified`, `record_verified`,
  `clone_from(start)`, and the `UnverifiedBranch` check; record file `.git/whisper/verified`.
- **`adapter-policy`** (changed): `repository.change` in the Cedar schema with context
  `{ path: String }`; signer rules compiled to `permit` policies; `Resource::Path` evaluated.
- **`adapter-config`** (changed): `parse`; renders `trusted_commit`; writes `signers` files and
  `keys`.

## State transitions

```text
Commit (per instance):   new ──judge──▶ accepted ──(recorded as part of a stop)──▶ verified
                         new ──judge──▶ refused (reported; never recorded; descendants not judged)

Branch on pull:          verified head ──remote tip──▶ stop = newest first-parent commit whose new
                         ancestry is all accepted; record(stop) is written, then the branch moves
                         to stop.

Instance:                no repository ──clone(start = trusted commit)──▶ trusted commit checked out
                         ──pull──▶ verified heads
```
