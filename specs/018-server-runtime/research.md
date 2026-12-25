# Research: Server Runtime

Measured on 2026-12-19 on an Apple-silicon Mac with release builds and a trial server on the real
index and Git adapters. Trial sites: 1,000 posts of 10 KB with 300 signed commits, and 10,000 posts.

## R1. The web stack: `hyper` on `tokio`, HTTP/1.1 only, no framework

**Decision**: a new crate `adapter-http` uses `hyper` 1.13 (`http1`, `server`), `hyper-util` 0.1.22
(`tokio`), and `tokio` 1.54. (`http-body-util` was planned too, and proved not to be needed.) It builds the runtime itself, so
no other crate sees an async type. Each request is decided on the runtime's blocking threads (at most
64), since the index and Git are read with blocking calls.

**Rationale**: all three are already in the lock file through `gix` and OTLP; only `tokio-macros` and
`signal-hook-registry` join it. The server has one handler for every address, as the site's index does
the routing, so a router would be unused. In the trial:

| Check | Result |
|-------|--------|
| 50 visitors, 20,000 requests, 10,000 posts | p95 3.0 ms, longest 8.8 ms (SC-002: 50 ms) |
| The same, rendering the item at each request | p95 3.6 ms |
| A panic while answering | that request gets 500; the connection goes on |
| A head over the limit, or malformed | 431 or 400 by `hyper`, then closed |
| A head sent too slowly, or an idle connection | closed when the time is over |
| A body sent with GET | not read; connection closed after the answer |
| Stop with a request in progress | it is finished; new connections refused; idle ones closed |
| Stop while a head is half received | the request is still answered, then closed |

HTTP/2 is left out: proxies speak HTTP/1.1 to what is behind them, and it is more to defend.

**Alternatives**: `axum` (routing and extractors that nothing here uses; later features can still add it
inside the adapter); `actix-web` (its own runtime); a blocking server (a thread per slow visitor).

## R2. Answering is a use case without HTTP

**Decision**: `application::serving::ServedSite::answer(path, query, moment)` gives an `Answer`:
`NoTheme`, `Redirect`, `Media`, `NotFound`, or `Malformed`. `adapter-http` turns it into status, headers,
and body, and handles what is only HTTP: methods, health, conditions, ranges, limits, and stopping. It
takes the use case and the clock as generic closures, so its tests need no site.

**Rationale**: the rules of visibility and redirects stay testable without a network, and agree with
`whisper address resolve` because both call `Visitors::resolve` (SC-004).

## R3. The server answers from a commit, not from the working copy

**Decision**: configuration, policy, content, and media are read from the Git objects of the served commit,
the head of the environment's branch after verification. `rebuild_index` is split: its checks of the
working copy stay with the command, and `index_commit` indexes a given commit. `load_site_at` reads
`site.toml` at a commit, as `load_policy_at` does for the policy.

**Rationale**: a pull or an edit while the server runs cannot change an answer (FR-008), and any
environment can be served from one clone, whichever branch is checked out.

## R4. Startup

**Decision**: one use case, `serving::start`, over the ports, in this order, and nothing listens before it
succeeds:

1. Settings, then open the repository, or clone it.
2. Read the environments and choose one, as `whisper pull` does.
3. With a configured remote, `pull`. If it cannot be reached or refuses the credentials: a warning.
4. Without a successful pull, `verify_environments`.
5. `check_integrity`; any problem ends startup.
6. The configuration and policy at the served commit.
7. Open the index; if it is missing, stale, damaged, or of another commit or configuration, `index_commit`.
8. The fingerprint (R5). Then the binary empties the media folder (R7) and listens.

The commit decides the configuration, so an index of the same commit needs no new check of the content.

**Time**: integrity 0.25 s and everything else under 0.02 s for 1,000 posts and 300 commits (SC-001: 1 s).
Integrity reads the whole history, so it grows with it (TD-34).

**A signal during startup** ends the process as the platform does by default. The index is replaced in one
transaction and branches move in one, and an interrupted working copy is finished by the next pull. Only a
clone can be left half-made, so `clone_from` now clones into a neighbouring folder and renames it when it is
complete; the next start removes a leftover. This also covers a power failure, which a signal handler would
not.

## R5. The fingerprint of the state

**Decision**: the rebuild computes a SHA-256 digest of everything it stores, in order, and keeps it in the
build record. The state's fingerprint is the digest of the environment, commit, configuration
fingerprint, policy fingerprint, and index digest. The index's schema version becomes 8, so an older index
is rebuilt once.

**Rationale**: a digest of the inputs only would be equal even if two platforms indexed differently. SC-008
is tested by one constant: a fixed site whose expected fingerprint is written in a test that every platform
runs.

## R6. Keeping rendered content: in memory

**Feature 30 decided on 2026-12-24** that `tantivy` is the engine of the whole index, also for lookups (AD-118), and that the
index stores the final HTML, which needs no write when an item appears (AD-123). What is kept in memory is in front of it.

**Decision**: a port `RenderedItems` in `application`, implemented by a new crate `adapter-cache`, at most
32 MiB, least recently used first out. An entry holds the result and the *interval* in which it is valid:
from the latest change of visibility of the item or a linked item at or before the moment, until the
earliest after it. It is used for a moment inside the interval and made again otherwise, also when the clock
goes backwards. Requests for one item wait for the one that makes it. Results over an eighth of the limit
are given but not kept. (Since feature 25 the limit is 4 MiB: specs/025-theme-runtime research R20.)

**Memory or the index** (asked while planning feature 16): memory. Rendering a 10 KB post takes
about 0.2 ms, so a kept result saves little that a disk read would not cost again; results in the
index would need a write for each visibility change, though the index is replaced whole and only read while
serving; and FR-022 rules out the disk. A search engine such as `tantivy` finds documents by their words;
feature 30 decides about it for search.

**Why our own code**: `moka` and `quick_cache` expire entries by their own clock, not by the request's
moment. What is needed is about 100 lines of the standard library. The constitution allows no shared mutable
state in `application` (XV.3), hence a port and an adapter.

## R7. Media

**Decision**: a port `MediaFiles`, implemented in `adapter-git` for one commit. `find` gives the blob's id and
size without reading it; `open` gives a file to read from. The first `open` of a blob writes it to
`<site directory>/cache/media/<blob id>` (to a temporary name, then renamed), one blob at a time; later ones
read that file in pieces of 64 KiB. The folder is emptied at each start.

**Rationale**: Git stores files compressed and often as differences, so a blob cannot be read in pieces: 50
visitors of a 100 MB video would need 5 GB. The working copy cannot be used instead, as it can change. The
Git library's repository handle cannot be shared between threads, so the adapter keeps its thread-safe form.

- **Validator**: the blob's id, as a strong `ETag`; `Cache-Control: no-cache`, so browsers ask each time and get
  304.
- **Ranges**: one range per request, with `If-Range`; several ranges get the whole file, as the standard allows.
  Parsing a range and `If-None-Match` is our own code: the `headers` crate needs `mime` and `sha1` versions
  that have had no release for years.
- **Types**: our own table of about 50 extensions in `domain`; anything else is `application/octet-stream`.
  `mime_guess` has had no release in 24 months, and which types a site's host delivers is a safety decision.
- **Script**: every answer has `X-Content-Type-Options: nosniff`. HTML, XHTML, SVG, and XML also get
  `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox`. Other
  types cannot run script, and this policy would break the viewers of browsers for PDF and video.

## R8. Reserved addresses

**Finding**: a declared redirect may start at `/_whisper/health`, and so may the base address's path. An item's
address, an archive's, or a listing's cannot: no slug, base, or author's name starts with `_`. (While planning, we
took an author's name for one that can; a test during implementation showed otherwise, and now keeps it so.)

**Decision**: a redirect's source or the base address's path whose first segment is `_whisper` is a problem that
`whisper validate` reports. For an item, the name that would lead there is already refused. The health address is
also answered before anything is looked up.

## R9. Redirects and other headers

- 301 for good, 302 for now. `Location` is a path on the site, so the same server works under another host
  name and on a developer's machine; a redirect elsewhere is written in full.
- 301 has `Cache-Control: max-age=3600`: browsers otherwise keep it for ever, though a site may change it.
  302, 404, and 400 have `no-cache`; 503 and health `no-store`.
- A path outside the base address is 404; one that is malformed is 400. `whisper address resolve` calls both
  not found.

## R10. Limits

| Limit | Value |
|-------|-------|
| Head of a request | 16 KiB |
| Body of a request | not read |
| Time to receive a head, and for an idle connection | 15 s |
| Time without progress while sending an answer | 30 s |
| Connections | 1,000; more wait to be accepted |
| Finishing when stopping | 30 s |

When the system has no more file handles, accepting pauses for 100 ms, with a warning. Limits for each
visitor need the visitor's address behind a proxy and are feature 19's (TD-35).

## R11. Stopping

**Decision**: Ctrl+C on every platform; `SIGTERM` on macOS and Linux; Ctrl+Break, closing the console, and system
shutdown on Windows. The listener closes, so new connections are refused, which proxies answer by trying
another server. Open connections finish; a health request on one gets 503. A second signal, or 30 s, ends the
rest, and their number is reported. Status 0. Windows itself allows about 5 s after the console is closed.

## R12. Memory

**No longer holds.** Since 2026-12-24 the index has no memory of its own with a fixed size: its files are mapped, and the
system keeps of them what is used and what it has room for (AD-118). The 50 MB of SC-005 stay.

The index's database keeps up to 1 GiB in memory by default, and the trial grew to 202 MB with 10,000
posts. With 8 MiB it stayed at 25 MB and with 32 MiB at 58 MB, at the same speed; a rebuild of 10,000 posts with
16 MiB took the same 26.5 s with half the memory. **Decision**: 8 MiB, for
every command. The plan first chose 16 MiB, but the finished server was then idle with 51 MB on Linux, over the
50 MB of SC-005; with 8 MiB it has 36 MB, and neither the benchmarks nor the timing tests are slower.
(Since feature 25 it is 4 MiB: specs/025-theme-runtime research R20.)

## R13. No model in the request path

**Decision**: two rules in existing guardrails, configured in `crates/xtask/request-path.toml`:

- `dependency-graph`: no request-path crate (`domain`, `application`, `adapter-http`, `adapter-cache`,
  `adapter-index`, `adapter-git`, `adapter-markup`) may reach a crate of the new banned category
  `model-client`, or `adapter-models`.
- `source-rules`: the modules that `application::serving` uses, directly or through others, must not include
  `application::models`, the reserved place of the model gateway's port; nor may `adapter-http` name it.

Fixtures show that each breach fails. `adapter-models` and `application::models` do not exist until
feature 68; the names are the constitution's and are fixed now.

FR-026: the acceptance tests use local repositories. On Linux, one also reads the server's open sockets from
`/proc` and finds only its own address.

## R14. Observability

Span `whisper.http.request`, an `info` event `request answered`, the counter `whisper.http.requests` (`method`,
`outcome`), the histogram `whisper.http.request.duration` (`outcome`), and the counter `whisper.content.renders`
(`outcome`: `made`, `reused`, and since 2026-12-24 `stored`, AD-123). `method` is `get`, `head`, or `other`; `outcome` is
`health`, `no_theme`, `redirect`, `media`, `not_modified`, `partial`, `bad_range`, `not_found`, `malformed`,
`bad_method`, `failed`, or `unreadable`, for a head that `hyper` refuses before there is a request: it is counted and
logged, with no span. No path is recorded, following the rule for addresses in
`docs/contributing/observability.md`. An internal error gets a reference, a random part for the process and a number, which
the visitor sees and the `error` event holds. Startup runs in `whisper.server.start`, a child span for each
step.

## R15. Verification

| Criterion | Where |
|-----------|-------|
| SC-001, SC-002, SC-005 | timing tests of `whisper serve` (Linux in CI); memory from `ps` |
| SC-003, SC-009 | `whisper` acceptance tests, one for each failure, with a check that nothing listens |
| SC-004 | generated sites: `ServedSite` against `resolve_address`, and one site over HTTP |
| SC-006 | 100 stops under load, in the timing module |
| SC-007 | conformance suite of `RenderedItems` and `ServedSite` tests with simultaneous callers |
| SC-008 | the expected fingerprint of a fixed site, on every platform |

Ctrl+C is sent through a pseudo-terminal (`portable-pty`, already a dev-dependency), so it is tested on
Windows too. Two benchmarks join: `answer` (resolving and answering) and `reuse` (kept rendered content). The
digest of R5 makes `rebuild` do more work; if that is over 5 %, it is entered in
`benchmark-explanations.toml`.

**Measured** on 2026-12-19, in a release build on an Apple M-series machine (the timing tests print them):

| Criterion | Bound | Measured |
|-----------|-------|----------|
| SC-001: start, 1,000 posts and 300 commits | 1 s | 0.09 s |
| SC-002: 95 % of 10,000 answers, 10,000 posts, 50 visitors | 50 ms | 1.7 ms |
| SC-005: idle, after 1,000 visits | 50 MB | 36 MB resident on Linux; no processor time |
| SC-006: answers cut off in 100 stops under load | 0 | 0 |

The index's cache is the largest part of the memory (R12). Until themes
ask for rendered content, the up to 32 MB that may be kept of it are not in this number; feature 25 has to
measure again with them. (It did, and lowered both limits: specs/025-theme-runtime research R20.)

**Found while implementing**: a content file whose name writes an accent as a character of its own could be
checked but not indexed, on every platform, as its body was read by the item's composed path. SC-008's fixed
site found it; the indexer now reads the file by its own name, and media are found the same way.
