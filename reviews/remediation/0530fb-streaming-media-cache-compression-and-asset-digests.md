# `[#0530fb]` Stream Cold Media Blobs With Bounded Cache, Add HTTP Compression & Immutable Asset/Media Digests, and Bound Hierarchical Feeds

| Field | Value |
| --- | --- |
| **ID** | `[#0530fb]` |
| **Slug** | `streaming-media-cache-compression-and-asset-digests` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Performance & Resource Bounds — Media, HTTP Delivery & Feeds (`adapter-git`, `adapter-http`, `application`, `domain`) |
| **Affected Crates / Files** | `adapter-git`, `adapter-http`, `application`, `domain` (`crates/adapter-git/src/{files,tree}.rs`, `crates/adapter-http/src/{media,respond}.rs`, `crates/application/src/{visibility,serving/answer}.rs`, `crates/domain/src/theme/asset.rs`) |
| **Vendor Consensus** | **3-Vendor Consensus** (Neon-Run, Claude, and Codex all flagged whole-blob RAM materialization under global mutex & missing compression/`no-cache` media; Codex also caught theme `?v=` asset race & hierarchical feed `u64::MAX` body retention) |
| **Evidence Class** | `READ` (all cited code verified directly), `INFERRED` (OOM on cold video range request & cross-swap CSS/JS mismatch) |
| **Effort** | **M (3–4 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md) · [Market Analysis](../03-market-analysis.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Cold media requests (even 1-byte `Range`) load entire Git blobs (`u64::MAX`) into RAM under a single global mutex while holding page-making permits
On a `media_cache/` miss — including on every fresh container boot because `CommitFiles` clears `media_cache/` at start (`files.rs:47`) — `CommitFiles::open` acquires **one global mutex** (`self.writing`) and calls `tree::read_blob(..., u64::MAX)` (`READ`: [crates/adapter-git/src/files.rs](../../crates/adapter-git/src/files.rs), `L124-L136`, `L157-L169`):

```rust
// crates/adapter-git/src/files.rs:124-136
    fn write(&self, wanted: &MediaFile) -> Result<PathBuf, MediaError> {
        let path = self.cache.join(wanted.blob.to_string());
        let unfinished = path.with_extension("new");
        tree::read_blob(&self.repository.to_thread_local(), &wanted.blob, u64::MAX)
            .map_err(|error| unreadable(&error))
            .and_then(|bytes| {
                fs::create_dir_all(&self.cache)
                    .and_then(|()| fs::write(&unfinished, bytes))
                    .and_then(|()| fs::rename(&unfinished, &path))
                    .map_err(unwritable(&path))
            })
            .map(|()| path)
    }
```

At the same time, `respond.rs:465, 512` holds a `site.making` page-rendering permit while `CommitFiles::open` blocks (`READ`). Consequences (`INFERRED` from `READ`):
- A visitor playing a 300 MB video (`Range: bytes=0-65535`) spikes server heap by 300+ MB (blowing past the `< 50 MB` footprint target and OOM-killing small VPS/containers).
- Concurrent uncached media requests queue behind `self.writing` while holding `site.making` permits, **stalling HTML page rendering across the entire site**.
- `media_cache/` has **no byte size quota or LRU eviction**, duplicating up to 100% of Git media uncompressed on disk.

### 1.2 Zero HTTP compression, `no-cache` media revalidation, and mutable theme `?v=` asset bytes across swaps
- `adapter-http` applies **zero `zstd` / `br` / `gzip` compression** to HTML, CSS, JS, JSON, XML feeds, or sitemaps (`READ`), transferring 4×–8× more bytes over the wire than Ghost, Caddy, Nginx, or CDNs (`INFERRED`).
- `adapter-http/src/media.rs:44` (`let kept = if lasting { LASTING } else { NO_CACHE };`) sends `Cache-Control: no-cache` on all content media, forcing revalidation on every repeat visit (`READ`).
- Theme assets append `?v={version}` (`domain/src/theme/asset.rs:129`), yet `serving/answer.rs:345-347` looks up the asset strictly in `self.themes.active` (`READ`). If a browser loads HTML just before a blue-green swap and fetches `style.css?v=<old>` milliseconds after the swap, the new instance serves the **new** asset bytes (with `no-cache` if `v != new_version`) or `404`s if renamed — breaking style/script coherence during zero-downtime swaps (`INFERRED`).

### 1.3 Hierarchical feeds load every dated article body (`u64::MAX`) into RAM before truncating
`application/src/visibility.rs:544-560` calls `self.held(&page, kind, 0, u64::MAX)` and loads full `Item` structs (including complete Markdown `body: String`) for **every** hierarchical item before sorting by date and truncating to `limit` (`READ`). On a 10,000-page documentation collection, one feed request allocates ~100 MB of unused Markdown strings (`ASSUMED` 10 KB average body).

---

## 2. Real-World Impact

- **Undercuts Both `< 50 MB` Memory Stability and the "Fastest CMS" Claim**: Large cold media OOMs small servers and stalls HTML pages, while uncompressed HTML/CSS/JS and `no-cache` media make real-world page loads visibly slower than standard hosts (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Stream cold media extraction with per-blob singleflight, configurable local media size cap & LRU disk quota** (`crates/adapter-git/src/files.rs`, `crates/adapter-http/src/respond.rs`, `crates/domain/src/configuration`):
   - Release `site.making` (use a separate `media_io` semaphore) before opening/extracting media files so slow disk/blob I/O can never stall HTML page rendering.
   - Replace the single global `self.writing` mutex with a per-`ObjectId` singleflight map so a large file extraction never blocks unrelated thumbnails/CSS.
   - Stream Git blob bytes in fixed `64 KiB` chunks directly from `gix` pack/loose object streams to `unfinished` on disk (and add an operator-configurable `media.max_local_file_bytes`, e.g., default `100 MiB`, pushing oversized video archives to external media providers).
   - Enforce a configurable `media_cache` byte budget with simple LRU eviction (and retain intact `media_cache/` files across restarts since filenames are already content-addressed Git blob hashes!).
2. **Add content-encoding compression & content-addressed asset/media caching** (`crates/adapter-http`, `crates/application/src/serving/answer.rs`):
   - Pre-compress static theme assets at theme load time and add streaming/buffered `gzip` + `zstd` (or `brotli`) compression on compressible text responses (`text/html`, `text/css`, `application/javascript`, `application/atom+xml`, `application/rss+xml`, `application/xml`, `image/svg+xml`) when `Accept-Encoding` requests it (never compressing responses reflecting cross-origin secrets; WhisperCMS pages carry no session cookies or CSRF tokens).
   - Derive `?v=<short-blob-digest>` on media URLs and theme assets, and retain retiring instances' asset maps during the 10-minute blue-green drain window so `?v=<old-digest>` always resolves to the exact matching bytes with `Cache-Control: public, max-age=31536000, immutable`.
3. **Top-K metadata selection for hierarchical feeds** (`crates/application/src/visibility.rs`, `crates/adapter-index`):
   - Select the top `limit` `(ContentDate, ContentId)` pairs from lightweight indexed metadata (`BinaryHeap` of size `limit`) and call `self.item(&id)` **only** for the `limit` winning feed entries.

---

## 4. Verification & Contract Tests

1. **Cold Range media streaming & non-blocking HTML test** (`crates/whisper/tests/it/`): request `Range: bytes=0-1023` on a large uncached media blob while concurrently requesting HTML pages; assert HTML latency remains unaffected, peak allocation stays bounded, and concurrent distinct media files extract in parallel.
2. **HTTP compression & immutable `?v=` swap coherence test**: verify `Accept-Encoding: gzip` returns compressed `Content-Encoding: gzip` HTML/CSS/feeds with matching `Vary: Accept-Encoding`, and verify requesting `?v=<old>` immediately after a blue-green theme swap returns the old stylesheet bytes rather than mismatched new bytes.
3. **Large hierarchical feed memory test**: build a 2,000-page hierarchical collection with 32 KB bodies, request the top-20 feed, and assert `Index::item` is loaded only 20 times.
