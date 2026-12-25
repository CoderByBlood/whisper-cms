# Research: Content Ingestion and Index

All decisions below resolve the plan's open points; none is left as NEEDS CLARIFICATION.

## R1. Index engine: `redb` 5

**No longer holds.** Since 2026-12-24 the engine is `tantivy`, for lookups and lists as well as for search (AD-118, specs/030-site-search research R1 and R15).
That it is "heavy for lookups" had not been measured. What follows is how `redb` was chosen.

**Decision**: `adapter-index` stores the content index in one `redb` 5.0 database file,
`<site directory>/index/content.redb`.

**Rationale**:
- Embedded, pure Rust, `MIT OR Apache-2.0`, maintained (5.0.1, 2026), one dependency (`libc`, on
  Unix only). It builds for every desktop and mobile target, with no C toolchain.
- ACID transactions with copy-on-write pages: a commit is atomic and crash-safe, and an unfinished
  write transaction leaves the last committed state (FR-005, SC-004) with no code of ours.
- MVCC: a read transaction keeps its snapshot while a write transaction runs, so readers in the
  same process see the old index or the new one whole (FR-005).
- Ordered tables give the queries of FR-007 directly: point lookups for identity and slug, and
  range scans for posts by date and a page's children.
- It is already on the `storage-engine` list of `banned-core-crates.toml`, so the guardrail keeps it
  inside `adapter-index` (FR-012).

**Alternatives considered**:
- **SQLite (`rusqlite`, bundled)**: mature and multi-process, but brings a C library, a C build on
  every mobile target, and SQL text as an interface; nothing here needs relational queries.
- **`tantivy`**: a search engine; right for full-text search (feature 30), heavy for lookups and
  ordered lists, and its segments make "atomic replace" our problem. Feature 30 may add it to
  `adapter-index` beside `redb`, behind the same port, by a schema change and a rebuild.
- **`fjall`** (LSM): strong for write-heavy loads; the index is written in bulk and read often.
- **LMDB (`heed`)**: fast and proven, but C and `unsafe` memory maps across the FFI boundary.
- **`sled`**: no stable release in years.
- **A serialized file read whole into memory**: simple, but every reader would load all bodies;
  it fails SC-002's spirit at 10,000 items and the 50 MB idle target once a server holds it.

## R2. Concurrency: one process owns the index at a time

**No longer holds.** Since 2026-12-24 any process may open and read the index at any time, also during a rebuild; only a second
rebuild gets `InUse` and exits 75 (AD-118, specs/030-site-search research R1 and R15).

**Decision**: open the database in `redb`'s `ExclusiveWriter` mode (its default). A second
process, whether it rebuilds or reads, gets `IndexError::InUse` and exits 75 with "the index is in
use by another WhisperCMS process; wait for it to finish". Within a process, any number of readers
and one rebuild run together through MVCC.

**Rationale**: `ExclusiveWriter` locks the whole file and works on every platform, including
Android, where `redb`'s multi-process `SingleWriter` mode is unsupported. Until the server (feature
18) exists, the only processes are commands, and refusing a second one is FR-006's behavior. The
server will own its index and rebuild it in-process, which MVCC already serves. Feature 39 may
switch desktop servers to `SingleWriter` without a port change.

**Alternatives considered**: a lock file of our own (duplicates `redb`'s lock and can go stale);
`SingleWriter` everywhere (fails on Android).

## R3. Atomic rebuild in one write transaction

**Changed on 2026-12-24** (AD-118, specs/030-site-search research R1 and R15): a rebuild is one commit of `tantivy` that takes away all
documents and adds the new ones; a damaged index is removed under the lock. What it promises is the same.

**Decision**: a rebuild is one `redb` write transaction that deletes every table, writes every
table again, writes the build record last, and commits with immediate durability. Dropping the
transaction without committing aborts it. When the file cannot be opened because it is damaged or
in an older `redb` file format, the rebuild deletes the file and creates a new one; there is
nothing to keep, since the old index was unusable.

**Rationale**: the previous index stays readable until the commit (FR-005); any failure before it,
including a failed `put`, an invalid item, a full disk, or a killed process, leaves it as it was.
Deleting every table, not only known ones, also removes tables of an older schema (FR-009).

**Alternatives considered**: build a second file and rename it over the first (rename over an open
file fails on Windows, and readers holding the old file would need reopening); delete then build
(leaves no index during the rebuild).

## R4. Build from the checked-out commit's tree

**Decision**: content is read from the Git tree of the checked-out commit through the existing
`SiteRepository::list` and `SiteRepository::read`, by a new `CommitContent` in `application` that
implements the `ContentFiles` port of feature 09 over a commit. `check_content` then runs
unchanged on it.

**Rationale**: the index is then a function of the commit alone (FR-001, FR-010), whatever the
working copy holds. Reusing `ContentFiles` reuses the check of feature 09 without a second path.

**Preconditions** (FR-017), checked in this order before anything is read:
1. the site directory holds a repository (`SiteRepositories::open`), otherwise exit 66;
2. it has a checked-out commit (`SiteRepository::checked_out`), otherwise exit 65;
3. no working-copy update is unfinished (`SiteRepository::unfinished_update`, added during
   implementation), otherwise exit 65 with "run `whisper pull`";
4. the checked-out commit is verified: it is in the history of the branch's recorded verified
   commit (`verified`, `contains`), otherwise exit 65;
5. the working copy has no uncommitted change under `site.toml`, `policy/`, or `content/`.

## R5. Uncommitted changes: a new `SiteRepository::uncommitted` method

**Decision**: add `fn uncommitted(&self, under: &[RepositoryPath]) -> Result<Vec<UncommittedChange>,
GitError>` to the `SiteRepository` port. It reports, under the given paths, tracked files whose
bytes differ from the index (`Changed`), tracked files that are absent (`Missing`), and files on
disk that are not tracked (`Added`), sorted by path. Names starting with `.` are ignored, as the
content check ignores them (feature 09 R9). `adapter-git` reuses its working-copy comparison and
adds a walk of the given folders.

**Rationale**: the existing `verify` also checks every object in the history, which is too slow to
run before each rebuild, and it does not report untracked files, which the spec counts as added.

## R6. Two passes, bounded memory

**Decision**: pass 1 runs `check_content` over `CommitContent` (front matter only; bodies are not
kept, as in feature 09). Pass 2, only when the check passes, reads each item's file again from the
same commit, splits off its body, and `put`s it into the open rebuild. Items are put in identity
order.

**Rationale**: memory holds one body at a time plus the front matter of all items; a commit's
blobs cannot change between passes, so both passes see the same bytes.

## R7. Storage layout (inside `adapter-index`)

**The layout changed on 2026-12-24**: lists of sorted keys in place of tables (specs/030-site-search research R7 and
data-model.md, AD-118). What is stored and found is the same.

**Decision**: tables, all keyed by bytes that sort as the queries need:

| Table | Key | Value |
|-------|-----|-------|
| `build` | `"build"` | schema version, commit, counts |
| `items` | kind byte + path | encoded item and body (R8) |
| `post_slugs` | slug | post path |
| `page_slugs` | parent path (empty for top) + `\0` + slug, so the children of a page are one key range that never reaches a grandchild | page path |
| `posts_by_date` | inverted instant (big-endian) + path; undated posts after every dated one | path |

A page's children are the range of `page_slugs` with its path as prefix, which is in slug order.

**Rationale**: every FR-007 query is one lookup or one range scan. The layout is private to the
adapter; only the port's answers are contracts.

## R8. Item encoding: owned by `application`

**Decision**: `application::index` provides `encode_item(&IndexedItem) -> Vec<u8>` and
`decode_item(&[u8], &TimeZoneName) -> Result<IndexedItem, IndexError>`: a versioned, length-prefixed encoding of
every field and the body, decoded through the `domain` constructors so that a damaged record is
reported as `IndexError::Damaged`, never accepted. Its version is part of `INDEX_SCHEMA_VERSION`.

**Rationale**: pure, property-tested once (SC-005), and the same for any engine. No serialization
dependency is needed.

**Alternatives considered**: `serde` with a binary format (a new dependency for a dozen fields);
the TOML front matter (only `adapter-config` may parse TOML, and adapters may not depend on each
other).

## R9. Schema version and stale indexes

**Decision**: `INDEX_SCHEMA_VERSION = 1` in `application::index`. Opening an index whose build
record has another version gives `IndexError::Stale { found }`; one with no build record, or whose
file is missing, gives `IndexError::Missing`; one that cannot be read or decoded gives
`IndexError::Damaged`. Each message ends "run `whisper rebuild-index`".

## R10. Equivalence: defined by the queries, tested as a merge gate

**Decision**: `application::index::snapshot(&impl ContentIndex) -> Result<IndexSnapshot,
IndexError>` gathers the build record and the answer of every FR-007 query for every item: every
post newest first, every page by walking `children` from the top, every item by identity, and every
slug lookup. Two indexes are equivalent when their snapshots are equal (FR-010).

The merge gate is `crates/whisper/tests/index_equivalence.rs`, which runs with the real adapters
and builds the index from one commit starting from: nothing; an index of an older commit; an index
of another schema version; a damaged file; a deleted folder; and items put in reverse and shuffled
order (through `IndexRebuild` directly). Every snapshot must equal the fresh build's. It runs in
`tests` on every platform, so it is part of the required checks. Feature 39 adds incremental
ingestion as another starting state.

## R11. Interruption tests (SC-004)

**Decision**: two tests. (1) A rebuild whose `put` fails part-way, and one dropped before `commit`,
leave the previous snapshot unchanged (conformance suite, so it holds for the fake and for the index).
(2) `whisper rebuild-index` is started on a large site and killed after a range of delays; after
each kill the index opens and its snapshot equals either the old or the new build. Either outcome
passes, so the timing cannot make the test flaky.

## R12. Telemetry

**Decision**: span `whisper.index.rebuild` (field `outcome`: `built`, `refused`, or `failed`);
counter `whisper.index.items` (`kind` = `post` or `page`), the items written; histogram
`whisper.index.rebuild.duration` (seconds). Paths, titles, slugs, bodies, and commits are never
labels or fields; the commit appears only in the command's report. The content check inside keeps
its own `whisper.content.check` span.

## R13. Exit statuses

**Decision**: 0 built; 1 a file could not be read or written; 2 bad options; 65 unverified or
unfinished checkout, uncommitted changes, or a damaged repository; 66 no repository; 73 the index
location cannot be created; 75 the index is in use; 78 invalid settings, configuration, policy, or
content, reported exactly as `whisper validate` reports them.

## R14. Performance

**Decision**: SC-001 is tested with 10,000 posts of 10 KB in `crates/whisper/tests/index_timing.rs`,
with ten times the bound in debug builds, as earlier features do. Pass 2 writes every item in one
transaction, about 100 MB here, well within 60 s. SC-002 is tested on the same index
with 1,000 random lookups.
