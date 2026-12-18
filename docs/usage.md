# Using WhisperCMS

- [ ] TODO: Complete this section

## Installation

- [ ] TODO: Complete this section

## Running the App

- [ ] TODO: Complete this section

## Example Usage

- [ ] TODO: Complete this section

## Creating a site

`whisper init DIR --admin NAME --signing-key FILE` creates a site whose first administrator is
NAME and puts the SSH public key in FILE, such as `~/.ssh/id_ed25519.pub`, in the policy, so the
administrator's signed commits are accepted. Without `--signing-key`, add the key to
`policy/identities.toml` before the first commit. A file that cannot be read exits 66, and one that
does not hold a supported key exits 65; either way nothing is created.

Sign commits with the same key: `git config gpg.format ssh` and
`git config user.signingkey ~/.ssh/id_ed25519.pub`, then `git commit -S`. Give the id of the first
commit to each instance as its `trusted_commit`.

## Writing content

Posts go in `content/posts/` and pages in `content/pages/` in the site repository, one Markdown
file each, starting with front matter in TOML or YAML ([Content](content.md)). Check them with
`whisper validate`, which checks the configuration and the policy first, then every content file:

```text
$ whisper validate
checked /sites/blog/repository/site.toml
…
checked 12 posts and 3 pages
configuration is valid
```

Each problem names its file, line, and column, and how to fix it; the last line names what is
invalid (`policy`, `content`, or `policy and content`), and the exit status is 78. With
`--format json` the report gains `"content": {"posts": 12, "pages": 3}`, or `null` when anything
is invalid. `whisper policy validate` does not check content.

## The site repository

The site lives in a Git repository at `<site directory>/repository`. Two commands work with it;
both find the instance as `whisper validate` does (`--settings`, `--site-dir`, `--repository`, and
their variables), and neither runs Git hooks, filters, or anything a repository configures, or
reads the user's or the system's Git configuration.

### `whisper pull [--environment NAME] [--format human|json]`

Clones the repository from the `repository` setting when the site directory has none, then
brings every environment branch named in `site.toml` up to date with the remote, as far as its
commits are verified, and updates the working copy to the checked-out branch.

- **Sources:** a local path (which needs the `git` program installed) or an `https://` address.
  SSH addresses are refused; use HTTPS with a token stored as `git.remote.token`
  ([Secrets](secrets.md)). A self-hosted server with a private certificate authority is trusted
  through the `repository_certificate` setting ([Configuration](configuration.md)).
- **Trusted commit:** the `trusted_commit` setting ([Configuration](configuration.md)) names the
  commit this instance trusts, on the remote's default branch. A clone starts there. Without the
  setting nothing is contacted (exit 78); a remote whose default branch lacks the commit is
  refused and leaves nothing behind (exit 65).
- **Signers:** every later commit must carry the SSH signature of an enabled admin whom the
  policy of the commit's first parent allows to change every path it changes
  ([Policy](policy.md#signers-file)). A branch stops before its first refused commit, which is
  reported with the reason, and nothing after it is used. Each commit is verified once.
- **Branches:** each moves only forward. A branch whose remote history was rewritten is refused
  and left where it was; the other branches still move. A branch that is missing on the remote
  is reported. All branches that move are moved together, or none is. A branch found at a refused
  commit moves back to its last verified one (`restored`), and a new branch with no verified commit
  is `not created`. A merge must keep the branch's own history as its first parent: merge into the
  branch, or rebase, never the branch into something else.
- **Working copy:** a file changed by hand stops its update, naming the file. An update that is
  interrupted is finished by the next pull.

```text
$ whisper pull
cloned https://git.example.com/example.git into /srv/whisper/example/repository
production  main     1a2b3c4d5e6f  current
staging     staging  1a2b3c4d5e6f  created
working copy unchanged
$ whisper pull
production  main     1a2b3c4d5e6f → 9f8e7d6c5b4a  fast-forward, 3 verified
staging     staging  1a2b3c4d5e6f → 0c1d2e3f4a5b  fast-forward, 1 verified
            refused 5b6c7d8e9f0a: admin:bo may not change policy/roles.toml (key SHA256:Xy…)
working copy updated to main 9f8e7d6c5b4a
```

To let a stopped branch move on, take the refused commit out of the remote's branch and push the
work again signed by an allowed admin, or, if its signer should have been allowed, have an
administrator change the policy in a commit before it.

A branch is verified from the commits this instance has already verified. An environment branch
that the instance has never had is therefore judged from the verified commit it starts from, by the
policy there: someone who can push, and whom an older policy allowed, could create it. Create every
environment branch, and pull it, before relying on a later policy to keep them out.

`--format json` prints one object:
`{"format":1,"cloned":…,"branches":[{"environment":…,"branch":…,"before":…,"after":…,"remote":…,"status":…,"verified":…,"refusal":…}],"working_copy":{"status":…,"from":…,"to":…}}`,
where a branch's `status` is `current`, `created`, `fast_forward`, `restored`, `refused`, or
`missing`, and the working copy's is `unchanged`, `updated`, or `finished`. `refusal` is `null` or
`{"commit":…,"signer":…,"key":…,"reason":…,"path":…,"rule":…}`, whose `reason` is `unsigned`,
`unsupported_signature`, `bad_signature`, `unknown_signer`, `disabled_signer`, `refused_path`,
`not_authorized`, `invalid_policy`, `invalid_parent_policy`, `unrelated_history`, or
`reversed_merge`.

### `whisper integrity [--format human|json]`

Checks the repository without changing anything and without contacting the remote: every
environment branch exists, every object in their histories is present and matches its id,
every branch is at a verified commit, and the working copy matches the checked-out commit.

```text
$ whisper integrity
production  main     9f8e7d6c5b4a
staging     staging  77aa88bb99cc
checked out: main 9f8e7d6c5b4a
the repository is sound
```

Each problem is one line (`missing branch: …`, `missing blob … in the history of environment …`,
`damaged object …: …`, `changed file: …`, `missing file: …`, `unverified branch: …`, `unfinished working-copy update to …`),
followed by `N problems: the repository is not sound`. `--format json` prints
`{"format":1,"sound":…,"heads":[…],"checked_out":…,"problems":[{"kind":…,…}]}`.

### Exit statuses

| Status | `whisper pull` | `whisper integrity` |
| ------ | -------------- | ------------------- |
| 0 | Every branch moved or was current. | The repository is sound. |
| 1 | A file could not be read or written. | A file could not be read. |
| 2 | Bad options, or an unknown or missing `--environment`. | Bad options. |
| 65 | A branch or a commit was refused, a branch is missing on the remote, the remote lacks the trusted commit, the working copy was changed by hand, or the repository is damaged. | The repository is not sound. |
| 66 | — | The site directory holds no repository. |
| 69 | The remote cannot be reached, or the secrets key is unavailable. | — |
| 73 | The site directory's `repository` exists and is not an empty directory or a repository. | — |
| 77 | The remote refused the credentials. | — |
| 78 | Invalid settings or `site.toml`, no `trusted_commit`, no `repository` to clone from, an SSH address, or an unusable `repository_certificate`. | Invalid settings or `site.toml`. |

## The content index

WhisperCMS reads posts and pages from an index in `<site directory>/index/`, built from the
checked-out commit of the site repository. The index is derived: it holds nothing that is not in
the repository, so it can be deleted and rebuilt at any time, and a new version of WhisperCMS whose
index differs asks for a rebuild instead of converting the old one.

### `whisper rebuild-index [--format human|json]`

Builds the index from the checked-out commit, after the same checks as `whisper validate`, and
replaces the previous index only when the new one is complete: a rebuild that fails or is
interrupted leaves the previous index as it was. It finds the instance as `whisper validate` does
(`--settings`, `--site-dir`, `--repository`, and their variables).

```text
$ whisper rebuild-index
indexed 3 posts and 2 pages from 5b6c7d8e9f0a (schema 1) in 0.2 s
```

It refuses, and leaves the index untouched, when:

- the site directory holds no repository (run `whisper init` or `whisper pull` first);
- nothing is checked out, or a working-copy update was interrupted (run `whisper pull` again);
- the checked-out commit is not one `whisper pull` verified;
- the working copy has uncommitted changes under `content/`, `policy/`, or in `site.toml`, which it
  lists, one per line, as `added`, `changed`, or `deleted`: commit or discard them first;
- the configuration, the policy, or the content is invalid, which it reports as `whisper validate`
  does.

`--format json` prints `{"outcome":"built","commit":…,"schema_version":1,"posts":…,"pages":…,"seconds":…}`,
or `{"outcome":"refused"|"failed","reason":…,"message":…}`, with `changes` for uncommitted changes
and the `whisper validate` fields `format`, `valid`, and `files` for invalid content.

| Status | `whisper rebuild-index` |
| ------ | ----------------------- |
| 0 | The index was rebuilt. |
| 1 | The index could not be read or written. |
| 2 | Bad options. |
| 65 | Nothing checked out, an unfinished update, an unverified commit, uncommitted changes, or a damaged repository. |
| 66 | The site directory holds no repository. |
| 73 | The index folder cannot be created. |
| 75 | Another WhisperCMS process is using the index; wait for it to finish and run the command again. |
| 78 | Invalid settings, `site.toml`, policy, or content. |
