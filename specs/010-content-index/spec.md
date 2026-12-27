# Feature Specification: Content Ingestion and Index

**Feature Branch**: `010-content-index`
**Created**: 2026-12-17
**Status**: Draft
**Input**: User description: "Feature 10. Content ingestion and index. Scan the repository, split
front matter from body, and build the derived content index through `adapter-index`, behind the
`IndexStore` port. Adds `whisper rebuild-index`, and switches on the merge gate that verifies a
rebuild produces an equivalent index. The plan chooses the index engine and records why; a schema
change may be applied by rebuilding. Incremental updates of a running index arrive with live
content updates (39). *(IV)*"

## Clarifications

### Session 2026-12-17

- Q: When the site repository has invalid content, what does `whisper rebuild-index` do? → A:
  It refuses, reports every problem as `whisper validate` does, and leaves the existing index
  unchanged.
- Q: What is the index built from? → A: The files of the verified commit that is checked out; it
  refuses when the working copy has uncommitted changes to content or configuration (and, since
  2026-12-27, to `extensions/`).
- Amendment (analysis, approved by the user on 2026-12-17): FR-006 and the edge case "Readers
  during a rebuild" say that another process is told the index is in use, since one process opens
  an index at a time (research R2).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Build the content index from the repository (Priority: P1)

An administrator has a site repository with posts and pages. They run `whisper rebuild-index`.
WhisperCMS reads every content file, checks it with the rules of feature 09, and builds the
site's content index: one entry per post and page, holding its fields and its Markdown body. The
command reports how many posts and pages it indexed and which commit they came from. Later
features (rendering, archives, search, the admin client) read content from this index instead of
from the files.

**Why this priority**: Every reader of content depends on the index. Without it there is nothing
to serve or browse.

**Independent Test**: Create a site with a few posts and pages, run `whisper rebuild-index`, and
read every item back from the index: each has the same fields and body as its file.

**Acceptance Scenarios**:

1. **Given** a site with 3 posts and 2 pages, all valid, **When** the administrator runs
   `whisper rebuild-index`, **Then** the index holds exactly those 5 items, the command reports
   "indexed 3 posts and 2 pages" with the commit, and exits 0.
2. **Given** a site with no content, **When** the index is rebuilt, **Then** the index exists and
   is empty, and the command reports 0 posts and 0 pages.
3. **Given** an index already built, **When** a post's file is changed and committed and the index
   is rebuilt, **Then** the index holds the changed post and nothing of its old version.
4. **Given** an index already built, **When** a post's file is deleted and the index is rebuilt,
   **Then** the post is no longer in the index.
5. **Given** `--format json`, **When** the index is rebuilt, **Then** the report is one JSON
   object with the counts, the commit, and the index's schema version.

---

### User Story 2 - Query content through the index (Priority: P1)

Code that needs content (later the renderer, archives, feeds, and the admin client) asks the index
instead of reading files: an item by its identity; a post or page by its slug; posts newest
first; a page's children and ancestors; and how many posts and pages there are. The answers are
the same whichever engine stores the index.

**Why this priority**: The index is only useful through its queries, and the queries are the
contract later features build on.

**Independent Test**: Build an index from a known set of items and check each query's answer
against the items themselves.

**Acceptance Scenarios**:

1. **Given** an indexed post `posts/2026/hello`, **When** it is looked up by identity, **Then**
   the index returns it with every field and its body exactly as written.
2. **Given** indexed posts with dates, **When** posts are listed newest first, **Then** they come
   in descending date order, ties broken by identity, and posts without a date come last, by
   identity.
3. **Given** a page `about` with child pages `about/team` and `about/history`, **When** the
   children of `about` are asked for, **Then** both are returned in a fixed order, and the
   ancestors of `about/team` are `about`.
4. **Given** a slug that no item has, **When** it is looked up, **Then** the index answers that
   there is none, which is not an error.

---

### User Story 3 - Trust that a rebuild is always equivalent (Priority: P2)

The index is derived: it can be deleted at any time and rebuilt from Git. A maintainer needs
confidence that rebuilding never changes what the site serves. The merge gate proves it: building
the index from the same commit, whatever its starting state (empty, an older index, a damaged or
deleted index, or items ingested in a different order), always yields an equivalent index.

**Why this priority**: Constitution Principle IV requires this, and it guards every later feature
that changes how the index is built. It follows US1 because it tests US1's result.

**Independent Test**: Build the index from one commit in several ways and compare their contents;
all must be equal.

**Acceptance Scenarios**:

1. **Given** a commit, **When** the index is built twice from scratch, **Then** both indexes have
   the same contents.
2. **Given** an index built from an older commit, **When** it is rebuilt from a newer commit,
   **Then** its contents equal those of an index built from scratch from the newer commit.
3. **Given** an index whose files were deleted or damaged, **When** it is rebuilt, **Then** it is
   recreated without error and equals a fresh build.
4. **Given** an index built by an older version of WhisperCMS with a different schema version,
   **When** WhisperCMS opens it, **Then** it reports that the index must be rebuilt, and
   `whisper rebuild-index` rebuilds it in the current schema.

---

### Edge Cases

- **Invalid content**: some content files break the rules of feature 09; the rebuild refuses,
  reports every problem as `whisper validate` does, and leaves the existing index unchanged.
- **Uncommitted changes**: a content or configuration file, or a file under `extensions/`, in the
  working copy differs from the checked-out commit, or a file has been added; the rebuild refuses,
  names the changed files, and says to commit or discard them.
- **Unverified checkout**: the checked-out commit is not verified, or an update of the working copy
  was interrupted; the rebuild refuses and says to run `whisper pull` or `whisper integrity`.
- **No repository**: the site directory has no repository yet; the command refuses and says to
  run `whisper pull` or `whisper init` first.
- **Interrupted rebuild**: the process stops or the disk fills while rebuilding; the previous
  index stays usable and complete, never half-built, and the next rebuild succeeds.
- **Two rebuilds at once**: a second `rebuild-index` while one is running waits for it or refuses
  with a clear message; it never corrupts the index.
- **Readers during a rebuild**: readers in the same process see the old or the new index whole,
  never a mix; so does another process (changed on 2026-12-24 by feature 30, AD-118).
- **Index deleted**: the index folder is deleted by hand; the next rebuild recreates it, and
  anything that opens it before then is told to rebuild.
- **Unreadable index location**: the index folder cannot be created or written; the command
  refuses with the path and the operating system's reason.
- **Large site**: a site with 10,000 posts is rebuilt well within the large-rebuild target.
- **Drafts**: draft items are indexed like published ones, with their status; deciding what is
  shown is feature 11's job.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: WhisperCMS MUST build the content index from the files of the verified commit that
  is checked out in the site repository: it lists the
  content files, splits each file's front matter from its body, checks every item and the set of
  items with the rules of feature 09, and stores each post and page with all its fields, its
  body, and its final HTML (the last since 2026-12-24, feature 30, AD-123).
- **FR-002**: The content index MUST be a derived store (Principle IV): everything in it comes from
  the repository, it holds nothing that cannot be rebuilt, it is never backed up, and deleting it
  loses nothing.
- **FR-003**: `whisper rebuild-index` MUST rebuild the index from scratch from the repository,
  finding the instance as `whisper validate` does (`--settings`, `--site-dir`, `--repository`, and
  their variables), and MUST report the number of posts and pages indexed and the commit they
  came from, in human form or, with `--format json`, as one JSON object.
- **FR-004**: The index MUST live in the site directory, beside the repository, and MUST NOT be
  inside the repository.
- **FR-005**: A rebuild MUST replace the index atomically: until it completes, the previous index
  stays complete and readable, and readers see either the old index or the new one whole. A
  failed or interrupted rebuild MUST leave the previous index as it was.
- **FR-006**: Only one rebuild of a site's index MUST run at a time; a second one refuses with a
  message saying the index is in use by another WhisperCMS process.
- **FR-007**: The index MUST answer these queries, the same way whatever engine stores it:
  - an item by its identity (kind and path);
  - a post by its slug, and a page by its parent and slug;
  - posts in descending date order, ties by identity, posts without a date last;
  - the children of a page, in order by slug, and the ancestors of a page, nearest first;
  - the number of posts and of pages.
- **FR-008**: Every item read from the index MUST equal the item that was ingested, field for field,
  with its body byte for byte.
- **FR-009**: The index MUST record the schema version it was built with and the commit it was built
  from. Opening an index with another schema version, or one that is missing or damaged, MUST
  report that it must be rebuilt and name `whisper rebuild-index`; a schema change is applied by
  rebuilding, not by migrating.
- **FR-010**: Building the index from the same commit MUST always yield an equivalent index,
  whatever the starting state and the order in which items are ingested. Two indexes are
  equivalent when every query of FR-007 gives the same answer and their recorded schema versions
  and commits are equal.
- **FR-011**: A test MUST prove FR-010, and it MUST be part of the merge gates (the index-rebuild
  equivalence test).
- **FR-012**: The storage engine MUST be embedded, owned by `adapter-index` alone, and reached only
  through the `IndexStore` port; no other crate names its types (Principle IV.4).
- **FR-013**: Every refusal MUST name what is wrong and how to fix it, and exit with a documented
  status: content or configuration that is invalid, no repository, an unverified checkout or
  uncommitted changes, an index location that cannot be written, or a rebuild already running.
- **FR-014**: A rebuild MUST emit a span and a metric with the number of items indexed by kind and
  the time taken, with no content in them (titles, bodies, and paths are content).
- **FR-015**: The index's content MUST be readable on every supported platform, including in the
  admin clients on Android, iOS, and iPadOS.
- **FR-016**: A rebuild MUST refuse, and leave the existing index unchanged, when any content,
  configuration, or policy is invalid; it MUST report every problem as `whisper validate` does
  and exit with the same status.
- **FR-017**: A rebuild MUST refuse when the checked-out commit is not verified, when an update of
  the working copy is unfinished, or when the working copy has uncommitted changes to content,
  configuration, or `extensions/` (a changed, added, or deleted file); the refusal names the files
  and says to commit or discard them, or to run `whisper pull`. (`extensions/` since 2026-12-27:
  the components and media providers of plugins shape the index since features 36 and 37.)

### Key Entities

- **Content Index**: the derived store of a site's content: every post and page, with fields and
  body; the commit it was built from; and its schema version. One per site directory.
- **Index Schema Version**: a number that changes whenever the index's layout changes; an index of
  another version is rebuilt, never migrated.
- **Indexed Item**: a post or page as stored in the index: its identity, all its fields, and its
  body. Equal to the content item of feature 09 that it came from.
- **Rebuild Report**: what a rebuild tells the administrator: the counts of posts and pages, the
  commit, the schema version, and the time taken; or every problem that stopped it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A site of 10,000 posts of 10 KB each is rebuilt in under 60 seconds on the 2 GHz
  4-core baseline (the large-rebuild target).
- **SC-002**: Looking up one item by identity or slug in an index of 10,000 items takes under
  10 ms on the baseline.
- **SC-003**: For every tested commit and starting state, the rebuilt index is equivalent to a
  fresh build (FR-010): 100 % of the equivalence test's cases pass on every platform.
- **SC-004**: An interrupted rebuild leaves a usable index in 100 % of the tested interruption
  points.
- **SC-005**: Every item read back equals the item ingested, for 100 % of the property-test cases.
- **SC-006**: Every refusal in FR-013 says what to do next, checked by a test for each.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety (the index is derived, replaced atomically, and never half-built) and
  Performance (content is read from an index, not from files, within SC-001 and SC-002).
- **Platforms**: Both. Servers on macOS, Windows, and Linux build and read the index; admin clients
  on every platform, including Android, iOS, and iPadOS, keep their own.
- **Core or extension**: Core primitive: Principle IV requires the content index and the
  `rebuild-index` command.
- **Offline behavior**: Everything in this feature works offline; it reads only the local
  repository.
- **Extensions, agents, and models**: N/A. Extensions will read content through the index later
  (feature 30 and others), never write to it. No model is needed.
- **Quality targets affected**: large rebuild (SC-001); startup and request latency, since later
  features read content from the index (SC-002); index rebuild equivalence (SC-003).

## Assumptions

- The index stores the Markdown body as written; rendering it to HTML is a later feature.
- Full-text search is feature 30; this feature's index must allow it to be added by a schema
  change and a rebuild, but builds no search.
- Incremental updates of a running index arrive with live content updates (feature 39). Until
  then, "the incrementally maintained index" of Principle IV's equivalence test is the index after
  any earlier build; the equivalence test compares rebuilds from different starting states, and
  feature 39 extends it to incremental ingestion.
- Drafts and published items are both indexed; what visitors see is decided by feature 11.
- The content rules, error reports, and limits are those of feature 09; this feature adds none.
- No server runs yet (feature 18), so the only reader during a rebuild is another command; FR-005
  still holds so that later readers need no change.
- The index's location is fixed by the site directory: `<site directory>/index`.
