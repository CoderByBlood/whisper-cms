# Contract: `whisper` Command Line (feature 05 changes)

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Extends specs/004-site-configuration/contracts/whisper-cli.md. Problem formats, the JSON report
shape, instance options, and exit statuses are unchanged unless stated here.

## `whisper policy validate`

```text
whisper policy validate [--settings FILE] [--site-dir DIR] [--repository ADDRESS]
                        [--site REPOSITORY] [--format human|json]
```

Finds the site exactly as `whisper validate` does (instance options, or `--site` for a repository
alone), then checks only the policy files in `<repository>/policy/`.

Human output when valid (standard output):

```text
checked /srv/example/repository/policy/identities.toml
checked /srv/example/repository/policy/roles.toml
policy is valid
policy fingerprint sha256:<64 hex digits>
```

When invalid, problems go to standard error in the `whisper validate` format, with the new codes in
data-model.md, followed by `error: policy is invalid (N problems in M files)`.

The JSON report has the same shape as `whisper validate`'s, with `"fingerprint"` holding the policy
fingerprint.

| Status | When |
| ------ | ---- |
| 0 | Valid. |
| 2 | Usage error. |
| 78 | Invalid policy, or the site could not be found or read. |

## `whisper validate`

Also checks the policy set after the site configuration, lists the policy files among the files
checked, and adds a line after the configuration fingerprint:

```text
policy fingerprint sha256:<64 hex digits>
```

The JSON report gains `"policy_fingerprint"` (null when invalid). Status 78 when either the
configuration or the policy is invalid; policy problems are reported only when the configuration
is valid, because the repository location comes from it.

## `whisper init`

```text
whisper init <DIRECTORY> --admin NAME [--admin-name TEXT] [--settings FILE] [--title TEXT]
                         [--base-address URL] [--time-zone NAME] [--repository ADDRESS]
```

| Option | Default |
| ------ | ------- |
| `--admin` | required: the first administrator's name, giving identity `admin:<NAME>` |
| `--admin-name` | `<NAME>`: the administrator's display name |

Also writes `policy/roles.toml` and `policy/identities.toml` after `site.toml`; since 2026-12-17
(feature 08) also `policy/signers.toml`; and since 2026-12-25 (feature 32), unless `--no-theme` is given,
the default theme in `extensions/`, `policy/whispercms-publisher.toml`, and
`policy/whispercms-grants.toml`. The output then names the theme and what it brings, and step 2 adds
`extensions` too (specs/032-default-theme/contracts/whisper-cli.md). Output gains one
line after the site configuration, and step 2 adds the policy files:

```text
created site directory /srv/example
created repository /srv/example/repository (branch main, no commits)
created site configuration /srv/example/repository/site.toml
created policy /srv/example/repository/policy (administrator admin:ana)
created settings /home/ana/.config/whispercms/instance.toml

next steps:
  1. review /srv/example/repository/site.toml and /srv/example/repository/policy
  2. make the first signed commit:
       git -C /srv/example/repository add site.toml policy
       git -C /srv/example/repository commit -S -m "Create site"
  3. whisper validate
```

| Status | When |
| ------ | ---- |
| 2 | Also: `--admin` missing, or an invalid `--admin` or `--admin-name` value. Nothing is created. |
