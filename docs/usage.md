# Using WhisperCMS

- [ ] TODO: Complete this section

## Installation

- [ ] TODO: Complete this section

## Running the App

- [ ] TODO: Complete this section

## Example Usage

- [ ] TODO: Complete this section

## The site repository

The site lives in a Git repository at `<site directory>/repository`. Two commands work with it;
both find the instance as `whisper validate` does (`--settings`, `--site-dir`, `--repository`, and
their variables), and neither runs Git hooks, filters, or anything a repository configures, or
reads the user's or the system's Git configuration.

### `whisper pull [--environment NAME] [--format human|json]`

Clones the repository from the `repository` setting when the site directory has none, then
brings every environment branch named in `site.toml` up to date with the remote and updates the
working copy to the checked-out branch.

- **Sources:** a local path (which needs the `git` program installed) or an `https://` address.
  SSH addresses are refused; use HTTPS with a token stored as `git.remote.token`
  ([Secrets](secrets.md)). A self-hosted server with a private certificate authority is trusted
  through the `repository_certificate` setting ([Configuration](configuration.md)).
- **Branches:** each moves only forward. A branch whose remote history was rewritten is refused
  and left where it was; the other branches still move. A branch that is missing on the remote
  is reported. All branches that move are moved together, or none is.
- **Working copy:** a file changed by hand stops its update, naming the file. An update that is
  interrupted is finished by the next pull.

```text
$ whisper pull
cloned https://git.example.com/example.git into /srv/whisper/example/repository
production  main     1a2b3c4d5e6f  current
staging     staging  1a2b3c4d5e6f  created
working copy unchanged
```

`--format json` prints one object:
`{"format":1,"cloned":…,"branches":[{"environment":…,"branch":…,"before":…,"after":…,"remote":…,"status":…}],"working_copy":{"status":…,"from":…,"to":…}}`,
where a branch's `status` is `current`, `created`, `fast_forward`, `refused`, or `missing`, and
the working copy's is `unchanged`, `updated`, or `finished`.

### `whisper integrity [--format human|json]`

Checks the repository without changing anything and without contacting the remote: every
environment branch exists, every object in their histories is present and matches its id, and
the working copy matches the checked-out commit.

```text
$ whisper integrity
production  main     9f8e7d6c5b4a
staging     staging  77aa88bb99cc
checked out: main 9f8e7d6c5b4a
the repository is sound
```

Each problem is one line (`missing branch: …`, `missing blob … in the history of environment …`,
`damaged object …: …`, `changed file: …`, `missing file: …`, `unfinished working-copy update to …`),
followed by `N problems: the repository is not sound`. `--format json` prints
`{"format":1,"sound":…,"heads":[…],"checked_out":…,"problems":[{"kind":…,…}]}`.

### Exit statuses

| Status | `whisper pull` | `whisper integrity` |
| ------ | -------------- | ------------------- |
| 0 | Every branch moved or was current. | The repository is sound. |
| 1 | A file could not be read or written. | A file could not be read. |
| 2 | Bad options, or an unknown or missing `--environment`. | Bad options. |
| 65 | A branch was refused or is missing on the remote, the working copy was changed by hand, or the repository is damaged. | The repository is not sound. |
| 66 | — | The site directory holds no repository. |
| 69 | The remote cannot be reached, or the secrets key is unavailable. | — |
| 73 | The site directory's `repository` exists and is not an empty directory or a repository. | — |
| 77 | The remote refused the credentials. | — |
| 78 | Invalid settings or `site.toml`, no `repository` to clone from, an SSH address, or an unusable `repository_certificate`. | Invalid settings or `site.toml`. |
