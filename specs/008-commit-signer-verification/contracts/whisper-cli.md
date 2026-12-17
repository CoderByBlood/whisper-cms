# Contract: commands changed by signer verification

Feature 07's contract (`specs/007-git-repository-access/contracts/whisper-cli.md`) still holds
except where this file changes it. Exit statuses are unchanged (research R14).

## Instance settings

`trusted_commit = "<40 lowercase hexadecimal characters>"` (research R7). `whisper pull` exits 78
when it is missing or malformed, before contacting the remote:

```text
error: `trusted_commit` is not set; name the commit this instance trusts in the instance settings
```

## `whisper pull`

1. **Clone**: the remote's default branch is fetched and its local branch is created at the
   trusted commit, which is checked out; `site.toml` is loaded from it. A remote whose default
   branch does not contain the trusted commit is refused, the clone is removed, and the command
   exits 65:
   `error: the remote does not contain the trusted commit 1a2b3c4d5e6f on its branches; check
   `trusted_commit` in the instance settings`.
2. **Pull**: every commit after a branch's verified commit is verified before the branch moves
   (data-model.md "State transitions"). A branch stops at the last commit whose history is all
   accepted.

**Text output**: each environment line gains the number of commits verified, and a refused commit
adds an indented line under it:

```text
production  main     1a2b3c4d5e6f → 9f8e7d6c5b4a  fast-forward, 3 verified
staging     staging  77aa88bb99cc → 0c1d2e3f4a5b  fast-forward, 1 verified
            refused 5b6c7d8e9f0a: admin:bob may not change policy/roles.toml (key SHA256:Xy…)
working copy updated to main 9f8e7d6c5b4a
```

The refusal line is `refused COMMIT: TEXT`, where TEXT is, by reason (data-model.md
`RefusalReason`):

| Reason | Text |
| ------ | ---- |
| `reversed_merge` | `it merges the branch into another line of history; rebase, or merge into the branch instead` |
| `unrelated_history` | `it does not descend from the trusted commit or a verified commit` |
| `unsigned` | `it is not signed` |
| `unsupported_signature` | `its signature is not an SSH signature by a supported key type` |
| `bad_signature` | `its signature is not valid for its content` |
| `unknown_signer` | `key SHA256:… belongs to no admin in the policy` |
| `disabled_signer` | `admin:NAME is disabled (key SHA256:…)` |
| `invalid_parent_policy` | `the trusted commit's policy is invalid` (and the problems, on stderr) |
| `refused_path` | `it changes PATH, which cannot be part of a site` |
| `not_authorized` | `admin:NAME may not change PATH (key SHA256:…)`, plus ` by RULE` when a rule forbade it |
| `invalid_policy` | `its policy is invalid` (and the problems, on stderr) |

Any refusal makes the command exit 65 after every other branch is updated and the working copy is
updated to its branch's stop.

A new branch with no verified commit to stop at is not created (`not created`; JSON status
`missing`, `after` null). A branch whose local head was not verified and is refused moves back to its
stop (`restored`).

**JSON output**: each branch object gains `"verified": N` and `"refusal"`, which is `null` or
`{"commit":"…","signer":"admin:bob"|null,"key":"SHA256:…"|null,"reason":"not_authorized","path":"policy/roles.toml"|null,"rule":"…"|null}`.

Each refusal is also logged as a `WARN` event with the same fields (research R13).

## `whisper integrity`

A new problem kind, `unverified_branch` (text `unverified branch: staging at 1a2b3c4d5e6f
(environment staging)`; JSON `{"kind":"unverified_branch","environment":"…","branch":"…","commit":"…"}`):
the branch's head is neither the trusted commit, nor in its history, nor in the history of the
verified record's commit for the branch. Exit 65; nothing is written. Without `trusted_commit`
in the settings, heads are checked against the record only; a missing setting is not an error
here.

## `whisper init DIR --admin NAME [--signing-key FILE]`

Writes `policy/signers.toml` granting every path (`*`) to `administrator`, with comments. With
`--signing-key`, the one-line OpenSSH public key in FILE (such as `~/.ssh/id_ed25519.pub`) becomes
`admins.NAME.keys`; an unreadable file exits 66, and a key of an unsupported type or malformed
exits 65 (`error: … is not a supported SSH public key: …`), before anything is created. Without it,
`identities.toml` has a commented `keys` line explaining how to add one.

## `whisper policy validate`

Validates `signers` files and `keys` with the rest (FR-008). New problems, each at its position:
an unsupported or malformed key, a key held by two admins, a malformed path pattern, a rule with no
paths or no roles and admins, an unknown role or admin in a rule, and `repository.change` granted in
a roles file (hint: "grant paths in a signers file").
