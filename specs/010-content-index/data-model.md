# Data Model: Content Ingestion and Index

Types are listed by crate. Everything not named here is unchanged from features 07 to 09.

## domain

### `configuration::SiteDirectory` (changed)

| Member | Meaning |
|--------|---------|
| `index(&self) -> PathBuf` | `<site directory>/index`, the folder of the content index (FR-004). Never inside `repository()`. |

### `repository::UncommittedChange` (new)

| Variant | Meaning |
|---------|---------|
| `Changed { path }` | A tracked file whose bytes differ from the checked-out commit. |
| `Missing { path }` | A tracked file absent from the working copy. |
| `Added { path }` | A file in the working copy that is not tracked. |

`path` is the repository-relative path with `/` separators. Ordered by path, then variant.
`Display`: `changed: content/posts/a.md`, `missing: …`, `added: …`.

## application

### `index::IndexedItem`

| Field | Type | Rule |
|-------|------|------|
| `item` | `ContentItem` | A valid post or page of feature 09. |
| `body` | `String` | The Markdown after the front matter, byte for byte (FR-008). |

### `index::IndexBuild`

| Field | Type | Rule |
|-------|------|------|
| `schema_version` | `u32` | `INDEX_SCHEMA_VERSION` when written. |
| `commit` | `CommitId` | The commit the content was read from. |
| `zone` | `TimeZoneName` | The site's time zone, in which the dates of addresses and archives are shown (added during implementation). Dates are stored in UTC, so decoding an item does not need it (since 2026-12-24). |
| `posts` | `u64` | Number of posts. |
| `pages` | `u64` | Number of pages. |

### `index::INDEX_SCHEMA_VERSION`

`u32 = 1`. Changes whenever the stored layout or the item encoding changes (research R8, R9).

### `index::IndexError`

| Variant | When | Message ends with |
|---------|------|-------------------|
| `Missing` | No index file, or no build record. | "run `whisper rebuild-index`" |
| `Stale { found: u32 }` | The build record's schema version is not `INDEX_SCHEMA_VERSION`. | "run `whisper rebuild-index`" |
| `Damaged { reason }` | The file or a record cannot be read or decoded. | "run `whisper rebuild-index`" |
| `InUse` | Another process has the index open (research R2). | "wait for it to finish" |
| `Unwritable { path, reason }` | The index folder or file cannot be created or written. | the operating system's reason |

### `index::IndexSnapshot`

The answer of every FR-007 query (research R10): the `IndexBuild`; post identities newest first;
the page tree as `(parent, children)` pairs from the top; every `IndexedItem` in identity order;
and every slug lookup's answer. `PartialEq` defines equivalence (FR-010).

### `index::Rebuilt`

What a successful rebuild reports: the `IndexBuild` and the elapsed time.

### `index::RebuildError`

| Variant | Exit | Meaning |
|---------|------|---------|
| `NoRepository` | 66 | The site directory holds no repository. |
| `NothingCheckedOut` | 65 | The repository has no checked-out commit. |
| `UnfinishedUpdate { target }` | 65 | A working-copy update is recorded as unfinished. |
| `Unverified { commit }` | 65 | The checked-out commit is not in the history of its branch's verified commit. |
| `Uncommitted(Vec<UncommittedChange>)` | 65 | Changes under `site.toml`, `policy/`, or `content/`. |
| `Invalid(Invalid)` | 78 | Content problems, as `whisper validate` reports them (FR-016). |
| `Git(GitError)` | 65 or 1 | As `whisper pull` maps them. |
| `Index(IndexError)` | 75, 73, or 1 | `InUse` 75; `Unwritable` 73; otherwise 1. |

### `index::CommitContent<'a, R>`

Implements `content::ContentFiles` over `R: SiteRepository` at one `CommitId`, rooted at the
repository path. Tree entries map to `EntryKind`: files to `File`, links to `Link`, submodules and
anything else to `Other`. Reads go through `SiteRepository::read` with the limit given.

### Telemetry (`telemetry::catalogue`)

| Instrument | Kind | Unit | Labels |
|------------|------|------|--------|
| `INDEX_ITEMS` `whisper.index.items` | counter | `1` | `kind` |
| `INDEX_REBUILD_DURATION` `whisper.index.rebuild.duration` | histogram | `s` | none |

Span `whisper.index.rebuild`, field `outcome` = `built`, `refused`, or `failed` (research R12).

## adapter-index (new crate)

### `SiteIndex`

Implements `IndexStore` for one index folder. `SiteIndex::new(folder: PathBuf)` does no I/O. Fields and
keys: specs/030-site-search/data-model.md (since 2026-12-24, AD-118). Each opening checks the files and
gives a reader that keeps its state; a rebuild holds a lock for as long as it runs.

## Relationships

```text
SiteDirectory ──index()──▶ SiteIndex (IndexStore)
     │                         ├── open() ──▶ ContentIndex (queries) ──snapshot()──▶ IndexSnapshot
     └─repository()─▶ SiteRepository ─▶ CommitContent (ContentFiles) ─check_content─▶ ContentSet
                                                     └─ pass 2: IndexedItem ─put()─▶ IndexRebuild ─commit(IndexBuild)
```
