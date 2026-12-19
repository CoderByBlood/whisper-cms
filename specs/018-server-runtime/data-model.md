# Data Model: Server Runtime

## `domain`

| Type | What it holds | Rules |
|------|---------------|-------|
| `ServerSettings` | `listen: SocketAddr`, `environment: Option<EnvironmentName>` | default `127.0.0.1:8080`, none; an IP address and port, not a host name; port 0 lets the system choose |
| `InstanceSettings` (changed) | gains `server: ServerSettings` | |
| `SiteDirectory::media_cache` | `<site directory>/cache/media` | |
| `MediaPath` | the repository path of a file below `media/` | from a `RequestPath` whose first segment is `media`; at least one more; no segment starts with `.` |
| `MediaType` | a type from the fixed table, and whether it can run script | by the extension, in any case; otherwise `application/octet-stream` |
| `HEALTH_ADDRESS` | `/_whisper/health` | |
| `Address::is_servers` | whether the first segment is `_whisper`, compared as keys are | refused in a base address's path and a redirect's source; no item, archive, or listing can have it |
| `StateFingerprint` | SHA-256 | of environment, commit, configuration, policy, and index digest; shown as `sha256:…` |

## `application::index` (changed)

`IndexBuild` gains `digest: Fingerprint`: of every item, term, address, and redirect stored, in the order they
are put, and of the former page bases. `INDEX_SCHEMA_VERSION` is 8.

## `application::serving` (new)

| Type | What it holds |
|------|---------------|
| `Started<I, C>` | the open index, the site configuration, the policy, and `ServedState` |
| `ServedState` | `environment`, `commit`, `fingerprint` |
| `IndexUse` | `Reused` or `Built` |
| `StartWarning` | `RemoteUnavailable(GitError)`, `Refused(BranchUpdate)` |
| `StartError` | `Git(GitError)`, `EnvironmentRequired { defined }`, `Damaged(IntegrityReport)`, `Configuration(Invalid)`, `Policy(Invalid)`, `Index(RebuildError)` |
| `StartStep` | `Repository`, `Integrity`, `Configuration`, `Content`, each with what it found: told to an observer once it is done; and `Warning(StartWarning)`, told at once, so that a later failure does not hide it |
| `ServedSite<I, F, K, M>` | an index, media files, kept rendered items, markup, the site's rules, and metrics |
| `Answer<F>` | `NoTheme`; `Redirect { location, permanent }`; `Media { file: MediaFile, media_type }`; `NotFound`; `Malformed` |
| `AnswerError` | `Index(IndexError)`, `Media(MediaError)`, `Excess(Excess)` |
| `MediaFile` | `blob: BlobId`, `size: u64` |
| `Validity` | `from: Option<Timestamp>`, `until: Option<Timestamp>`; holds a moment when `from <= moment < until` |
| `Kept` | `content: Arc<RenderedContent>`, `validity: Validity` |

**Validity of a result** at `moment`: over the item and each item it links to, `from` is the latest
`VisibleFrom::From(t)` with `t <= moment`, and `until` the earliest with `t > moment`. `Always`, `Never`, and
links to nothing set neither. An item hidden at the moment has no result.

## `adapter-http`

| Type | What it holds |
|------|---------------|
| `Limits` | the values of research R10 |
| `Server` | a bound listener |
| `Stopper` | asks a running server to stop; cloneable |
| `Stopped` | `closed: usize`, the connections ended before they finished |

**States of a server**: serving → finishing → stopped. Finishing starts at the first signal or `Stopper::stop`;
stopped when no connection is left, after 30 s, or at a second signal.

## Files

| Path | Classification | Life |
|------|----------------|------|
| `<site directory>/cache/media/<blob id>` | derived | written on first delivery, emptied at each start |
| `<site directory>/repository.cloning/` | temporary | renamed to `repository` when complete; a leftover is removed by the next clone |
