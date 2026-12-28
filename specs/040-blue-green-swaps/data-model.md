# Data Model: Blue-Green Configuration Swaps

## Instance

What visitors are answered from. Nothing in it changes but `site`, whose content is exchanged (AD-161).

| Part | What | From |
| ---- | ---- | ---- |
| `site` | The live site: index, configuration, theme, media, sitemap, state | The commit |
| `events` | The plugins with their endpoints and services | The commit, and the secrets |
| `rules` | Rate limit, CORS, base address, host names, `kept_out` | The commit, and the host names of the machine's settings |
| `began` | The commit that it was made for; content-only changes are measured against it | |
| `policy` | Decides about the commits that come next | The commit |
| `folder` | Its index folder, with a shared lock | |

**States**: *making* → *ready* → *present* → *finishing* → gone; from *making* and *ready* also → *given up*. There is exactly one *present* instance, at most one *making* or *ready*, and at most two *finishing*.

## Swap

| Field | Rule |
| ----- | ---- |
| `from`, `to` | Commits |
| `changed` | Of `site.toml`, `policy`, `extensions`, `settings`; at least one |
| `step` | `repository`, `integrity`, `configuration`, `extensions`, `content`, `certificate`, `started`, `sitemap`, `pages`, `exchange` |
| `outcome` | Swapped, or a `Failure` |

## Failure

| Field | Rule |
| ----- | ---- |
| `step` | As above |
| `reason` | Text for the log; no secret and no text of the site |
| `passing` | Whether it is tried again without another commit (research R9) |
| `problems` | Those of files, if they are the reason |

## Sample

| Field | Rule |
| ----- | ---- |
| `kind` | Front page, listing, item of a type, archive of a taxonomy, search, not found |
| `address` | The first one that a visitor can see at the moment; without one, the kind is left out. `path` is the same below the base address, as a request has it |

A sample fails if the new site's answer is not a page of its theme, and the old site's answer to its own sample of that kind is one.

## Index folder

```text
index/
├── present          # the number of a folder; replaced whole
└── <number>/        # one index with its sitemap
    └── in_use       # locked by whoever reads or writes the folder
```

- `present` missing, unreadable, or naming no folder: there is no index, and a start builds one.
- Everything else in `index/`, also files of an earlier version, is removed at a start.
- All of it is derived. Schema 18 adds `authors`, a digest of the names that may be authors.

## Served

The commit that a server served last, in `ops/served.toml`, with a schema version. Its only writer is the server, under its lock.

| Field | Rule |
| ----- | ---- |
| `environment` | The environment that was served |
| `commit` | A commit that visitors could get from this server |

It is replaced whole and waited for on the disk. If it is missing, damaged, or of a newer schema, there is none, and a warning says so. A failed write is a warning too.

## Changed

| What | Change |
| ---- | ------ |
| `Why::Configuration(parts)` | Becomes `Why::Swap(Failure)`; its kind is `swap` instead of `configuration` |
| `Watched::started` | The commit that the present instance began with |
