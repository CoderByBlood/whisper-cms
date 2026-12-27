# Library API: Content Index

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Public contracts this feature adds. Each port has a fake and a conformance suite in `testkit`;
the real adapter passes the same suite. Errors are those of data-model.md.

## application::index — ports

```rust
/// The content index of one site: a derived store, rebuilt from Git (Principle IV).
pub trait IndexStore {
    /// Read access to a built index.
    type Index: ContentIndex;
    /// One rebuild in progress.
    type Rebuild: IndexRebuild;

    /// Opens the index for reading. Readers keep the snapshot they opened while a rebuild in
    /// any process runs, and see the new index after reopening once it commits.
    ///
    /// # Errors
    ///
    /// `Missing`, `Stale`, and `Damaged`.
    fn open(&self) -> Result<Self::Index, IndexError>;

    /// Starts replacing the whole index. Until `commit`, the previous index is unchanged and
    /// readable; dropping the rebuild without committing leaves it unchanged. A damaged or
    /// stale index, or none, is replaced as well.
    ///
    /// # Errors
    ///
    /// `InUse` when another rebuild is running, in this process or another;
    /// `Unwritable` when its folder or file cannot be created.
    fn rebuild(&self, types: &ContentTypes) -> Result<Self::Rebuild, IndexError>;
}

/// A rebuild in progress: everything `put` becomes the index at `commit`, and nothing else.
pub trait IndexRebuild {
    /// Adds `item`, replacing an item with the same identity. Order does not matter.
    ///
    /// # Errors
    ///
    /// `Unwritable` and `Damaged`.
    fn put(&mut self, item: &IndexedItem) -> Result<(), IndexError>;

    /// Makes the items put so far, with `build`, the whole index, atomically and durably.
    ///
    /// # Errors
    ///
    /// `Unwritable`; the previous index is then unchanged.
    fn commit(self, build: &IndexBuild) -> Result<(), IndexError>;
}

/// The queries of FR-007 on one snapshot of the index.
pub trait ContentIndex {
    /// The build record: schema version, commit, and counts.
    fn build(&self) -> &IndexBuild;

    /// The item with identity `id`.
    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError>;

    /// The post whose slug is `slug`.
    fn post_by_slug(&self, slug: &Slug) -> Result<Option<IndexedItem>, IndexError>;

    /// The page under `parent` (`None`: a top page) whose slug is `slug`.
    fn page_by_slug(
        &self,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError>;

    /// At most `limit` post identities from position `offset`, newest first: by date descending,
    /// then by identity; posts without a date last, by identity.
    fn posts_newest_first(&self, offset: u64, limit: u64)
        -> Result<Vec<ContentId>, IndexError>;

    /// The identities of the pages whose parent is `parent` (`None`: top pages), by slug.
    fn children(&self, parent: Option<&ContentPath>) -> Result<Vec<ContentId>, IndexError>;
}
```

`Damaged` may come from any query when a record cannot be decoded.

## application::index — functions

| Signature | Behavior |
|-----------|----------|
| `fn ancestors(index: &impl ContentIndex, page: &ContentPath) -> Result<Vec<ContentId>, IndexError>` | The parent, its parent, and so on, nearest first; empty for a top page or an unknown path. |
| `fn snapshot(index: &impl ContentIndex) -> Result<IndexSnapshot, IndexError>` | Research R10. |
| `fn encode_item(item: &IndexedItem) -> Vec<u8>` / `fn decode_item(bytes: &[u8], zone: &TimeZoneName) -> Result<IndexedItem, IndexError>` | Research R8; `decode_item(&encode_item(x)) == Ok(x)` for every valid item; anything else decodes to `Damaged`, never to an invalid item. |
| `fn rebuild_index(repository: &impl SiteRepository, front_matter: &impl FrontMatter, store: &impl IndexStore, metrics: &impl Metrics, zone: &TimeZoneName, policy: Option<&PolicySet>) -> Result<Rebuilt, RebuildError>` | Checks the preconditions of research R4 in order, checks content over `CommitContent` (pass 1), then writes every item in identity order and commits (pass 2). Any error leaves the index unchanged. Span and metrics per research R12. |
| `CommitContent::new(repository: &R, commit: CommitId) -> Self` | `ContentFiles` over a commit's tree (data-model.md). |

## application::repository — port change

```rust
pub trait SiteRepository {
    // … existing methods …

    /// The uncommitted changes of the working copy under `under` (files or folders, repository
    /// paths): changed and missing tracked files, and files that are not tracked, sorted by path.
    /// Names starting with `.` are ignored.
    ///
    /// # Errors
    ///
    /// `GitError::Damaged` when the Git index cannot be read, and `GitError::Io`.
    fn uncommitted(&self, under: &[RepositoryPath]) -> Result<Vec<UncommittedChange>, GitError>;

    /// The commit an unfinished working-copy update was writing, if one was interrupted. Reads
    /// only the record of the update.
    ///
    /// # Errors
    ///
    /// `GitError::NoRepository` when the clone is gone.
    fn unfinished_update(&self) -> Result<Option<CommitId>, GitError>;
}
```

`FakeRepository` and the repository conformance suite (`check_uncommitted`) gain these methods.
`unfinished_update` was added during implementation, with the user's approval on 2026-12-17:
`verify` was the only method that reported an unfinished update, and it reads the whole
history (research R4, R5).

## adapter-index

| Item | Contract |
|------|----------|
| `SiteIndex::new(folder: PathBuf) -> SiteIndex` | No I/O. Implements `IndexStore`; passes `testkit::conformance::index_store`. |

## testkit

| Item | Contract |
|------|----------|
| `fakes::FakeIndexStore` | In memory; same semantics, including `InUse` for a second concurrent rebuild and a rebuild dropped before `commit`. Can be told to fail `put` after N items. |
| `conformance::index_store::check<S: IndexStore>(fresh: impl Fn() -> S, items: &[IndexedItem], zone: &TimeZoneName) -> Result<(), String>` | Through the port, with empty stores from `fresh`: `Missing` before the first build, round trip with every query's order, atomic replace while a reader keeps its snapshot, abort on drop, `InUse` for a second rebuild, a later `put` replacing an earlier one, and order independence (equal snapshots). A failed `put` is tested per implementation, since the port cannot cause one. |
| `content::sample_indexed_items() -> Vec<IndexedItem>` | The sample items of feature 09 with bodies, plus dated and undated posts and a page tree three levels deep. |
