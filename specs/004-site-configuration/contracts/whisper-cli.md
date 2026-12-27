# Contract: `whisper` Command Line (feature 04 additions)

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Tested by process tests in `crates/whisper/tests/`, which run the built binary with a temporary
directory and their own environment (`HOME`, `APPDATA`, `XDG_CONFIG_HOME`, and every `WHISPER_*`
variable set or cleared explicitly), so no test touches the real user's settings.

The global options from feature 03 (`--log`, `--log-format`, `--otlp-*`) are unchanged and apply
to both new commands.

## Instance options

Accepted by `whisper validate` (and by later commands that need a site). Each option overrides its
environment variable; an empty variable counts as unset (research R7).

| Option | Variable | Meaning |
| ------ | -------- | ------- |
| `--settings <FILE>` | `WHISPER_SETTINGS` | Settings file to read. Default: the platform location in research R7. |
| `--site-dir <DIR>` | `WHISPER_SITE_DIR` | Overrides `site_directory`. |
| `--repository <ADDRESS>` | `WHISPER_REPOSITORY` | Overrides `repository`. |

## `whisper validate`

```text
whisper validate [--settings FILE] [--site-dir DIR] [--repository ADDRESS] [--format human|json]
whisper validate --site <REPOSITORY> [--format human|json]
```

- Without `--site`: loads the local instance settings and the site configuration they point to
  (FR-017).
- With `--site <REPOSITORY>`: checks only that repository: its `site.toml`, policy (feature 05), content
  (feature 09), and extensions (feature 20). No settings are read, and instance options are refused as
  a usage error (FR-018).
- `--format` (default `human`) selects the report format below. Diagnostics from `--log` still go
  to standard error in both formats.

### Exit statuses

| Status | When |
| ------ | ---- |
| 0 | Every file read is valid. |
| 2 | Usage error: bad options. |
| 78 | Any problem in any file, including a missing or unreadable file. |

### Human report

Valid, on standard output:

```text
checked /home/ana/.config/whispercms/instance.toml
checked /srv/example/repository/site.toml
configuration is valid
fingerprint sha256:3f1c…(64 hex digits)
```

Invalid: each problem on standard error, in file order, then one summary line, and nothing on
standard output:

```text
error[unknown-setting]: unknown setting `site.titel`
  --> /srv/example/repository/site.toml:4:1
  = expected: one of `title`, `description`, `base_address`, `time_zone`
  = help: did you mean `site.title`?
error: configuration is invalid (3 problems in 1 file)
```

A file with more than 50 problems ends its list with `… and N more problems in <file>`. Problem
messages never contain setting values (research R2).

### JSON report

One JSON document on standard output, valid or not:

```json
{
  "format": 1,
  "valid": false,
  "fingerprint": null,
  "files": [
    {
      "path": "/srv/example/repository/site.toml",
      "problems": [
        {
          "code": "unknown-setting",
          "setting": "site.titel",
          "line": 4,
          "column": 1,
          "message": "unknown setting `site.titel`",
          "expected": "one of `title`, `description`, `base_address`, `time_zone`",
          "help": "did you mean `site.title`?"
        }
      ],
      "omitted": 0
    }
  ]
}
```

`fingerprint` is the `sha256:…` string when valid. `setting`, `line`, `column`, `expected`, and
`help` are `null` when they do not apply. Keys may be added within a `format` number, so
readers ignore keys that they do not know. Removing a key or changing its meaning needs a new number
(changed on 2026-12-27; before, a new key needed one too).

## `whisper init`

```text
whisper init <DIRECTORY> [--settings FILE] [--title TEXT] [--base-address URL]
                         [--time-zone NAME] [--repository ADDRESS]
```

Creates the site directory, `repository/` with an empty Git repository on branch `main`, the
starter `site.toml`, and the settings file (`--settings`, else `WHISPER_SETTINGS`, else the default
location). It makes no commit.

| Option | Default |
| ------ | ------- |
| `--title` | From the directory name: its last component, with control characters removed, surrounding whitespace trimmed, and cut to 200 characters; `My site` if nothing is left. |
| `--base-address` | `http://localhost:8080/` |
| `--time-zone` | `UTC` |
| `--repository` | none |

The starter `site.toml` maps `production` to `main` and explains every setting in a comment,
including commented-out examples for `description` and more environments.

### Output

On success, standard output lists what was created and the next steps:

```text
created site directory /srv/example
created repository /srv/example/repository (branch main, no commits)
created site configuration /srv/example/repository/site.toml
created settings /home/ana/.config/whispercms/instance.toml

next steps:
  1. review /srv/example/repository/site.toml
  2. make the first signed commit:
       git -C /srv/example/repository add site.toml
       git -C /srv/example/repository commit -S -m "Create site"
  3. whisper validate
```

When the settings file is not the default, step 3 names it: `whisper validate --settings <FILE>`.

### Exit statuses

| Status | When |
| ------ | ---- |
| 0 | Created. |
| 2 | Usage error, including an invalid `--title`, `--base-address`, `--time-zone`, or `--repository` value. |
| 73 | Cannot create: the directory exists and is not empty, the settings file exists, or a write or the repository creation failed. Everything created so far has been removed. |

Errors use the feature 03 report: `error:` with one `caused by:` line per cause.

## Exit status table

`docs/contributing/observability.md` gains:

| Status | Meaning |
| ------ | ------- |
| 73 | Cannot create an output file or directory (`EX_CANTCREAT`). |
