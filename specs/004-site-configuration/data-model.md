# Data Model: Site Configuration and Local Instance Settings

Lengths count Unicode scalar values (`char`s). Every type below is built only through a
constructor that checks its rules, so an invalid value cannot exist (Principle XV).

## Files and layout

```text
<site directory>/              # SiteDirectory: absolute path, from local settings
└── repository/                # the instance's working copy of the site repository
    ├── .git/
    └── site.toml              # SiteConfiguration (fixed name, at the repository root)

<settings file>                # InstanceSettings, e.g. ~/.config/whispercms/instance.toml
```

Later features add their data stores beside `repository/` in the site directory (Principle IV),
and their own files or sections to the repository.

## Site configuration (`site.toml`, in the repository)

```toml
schema = 1

[site]
title = "Example"
description = "Notes on examples"      # optional
base_address = "https://example.com/"
time_zone = "Europe/London"            # optional, default "UTC"

[environments]
production = "main"
staging = "staging"
```

| Setting | Type | Required | Default | Rule |
| ------- | ---- | -------- | ------- | ---- |
| `schema` | integer | yes | — | Must be a schema version this release supports: `1`. |
| `site.title` | string | yes | — | `SiteTitle`. |
| `site.description` | string | no | none | `SiteDescription`. |
| `site.base_address` | string | yes | — | `BaseAddress`. |
| `site.time_zone` | string | no | `"UTC"` | `TimeZoneName`. |
| `environments` | table of strings | yes | — | `Environments`. |

No other keys are allowed at any level.

## Local instance settings (settings file, never committed)

```toml
schema = 1
site_directory = "/srv/whisper/example"   # relative paths: from this file's directory
repository = "https://git.example.com/example.git"   # optional
```

| Setting | Type | Required | Default | Option / variable | Rule |
| ------- | ---- | -------- | ------- | ----------------- | ---- |
| `schema` | integer | yes, in a file | — | — | `1`. |
| `site_directory` | string | yes, from some source | — | `--site-dir` / `WHISPER_SITE_DIR` | `SiteDirectory`. |
| `repository` | string | no | none | `--repository` / `WHISPER_REPOSITORY` | `RepositorySource`. |

An unknown key that names a site setting (`site`, `title`, `description`, `base_address`,
`time_zone`, `environments`) is reported as `site-setting-in-local-settings` instead of
`unknown-setting`.

## Domain types (`domain::configuration`)

| Type | Holds | Rules (constructor error) |
| ---- | ----- | ------------------------- |
| `SchemaVersion` | `u32` | `SITE_SCHEMA` and `SETTINGS_SCHEMA` are both `1`; any other value is `Unsupported { found, newest }`, which says whether a newer release or a migration is needed. |
| `SiteTitle` | `String` | 1–200 characters; no control characters; no leading or trailing whitespace. |
| `SiteDescription` | `String` | 1–1,000 characters; no control characters except line feed; no leading or trailing whitespace. |
| `BaseAddress` | `url::Url` | Absolute; scheme `http` or `https`; a host; no user name, password, query, or fragment. Stored with a trailing `/` on the path (research R5). |
| `TimeZoneName` | `String` | A name in the bundled IANA database; stored as the database's canonical name (research R4). |
| `EnvironmentName` | `String` | 1–32 characters; ASCII lowercase letter first, then lowercase letters, digits, or `-`. |
| `BranchName` | `String` | 1–100 characters of ASCII letters, digits, `-`, `_`, `.`, `/`; does not start with `-`, `.`, or `/`; does not end with `/`, `.`, or `.lock`; contains no `..`, `//`, or `/.`; is not `HEAD`. A subset of `git check-ref-format`. |
| `Environments` | `BTreeMap<EnvironmentName, BranchName>` | 1–16 entries; no two environments name the same branch. |
| `SiteConfiguration` | schema, title, description, base address, time zone, environments | All of the above. |
| `Fingerprint` | 32 bytes | Computed only from a `SiteConfiguration`; displayed as `sha256:<64 lowercase hex digits>`. |
| `SiteDirectory` | `PathBuf` | Absolute. |
| `RemoteAddress` | `String` | `https://host/path` without user name or password; `ssh://[user@]host[:port]/path`; or `user@host:path`. Refused: `http://`, `git://`, any password, an `https` user name (research R11). |
| `RepositorySource` | `Local(PathBuf)` or `Remote(RemoteAddress)` | A value with `://` or the short SSH form is remote; anything else is a path, made absolute. |
| `InstanceSettings` | site directory, optional repository source | All of the above. |

`SiteDirectory::repository()` is `<site directory>/repository`, and
`SiteDirectory::site_configuration()` is `<site directory>/repository/site.toml`.

### Fingerprint encoding

The SHA-256 input is the UTF-8 text `whispercms-site-configuration\n` followed by one line per
value, in this order:

```text
schema:<len>:<decimal>\n
site.title:<len>:<value>\n
site.description:<len>:<value>\n     (or "site.description:-\n" when absent)
site.base_address:<len>:<value>\n
site.time_zone:<len>:<value>\n
environments.<name>:<len>:<branch>\n (one line per entry, in name order)
```

`<len>` is the value's length in bytes. Because every value is length-prefixed and names are
restricted, two different configurations cannot produce the same input.

## Application types (`application::configuration`)

| Type | Purpose |
| ---- | ------- |
| `Position { line, column }` | 1-based; the column counts characters. |
| `Document`, `Node`, `Value` | Format-neutral parsed file: every node has a `Position`. `Value` is `String`, `Integer`, `Float`, `Boolean`, `DateTime`, `Array`, or `Table` (a list of keyed nodes in file order, each key with its own position). |
| `SourceFile { path, document }` | A parsed file and where it came from. |
| `Field { name, kind, required, default, summary }` | One schema entry; `kind` is `Integer`, `String`, or `StringTable`. |
| `SITE_SCHEMA`, `SETTINGS_SCHEMA` | The two schemas as `&[Field]`, the source for R12's documentation check. |
| `Problem { code, file, position, setting, message, expected, help }` | One defect. `message` never contains a setting value. |
| `ProblemCode` | `syntax`, `not-utf8`, `byte-order-mark`, `too-large`, `is-link`, `not-found`, `unreadable`, `unsupported-schema`, `unknown-setting`, `site-setting-in-local-settings`, `missing-setting`, `wrong-type`, `invalid-value`, `duplicate-branch`, `credential-in-address`, `insecure-address`. |
| `Problems` | At most 50 problems per file, in file order, plus a count of those left out. |
| `SettingsLocation { path, origin }` | `origin` is `Option`, `Environment`, or `Default`. |
| `Overrides { site_directory, repository }` | Values from options or environment, already non-empty and absolute where they are paths. |
| `LoadedConfiguration { settings, site, fingerprint, files }` | The result of a successful load; `files` lists the files read. |
| `NewSite { directory, site, settings_path, repository }` | The request for `init`: the target directory, the starter `SiteConfiguration`, where to write the settings, and an optional `RepositorySource`; the option defaults are in contracts/whisper-cli.md. |

### Load states

```text
resolve settings location ──> read settings ──> resolve InstanceSettings ──> read site.toml
                                   │                    │                        │
                                   └── problems ────────┴──── problems ──────────┴──> Invalid (78)
                                                                                     │
                                                       valid ──> fingerprint ──> Loaded
```

A load is all-or-nothing: either every file is valid and a `LoadedConfiguration` is returned, or
the problems from every file read so far are returned and nothing is used.
