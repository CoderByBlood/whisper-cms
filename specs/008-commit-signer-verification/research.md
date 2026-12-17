# Research: Commit Signer Verification

All points the spec left to planning are resolved here. The user's clarifications (a pinned trusted
commit, SSH signatures only, a `signers` policy kind) are inputs, not research.

## R1. Verifying SSH signatures: `ssh-key` 0.7 behind a new port

**Decision**: A new port `SignatureVerifier` in `application`, implemented by a new adapter crate
`adapter-signing` with `ssh-key` 0.7 (`default-features = false`, features `std`, `ed25519`,
`p256`, `p384`). The adapter parses the armored `-----BEGIN SSH SIGNATURE-----` block, checks that
its namespace is `git`, verifies it over the signed payload with the public key the signature
carries, and returns that key. The application then looks the key up in the policy.

**Rationale**:
- Git's SSH signatures are "sshsig" blocks that carry the signer's public key, so a signature
  names its own key; the policy decides whether that key counts.
- A probe verified a commit signed by `git` 2.x with an `ssh-keygen` Ed25519 key, rejected the same
  signature over a changed payload, and gave the same SHA-256 fingerprint as `ssh-keygen -l`.
- `ssh-key` is RustCrypto's, pure Rust, `Apache-2.0 OR MIT`, and uses the `sha2` 0.11 already in
  the tree. With these features it adds 24 crates, all MIT/Apache except `curve25519-dalek` and
  `ed25519-dalek` (BSD-3-Clause, allowed). No `deny.toml` change.
- A port keeps cryptography out of `domain` and `application`, as the policy engine is kept behind
  `PolicyEngine` (feature 05), and lets application tests use a fake verifier. A separate crate,
  rather than `adapter-git`, lets admin clients verify (and, in feature 45, sign) on every platform:
  `adapter-signing` is pure Rust and joins `admin-client-crates`, while `adapter-git` does not.

**Key types accepted**: `ssh-ed25519`, `sk-ssh-ed25519@openssh.com` (security keys),
`ecdsa-sha2-nistp256`, `ecdsa-sha2-nistp384`. **RSA is not accepted**: `ssh-key`'s `rsa` feature
brings the `rsa` crate, whose RUSTSEC-2023-0071 (Marvin timing attack) is unfixed and fails the
`audit` gate. A signature by an RSA key is refused as "unsupported signature"; an RSA key in the
policy is a policy problem. Recorded as TD-19.

**Alternatives considered**: `sequoia`/`pgp` for OpenPGP (excluded by the clarification); running
`ssh-keygen -Y verify` (a program the instance would run, against Principle IX and AD-048's rule of
running no external program); verification inside `adapter-git` (not buildable for admin clients).

## R2. Reading a commit's signature and signed payload

**Decision**: `adapter-git` reads each commit with `gix`'s `Commit::signature()`, which returns the
`gpgsig` header and the signed data (the commit object without that header), and hands both to the
application as bytes. A commit with no `gpgsig` header is unsigned. The format is decided by the
verifier from the armor line: anything other than an SSH signature (OpenPGP, X.509) is
"unsupported signature".

**Rationale**: It is exactly what `git verify-commit` checks; `gix` 0.91 provides it, so no parsing
of commit objects is written here.

**Alternatives considered**: Parsing the commit object by hand (more code, same result).

## R3. Which commits are new, and in what order

**Decision**: A commit is *verified* when it is the trusted commit, an ancestor of it, or an
ancestor of (or equal to) a commit in the instance's verified record (R5). A new port method
`SiteRepository::commits(hidden, tip)` returns the commits reachable from `tip` but not from any
`hidden` commit, each with its parents, signature, and payload; the adapter
walks the hidden histories in full and then from `tip`, rather than with `gix`'s `with_hidden`, which
stops by commit dates that whoever makes a commit chooses. The application orders them parents first (a pure topological sort) and
verifies each once per pull, sharing results across environment branches.

**Rationale**: Hiding every verified commit means each commit is verified once per instance
(FR-009), merges are covered (every commit they bring in is walked), and nothing before the trusted
commit is ever checked. A commit whose parents are all outside the trusted history (a root, or a
history that never joins it) has no policy to be judged by and is refused as "unrelated history".

**Alternatives considered**: Walking only first parents (misses merged commits, against FR-012);
re-verifying from the trusted commit on every pull (slow, against SC-002).

## R4. Which policy judges a commit, and caching it

**Decision**: A commit is judged by the policy of its first parent. Walking parents first, the
policy of each commit is its first parent's policy unless the commit changes a path under
`policy/`, in which case the policy is loaded from that commit; if it is invalid, the commit is
refused as "invalid policy" (FR-011). The trusted commit's policy is loaded once at the start; if it
is invalid, every new commit is refused as "invalid parent policy" and the problems are reported.

Loading the policy from a commit uses the existing `SiteRepository::list` and `read` (bounded by
`READ_LIMIT`), a new `ConfigurationFiles::parse(path, bytes)` (the TOML parsing the adapter already
does, without the file system), `validate_policy_files`, and `PolicyEngine::compile` — the same
checks as `load_policy`, so a commit's policy is valid exactly when `whisper policy validate` would
accept it.

**Rationale**: Judging by the parent's policy is what makes self-authorization impossible
(User Story 2, SC-004). Reloading only when `policy/` changes keeps 1,000 commits well under
SC-002: compiling Cedar takes milliseconds, and most commits do not touch policy.

**Alternatives considered**: Judging by the commit's own policy (lets a commit authorize itself);
caching by tree id (needs another port method for the same effect).

## R5. The verified record, and where branches stop

**Decision**: `adapter-git` keeps `.git/whisper/verified`, one line per environment branch,
`<branch> <commit>`, written atomically (temporary file and rename) before the branches move; the
port gains `verified()` and `record_verified()`. A branch moves only to its *stop*: walking the
first-parent chain from the remote tip, the newest commit whose own verdict and those of all its new
ancestors are "accepted". Commits after a refused commit are not verified at all; the report names
the first refused commit on the branch.

A missing record is an empty record. A record that cannot be read is reported and treated as empty,
so everything after the trusted commit is verified again (spec edge case). The record is never
committed and lives inside `.git`, like feature 07's working-copy record.

**Rationale**: Writing the record before moving means a crash leaves branches behind the record,
never ahead of it; the record only states which commits were verified, which stays true.

**Alternatives considered**: Treating the local branch heads as the record (cannot tell a branch
moved by hand, so `whisper integrity` could not report it, FR-019).

**Main line** (amendment agreed during implementation, 2026-12-17): judging by the first parent's
policy alone lets a removed admin fork from a commit that still names their key and merge the
branch's head in as the second parent; that merge could also keep the old side of `policy/`, which
is no change against its first parent. So the branch's last verified commit must be on the
first-parent line of the remote's commit (`SiteRepository::first_parents`). If it is in the history
but off that line, the branch stays and the newest merge that brought it in from another parent is
refused as `reversed_merge`, before any commit is judged. Normal merges into the branch keep the
line. *Alternatives*: judging a merge by every parent (refuses ordinary merges whose signer may not
change what the branch changed meanwhile); refusing all merges (against FR-012).

A branch that does not exist locally has no last verified commit, so its new commits are judged from
the verified commit it forks from, by the policy there.

## R6. Cloning to the trusted commit

**Decision**: `SiteRepositories::clone_from` gains a `start: &CommitId` argument. It fetches the
remote's default branch as before but creates the local branch at `start`, not at the remote's
head, and checks out `start`. If the fetched history does not contain `start`, the clone fails with
the new `GitError::TrustedCommitMissing` (exit 65) and removes everything it created. The pull that
follows verifies everything after `start`.

**Rationale**: The trusted commit is trusted as-is (FR-016a), so its working copy can be written
without verification, and `site.toml` and `policy/` can be read from the working copy as feature
07 does. Nothing unverified is ever checked out (FR-013). The trusted commit must be in the default
branch's history; the docs say so.

**Alternatives considered**: Cloning without a working copy and reading `site.toml` from Git
(changes more of feature 07 for the same safety).

## R7. The trusted commit setting

**Decision**: Instance setting `trusted_commit`, a full 40-character commit id (the repository uses
SHA-1, AD-045), required by `whisper pull` and by the startup check; missing or malformed exits 78
before the remote is contacted. Changing it later trusts the new commit too; commits already
verified stay verified (R3's definition).

**Rationale**: A full id cannot be spoofed by a branch or tag name and needs no lookup.

**Spec amendment**: FR-016a says a later change "affects only branches that have no verified
commit yet". With R3's definition a new trusted commit is trusted wherever it appears, which is
what an operator who re-anchors a site means. Proposed wording: "Changing the setting later trusts
the new commit as well; commits already verified stay verified."

## R8. Changed paths

**Decision**: `SiteRepository::changed_paths(commit)` compares the commit's tree with its first
parent's (or the empty tree, for a commit with no parent) by walking both trees in name order and
comparing object ids and modes, without content diffs. It returns every file path added, removed,
or changed (a mode change, such as a file becoming a link, counts), as text. A path that is not
valid UTF-8, or that `RepositoryPath` refuses, makes the commit refused as "refused path": it could
never be written to the working copy (feature 07) and cannot be matched against a rule. The trees are
compared only once the commit is known to be signed by an enabled admin, because whoever makes a
commit can make its trees costly to compare.

**Rationale**: It is the definition of "the paths it changes" (FR-010), cheap (unchanged subtrees
are skipped by id), and needs no further `gix` feature, like feature 07's own working-copy writer.

**Spec amendment**: adds the reason "refused path" and the reason "unrelated history" (R3) to
FR-017's list.

## R9. Signer rules in the policy engine

**Decision**: A new admin action `repository.change` with a new resource kind, a path
(`Resource::Path`), whose Cedar context is `{ path: String }`. A `signers` file:

```toml
schema = 1
kind = "signers"

[[rules]]
paths = ["*"]
roles = ["administrator"]

[[rules]]
paths = ["content/*", "media/*"]
roles = ["editor"]
admins = ["ana"]
```

Each rule becomes one Cedar `permit` of `repository.change` for its roles and admins, `when` the
path is `like` one of its patterns, with rule id `policy/signers.toml#rules[0]`. A pattern is a
path in which `*` matches any characters, including `/`; it must be non-empty, must not start with
`/`, and must not contain `\`. Grants in `roles.toml` cannot name `repository.change` (a problem,
with a hint to use a signers file). Owners' Cedar files may `permit` or `forbid` it, such as
`forbid(principal, action == Whisper::Action::"repository.change", resource) when { context.path
like "policy/*" && principal == Whisper::Admin::"bob" };`.

For a commit, the question for each changed path is: may the signer's admin identity perform
`repository.change` on that path? The constitution's rules from feature 05 still apply first (a
disabled admin is denied everything), and the first path denied is reported.

**Rationale**: Matches the user's choice, reuses the engine and its explanations (FR-006), and
Cedar's `like` already has exactly this pattern syntax, so the TOML translation is direct.

**Alternatives considered**: Glob patterns with `**` (Cedar has no such operator; translating them
would need a second matcher outside the engine).

## R10. Keys in the policy

**Decision**: `admins.<name>.keys`, an optional array of one-line OpenSSH public keys, in
`identities` files (schema stays 1: the field is optional and new). `domain::policy::SigningKey`
parses `<type> <base64> [comment]`, checks the type is accepted (R1), decodes the base64 with
`base64ct` (already brought by `ssh-key`; constant-time, no dependencies), checks the key blob names
the same type, and computes the fingerprint (`SHA256:` and unpadded base64 of the blob's SHA-256,
as `ssh-keygen -l` shows). The comment is ignored and never reported. The same key on two admins is
a problem at its second position.

**Rationale**: Validating structure in `domain` keeps `whisper policy validate` pure (FR-008);
whether a key is a valid curve point is checked when a signature is verified, and a key that fails
there cannot have made any signature.

## R11. Signed fixtures without `ssh-keygen`

**Decision**: `testkit::git` gains `Signer`, an Ed25519 key from a fixed seed, and
`Git::commit_signed`, which makes a commit with the `git` program, signs its object with
`ssh-key`'s `SshSig::sign` (namespace `git`), inserts the `gpgsig` header, writes it with
`git hash-object -w -t commit`, and moves the branch. Variants make an OpenPGP-armored, a
tampered, and a wrong-namespace signature. `testkit` takes `ssh-key` with signing features as a
dev-only dependency. Tests in `adapter-signing` check signatures made by real `ssh-keygen` with every
accepted key type, and by unsupported ones, over a commit made by real `git`, all stored as fixture
files, so the formats are known to match.

**Rationale**: Deterministic and the same on every platform; CI needs no `ssh-keygen` (Windows
runners differ in where it is).

## R12. The startup check

**Decision**: `application::repository::verify_environments` verifies, without fetching, every
environment branch from the verified record to its head (R3), moves a branch whose head is not
accepted back to its stop (R5) in one transaction, updates the working copy if its branch moved, and
returns the same per-branch report as a pull. Feature 18 calls it before serving. `whisper pull`
already verifies, so no new command is added; the use case is tested through its contract.

## R13. Telemetry

**Decision**: Operation `signers` on the existing span `whisper.git.operation`, counter
`whisper.git.operations`, and histogram `whisper.git.duration`. A new counter
`whisper.git.commits` (labels `outcome`: `accepted` or `refused`; `reason`: the refusal reason or
`none`). Each refusal is a `WARN` event with the commit, identity, key fingerprint, reason, and path,
and never the signature, the key's comment, or a display name (FR-018, FR-021).

## R14. Reporting and exit statuses

**Decision**: A refusal makes `whisper pull` exit 65 (data not acceptable), like a refused
rewrite. A missing or malformed `trusted_commit` exits 78. A remote without the trusted commit exits
65 (`GitError::TrustedCommitMissing`). No new exit status. `whisper integrity` adds the problem kind
`unverified_branch`.
