# Contract: library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Every public item listed in data-model.md is a contract, tested through its public signature in
`crates/<crate>/tests/` or doctests.

| Item | Contract |
| ---- | -------- |
| `SigningKey::parse`, `SigningKey::from_blob` | Accept exactly the four key types of research R1; give the same fingerprint as `ssh-keygen -l -E sha256`; refuse RSA as `UnsupportedKey` and anything malformed as `InvalidKey`. Property test: `parse` of a key's printed form gives the same fingerprint. |
| `PathPattern::parse`, matching | `*` matches any characters including `/`; everything else is literal. The Cedar translation decides exactly as a reference matcher does (property test against the adapter). |
| `PolicySet::signer` | The admin holding the key, or `None`; never two admins (refused at construction). |
| `SignatureVerifier::verify` | Conformance suite `testkit::conformance::signature_verifier`, run against `FakeSignatures` and `SshSignatures`: a signature over the payload by each accepted key type gives that key, and a changed payload is `Bad`. The caller says what was signed, a commit or an extension package, and a signature for the other is `Bad` (since 2026-12-20, feature 20). Tested against `SshSignatures` too: a wrong namespace or a malformed signature is `Bad`; any other armor and a signature by any other key type are `Unsupported`. |
| `SiteRepository::commits` | Returns exactly the commits reachable from `tip` and not from any hidden commit, each with its parents (first parent first), its signature bytes or `None`, and the signed payload that `git verify-commit` would check. Conformance suite extended. |
| `SiteRepository::first_parents`, `holds` | The first-parent line back to the given commit, or to the root when it is not on the line; whether a commit is present. Conformance suite extended. |
| `SiteRepository::changed_paths` | Exactly the file paths added, removed, or changed against the first parent (or every file for a root commit), including mode changes; invalid names as `Refused`. |
| `SiteRepository::verified`, `record_verified` | Round trip; missing is empty; a damaged record is `Damaged`; writing is atomic. |
| `SiteRepositories::clone_from(start)` | Checks out `start` on the default branch; `TrustedCommitMissing` and nothing left behind when the fetched history lacks it. |
| `judge` | Pure: for every combination of signature result, signer state, governing-policy validity, and path decisions, the reason is the first in `RefusalReason`'s order (exhaustive test). It counts and traces each path decision through `authorize`, and has no other effect. |
| `verify_commits`, `pull`, `verify_environments` | A branch advances only along its own first-parent line (`reversed_merge` otherwise); no refused commit and no descendant of one is ever recorded, moved to, or checked out; each commit is judged by its first parent's policy; each commit is judged once; a commit changing `policy/` with an invalid policy is refused. Tested with `FakeRepository` and `FakeSignatures` and again end to end with signed fixtures. |
| `load_policy_at` | Accepts exactly what `load_policy` accepts for the same files (both run over the same fixtures). |
| `ConfigurationFiles::parse` | Same `SourceFile` and problems as `read` for the same bytes (conformance suite extended). |
| `GIT_COMMITS` | One increment per judged commit, with its outcome and reason. |
