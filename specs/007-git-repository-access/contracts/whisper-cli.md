# Contract: `whisper pull` and `whisper integrity`

Both commands take the common options of every `whisper` command (`--settings`, `--site-dir`,
logging, telemetry) and load the instance settings first, stopping with 78 when they are invalid.
`site.toml` is then loaded from the site repository, stopping with 78 when it is missing or invalid,
exactly as `whisper validate` does; for a clone, it is loaded from the new clone (`whisper pull`
step 1). Exit statuses are in research R10.

## `whisper pull [--environment NAME] [--format text|json]`

1. Opens `<site directory>/repository`, or clones it from the `repository` setting (78 when unset;
   78 for an SSH address; 73 when the directory exists and is not an empty directory), then loads
   `site.toml` from it. A clone whose `site.toml` is missing or invalid stays in place, and the
   command exits 78 after reporting the clone.
2. Pulls every environment branch (data-model.md "State transitions") and updates the working copy.
   A clone fetches only the default branch; the other environment branches are `created` by the
   same command's pull. `--environment` must be a valid name, and once the repository exists one
   that `site.toml` defines (2 otherwise), checked before anything is cloned.
3. HTTPS certificates are checked against the platform's trust store and, when the settings name
   one, the certificate authority in `repository_certificate` (78 when it cannot be read or is not
   a PEM certificate).
4. The token for an HTTPS remote is `git.remote.token` of `--environment`, read only if the remote
   asks for credentials. `--environment` may be left out when `site.toml` defines one environment;
   otherwise leaving it out is a usage error (2) only when a token is actually needed.

**Text output** (stdout), one line per environment in name order, then a summary:

```text
cloned https://git.example.com/example.git into /srv/whisper/example/repository
production  main     1a2b3c4d5e6f → 9f8e7d6c5b4a  fast-forward
staging     staging  77aa88bb99cc   current
preview     preview  —              missing on the remote
working copy updated to main 9f8e7d6c5b4a
```

A refused branch prints `refused: the remote's history no longer contains 1a2b3c4d5e6f`, and the
command exits 65 after updating every other branch; a branch missing on the remote also exits 65.
The last line is `working copy unchanged`, `working copy updated to BRANCH COMMIT`, or
`working copy updated to BRANCH COMMIT, finishing an interrupted update`.

**JSON output** (`--format json`), one object:

```json
{"format":1,"cloned":false,"branches":[{"environment":"production","branch":"main","before":"…","after":"…","remote":"…","status":"fast_forward"}],"working_copy":{"status":"updated","from":"…","to":"…"}}
```

`status` is `current`, `created`, `fast_forward`, `refused`, or `missing`; `before`, `after`, and
`remote` (the remote's commit) are full commit ids or `null`. The working copy's `status` is
`unchanged`, `updated`, or `finished`. Errors go to stderr as text in both formats, as for other commands.

**Before the first clone:** `whisper secret set|remove|list` work on a site directory with no
repository, accepting any valid `--environment`, which is then required (2 without it). A
`whisper pull --environment NAME` that clones a private remote uses that environment's token; if
the cloned `site.toml` does not define `NAME`, stderr gets
`warning: the site does not define environment NAME; its git.remote.token stays stored until removed`.

## `whisper integrity [--format text|json]`

Opens the site repository (66 when there is none; never clones or fetches) and checks it
(research R7). Never writes.

**Text output:**

```text
production  main     9f8e7d6c5b4a
staging     staging  77aa88bb99cc
checked out: main 9f8e7d6c5b4a
the repository is sound
```

or, for each problem, a line naming it, then `3 problems: the repository is not sound` (exit 65):

```text
missing branch: staging (environment staging)
damaged object 4b825dc642cb: its content does not match its id
changed file: site.toml
```

**JSON output:** `{"format":1,"sound":false,"heads":[{"environment":…,"branch":…,"commit":…}],"checked_out":{"branch":…,"commit":…},"problems":[{"kind":"missing_branch","environment":…,"branch":…}]}`
with `kind` one of `missing_branch`, `missing_object`, `damaged_object`, `changed_file`,
`missing_file`, `unfinished_update`, and the problem's fields (`environment`, `branch`, `object`,
`object_kind`, `reason`, `path`, or `target`). `checked_out` is `null` when `HEAD` names no branch,
and the text output then has no `checked out:` line. A single problem ends with
`1 problem: the repository is not sound`.

## Never

- Neither command prints, logs, or records the token, or a URL containing it.
- `whisper integrity` changes no file under the site directory.
