# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Each item is documented in rustdoc; this file fixes names, behaviour, and errors.

## `application`: ports

```rust
/// The files of `media/` at the served commit.
pub trait MediaFiles: Send + Sync {
    type File: Read + Seek + Send + 'static;
    fn find(&self, path: &MediaPath) -> Result<Option<MediaFile>, MediaError>;
    fn open(&self, file: &MediaFile) -> Result<Self::File, MediaError>;
}

/// Rendered content kept for reuse, within a limit of memory.
pub trait RenderedItems: Send + Sync {
    fn get_or_make<E>(
        &self,
        id: &ContentId,
        moment: Timestamp,
        make: impl FnOnce() -> Result<Kept, E>,
    ) -> Result<(Arc<RenderedContent>, bool), E>;
}
```

- `find`: `None` for a missing path, a folder, a link, or a submodule. Reads no content. A file is found by
  its exact name, or else by the composed form of its name (`domain::media::same_name`).
- `open`: gives exactly the blob's bytes. `MediaError::{Damaged, Unwritable}`.
- `get_or_make`: a kept result is given only for a moment its validity holds; the flag says whether it was
  made now. Simultaneous calls for one item make it once. An error is returned and not kept. A `make` that
  panics leaves the item as it was. What is kept never exceeds the limit.

Each port has a fake and a conformance suite in `testkit` (`fakes::{media_files, rendered_items}`,
`conformance::{media_files, rendered_items}`), and a broken fake for each rule.

## `application`: use cases

| Function | Behaviour | Errors |
|----------|-----------|--------|
| `serving::start(ports, settings, credentials, observer)` | The order of research R4. Contacts a remote only if one is configured. Listens to nothing | `StartError` |
| `ServedSite::answer(path, query, moment)` | `Malformed` and `NotFound` outside the base address before any lookup; a file in `media/`; else `Visitors::resolve` | `AnswerError` |
| `ServedSite::rendered(id, moment)` | The item's rendered content, kept or made; `None` for a hidden item, as for a missing one | `AnswerError` |
| `ServedSite::open(file)` | The file of a `Media` answer | `AnswerError` |
| `configuration::load_site_at(repository, files, commit)` | `site.toml` at a commit | `GitError`, `Invalid` |
| `index::index_commit(content: &CommitContent, …)` | `rebuild_index` without its checks of the working copy | `RebuildError` |

`rebuild_index`, `pull`, and `check_integrity` keep their signatures and behaviour.
`CheckedContent::files` gives each item's file by its own name, which may write an accent as a character of its
own; `rebuild_index` reads bodies by it. `SiteRepositories::clone_from` gains: an interrupted clone leaves nothing at `path`.

**Redirects**: `Redirect::location` is a path below the base address, or a full address elsewhere. The
request's query is added unless the target has one, before a fragment.

## `adapter-http`

```rust
impl Server {
    pub fn bind(listen: SocketAddr) -> Result<Self, BindError>;
    pub fn address(&self) -> SocketAddr;
    pub fn stopper(&self) -> Stopper;
    pub fn on(listener: std::net::TcpListener) -> io::Result<Self>;
    pub fn run<A, C, M>(self, limits: Limits, answers: Arc<A>, clock: C, metrics: M) -> Stopped;
}
```

`A: Answers`, a trait of `application::serving` with `answer` and `open`, which `ServedSite` implements, and a
fake in `testkit` that can also fail, panic, and wait. `run` returns when the server has stopped. It calls `clock`
once for each request. HTTP behaviour: [http.md](http.md).

## `adapter-cache`, `adapter-git`, `adapter-index`

- `MemoryItems::new(limit: usize)` implements `RenderedItems`.
- `CommitMedia::open(repository: &Path, commit, cache: &Path)` implements `MediaFiles`; it empties `cache`.
- `SiteIndex` maps its files into memory (since 2026-12-24, AD-118).

## `xtask`

`request-path.toml` (research R13): `crates`, `roots`, `gateway_modules`, `gateway_crates`; unknown keys and names
that match nothing are findings. Findings: `dependency-graph: request path` and `source-rules: request path`,
naming the way from the request path to the model.
