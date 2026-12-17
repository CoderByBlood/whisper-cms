# Configuration

WhisperCMS has two layers of configuration (Principles X and XI):

- **Site configuration** (`site.toml`) is about the site itself. It is kept in the site's Git
  repository, so every change to it is versioned and reviewed like content. Every instance of the
  site reads the same file.
- **Local instance settings** (the settings file) are about one machine: where the site
  directory is, and where the repository comes from. They are never committed.

Both are TOML, checked against the schemas below, and read once when a command starts. If either
is invalid, the command stops before it does anything else and reports every problem it found
(exit status 78).

`whisper init <DIR> --admin <NAME>` creates both, and `whisper validate` checks them
(`whisper validate --help` lists the options). The site repository also holds the site's policy,
in `policy/`, which is described in [policy](policy.md).

## Where the files are

```text
<site directory>/              site_directory, from the local settings
└── repository/                the instance's working copy of the site repository
    ├── .git/
    └── site.toml              the site configuration

<settings file>                the local instance settings
```

The settings file is the first of:

1. `--settings <FILE>`;
2. the `WHISPER_SETTINGS` environment variable;
3. the default location:

| Platform | Default settings file |
| -------- | --------------------- |
| macOS | `$HOME/Library/Application Support/WhisperCMS/instance.toml` |
| Windows | `%APPDATA%\WhisperCMS\instance.toml` |
| Linux and others | `$XDG_CONFIG_HOME/whispercms/instance.toml`, or `$HOME/.config/whispercms/instance.toml` |

The default file may be missing when `--site-dir` or `WHISPER_SITE_DIR` gives the site
directory. A file named by `--settings` or `WHISPER_SETTINGS` must exist.

Each file must be UTF-8 without a byte-order mark and at most 1 MiB. `site.toml` must be a
regular file in the repository, not a link; the settings file may be a link, as container
platforms mount it so.

## Site configuration

```toml
schema = 1

[site]
title = "Example"
description = "Notes on examples"
base_address = "https://example.com/"
time_zone = "Europe/London"

[environments]
production = "main"
staging = "staging"
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `schema` | integer | yes | — | `1`. |
| `site.title` | string | yes | — | 1–200 characters, no control characters, no leading or trailing whitespace. |
| `site.description` | string | no | — | 1–1,000 characters, no control characters except line feeds, no leading or trailing whitespace. |
| `site.base_address` | string | yes | — | An absolute `http` or `https` address with a host and no user name, password, query, or fragment. A trailing `/` is added. |
| `site.time_zone` | string | no | `"UTC"` | An IANA time zone name, such as `Europe/London`. |
| `environments` | table of strings | yes | — | 1–16 entries. Each name is 1–32 characters: a lowercase letter, then lowercase letters, digits, or `-`. Each value is a Git branch name of 1–100 ASCII letters, digits, `-`, `_`, `.`, and `/`, not starting with `-`, `.`, or `/`, not ending with `/`, `.`, or `.lock`, without `..`, `//`, or `/.`, and not `HEAD`. No two environments may name the same branch. |

No other settings are allowed, at any level.

The site configuration's fingerprint, `sha256:` and 64 hexadecimal digits, identifies its
values: two files with the same values have the same fingerprint, whatever their comments,
order, or spacing. `whisper validate` prints it.

### The starter file

`whisper init` writes this file, with the title taken from the directory name unless `--title`
gives one:

```toml
# WhisperCMS site configuration. It is versioned with the site, and every instance of the site
# reads it. Reference: docs/configuration.md

# The schema version of this file.
schema = 1

[site]
# The site's title.
title = "blog"

# A short description of the site.
# description = "Notes on examples"

# The public address the site is served from.
base_address = "http://localhost:8080/"

# The IANA time zone dates are shown in.
time_zone = "UTC"

# Each environment's name and the branch that holds it.
[environments]
production = "main"
# staging = "staging"
```

## Local instance settings

```toml
schema = 1
site_directory = "/srv/whisper/example"
repository = "https://git.example.com/example.git"
```

| Setting | Type | Required | Default | Allowed values |
| ------- | ---- | -------- | ------- | -------------- |
| `schema` | integer | yes | — | `1`. |
| `site_directory` | string | yes | — | A path. A relative path is relative to the settings file's directory. |
| `repository` | string | no | — | A path, or a remote address: `https://host/path` without a user name or password, `ssh://[user@]host[:port]/path`, or `user@host:path`. `http://` and `git://` are refused. `whisper pull` clones and pulls from paths (which need the `git` program) and `https://` addresses; SSH addresses are refused there until a later release. |
| `repository_certificate` | string | no | — | A PEM file holding the certificate authority of a self-hosted HTTPS Git server, trusted besides the platform's trust store; relative to the settings file's directory. `whisper pull` refuses a file it cannot read or that holds no certificate (exit 78). |
| `trusted_commit` | string | no | — | The full id of a commit, 40 lowercase hexadecimal digits: the first commit this instance trusts. `whisper pull` needs it (exit 78) and takes only later commits signed by someone the [policy](policy.md#signers-file) allows. Copy it from a source you trust, such as `git log` in the repository you committed it in. |
| `secrets.key` | string | no | `"platform"` | Where the secrets store's protection key comes from: `"platform"` (the platform's credential store), `"file"` (`secrets.key_file`), or `"environment"` (the `WHISPER_SECRETS_KEY` variable). See [Secrets](secrets.md). |
| `secrets.key_file` | string | no | — | Required when `secrets.key` is `"file"`, and refused otherwise. A path outside the site directory, relative to the settings file's directory; on Unix the file must not be readable or writable by its group or others. |

Site settings (`site`, `title`, `description`, `base_address`, `time_zone`, `environments`) are
refused here: change them in `site.toml`, where they are versioned.

These settings can also be given for one command, and then win over the file:

| Setting | Option | Variable |
| ------- | ------ | -------- |
| `site_directory` | `--site-dir <DIR>` | `WHISPER_SITE_DIR` |
| `repository` | `--repository <SOURCE>` | `WHISPER_REPOSITORY` |

An option wins over its variable, which wins over the file. An empty variable counts as unset.
A relative path given this way is relative to the current directory.

## Problems

Every problem names its file and, where it has one, its line and column, the setting, what was
expected, and how to fix it. Problems never include a setting's value, so reports are safe to
share. At most 50 problems are listed per file, followed by a count of the rest.

| Code | Meaning |
| ---- | ------- |
| `syntax` | The file is not valid TOML. |
| `not-utf8` | The file is not UTF-8 text. |
| `byte-order-mark` | The file starts with a byte-order mark. |
| `too-large` | The file is larger than 1 MiB. |
| `is-link` | `site.toml` is a link. |
| `not-found` | The file does not exist. |
| `unreadable` | The file cannot be read. |
| `unsupported-schema` | The file's `schema` is not `1`: it needs a newer release, or migrating. |
| `unknown-setting` | A setting the schema does not have; a close name is suggested. |
| `site-setting-in-local-settings` | A site setting in the settings file. |
| `missing-setting` | A required setting is missing. |
| `wrong-type` | A setting has the wrong kind of value. |
| `invalid-value` | A setting's value breaks its rule. |
| `duplicate-branch` | Two environments name the same branch. |
| `credential-in-address` | An address contains a user name or password. |
| `insecure-address` | A repository address uses `http://` or `git://`. |

The policy files in `policy/` are checked with the same rules, and have problem codes of their
own: see [policy](policy.md#problems).
