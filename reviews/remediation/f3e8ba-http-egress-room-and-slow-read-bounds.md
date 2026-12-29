# `[#f3e8ba]` Bound HTTP Response `Room`, HTTP/2 Stream Windows & Slow-Read Drains

| Field | Value |
| --- | --- |
| **ID** | `[#f3e8ba]` |
| **Slug** | `http-egress-room-and-slow-read-bounds` |
| **Priority** | **P0 Critical** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | DoS / HTTP Server Memory & Liveness |
| **Affected Crates / Files** | `adapter-http` (`crates/adapter-http/src/{respond,page,connection,server,stream}.rs`) |
| **Vendor Consensus** | **3-Vendor Consensus** (Gemini Neon XHigh Runtime, Claude Opus xhigh, Codex Astra xhigh) |
| **Evidence Class** | `READ` (WhisperCMS + `hyper 1.13` / `h2 0.4` mechanics verified), `INFERRED` (live stall outcome) |
| **Effort** | **M (2–3 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

All rendered pages, feeds, sitemaps, built-in error pages, and plugin endpoint responses share one global 64 MiB byte semaphore (`site.room`, `page_bytes = 64 * 1024 * 1024`) (`READ`: [crates/adapter-http/src/server.rs](../../crates/adapter-http/src/server.rs), `L122`; [crates/adapter-http/src/respond.rs](../../crates/adapter-http/src/respond.rs), `L392-L400`; [crates/adapter-http/src/page.rs](../../crates/adapter-http/src/page.rs), `L154-L161`):

```rust
// crates/adapter-http/src/respond.rs:392-400
    if let (
        Outcome::Page | Outcome::BuiltIn | Outcome::Endpoint | Outcome::Sitemap,
        Content::Ready(bytes),
    ) = (outcome, answer.body_mut())
    {
        *bytes = site.room.take(std::mem::take(bytes)).await;
    }
    drop(preparing);
```

```rust
// crates/adapter-http/src/page.rs:154-161
    pub(crate) async fn take(&self, bytes: Bytes) -> Bytes {
        if bytes.is_empty() {
            return bytes;
        }
        let size = u32::try_from(bytes.len().min(self.all)).unwrap_or(u32::MAX);
        let room = Arc::clone(&self.bytes).acquire_many_owned(size).await.ok();
        Bytes::from_owner(Held { bytes, _room: room })
    }
```

Meanwhile, TCP write progress resets its stall timer whenever *any* non-zero byte write succeeds (`READ`: [crates/adapter-http/src/connection.rs](../../crates/adapter-http/src/connection.rs), `L231-L239`):

```rust
// crates/adapter-http/src/connection.rs:231-239
        let written = Pin::new(&mut self.stream).poll_write(context, bytes);
        if let Poll::Ready(written) = written {
            self.stalled = None;
            match &written {
                Ok(bytes) => self.budget.sent(*bytes),
                Err(_) => self.budget.failed(),
            }
            return Poll::Ready(written);
        }
```

Three coupled design flaws turn `site.room` into a single-client site-wide freeze and unbounded memory leak (`INFERRED` from `READ`):

1. **HTTP/2 1-byte stream window detaches per-visitor limits from `Held { _room }`**:
   - Per-visitor concurrency limits (`visitor_unfinished = 200`, `visitor_answers`) live inside `AnswerBody`, whereas the global `OwnedSemaphorePermit` (`_room`) is wrapped inside `Bytes::from_owner(Held { bytes, _room })` (`READ`).
   - When an HTTP/2 client sets its stream flow-control window to `1` byte (unlike `0`, which `https_timing.rs` tested), `hyper` pulls the first chunk (up to 64 KiB) into `h2`'s send buffer and drops `AnswerBody` for responses ≤ 64 KiB — immediately freeing the visitor's `visitor_unfinished` slot while `h2` retains `Bytes` (and therefore the entire `_room` permit!) indefinitely (`INFERRED`). Within ~11 connections and ~20 seconds of allowed requests, one IP exhausts all 64 MiB of `site.room` (`INFERRED`).
2. **HTTP/1.1 1-byte drip bypasses `stalled = 30s`**:
   - Over HTTP/1.1, a single IP within default limits (`visitor_connections = 100`, `600` burst, feeds up to `4 MiB`, pages up to `8 MiB`, endpoints up to `1 MiB`) reads 1 byte every 25 seconds. `Progressing::poll_write` clears `self.stalled = None` on every 1-byte write, holding all 64 MiB of `site.room` permits indefinitely with no minimum throughput or response deadline (`INFERRED`).
3. **Unbounded pre-semaphore buffer accumulation & FIFO head-of-line blocking**:
   - Every subsequent legitimate visitor renders its full `Bytes` buffer into heap RAM *first* (note feeds and search already dropped `site.making` at `respond.rs:512`!) and then awaits `site.room.take(...).await` **with no timeout** (`READ`). Because `tokio::sync::Semaphore` is strictly FIFO, one large waiting response blocks all tiny HTML pages behind it while completed `Bytes` buffers pile up in RAM outside `page_bytes` (`INFERRED`).

---

## 2. Real-World Impact

- **Complete Site Freeze from One Client**: Any direct-HTTPS deployment (and any unbuffered HTTP/2 or streaming proxy deployment) can be completely halted for all HTML, feed, sitemap, and endpoint responses by a single client within allowed rate limits (`INFERRED`).
- **OOM Despite `page_bytes = 64 MiB`**: Waiting futures hold fully materialized response `Bytes` before entering `Room::take`, defeating the memory ceiling (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Cap `Room` bytes per `VisitorAddress` and enforce a bounded acquisition timeout** (`crates/adapter-http/src/page.rs`, `respond.rs`, `server.rs`):
   - Add `visitor_page_bytes` (e.g., `8 * 1024 * 1024`, 1/8th of global `page_bytes`) tracked per `VisitorAddress` inside `Room` so no single visitor can monopolize the global 64 MiB pool.
   - Wrap `site.room.take(...)` in a short bounded timeout (e.g., `limits.room_wait = Duration::from_secs(2)`). On timeout or per-visitor byte exhaustion, drop the rendered `Bytes` immediately and return a tiny static `503 Service Unavailable` response (which does not enter `Room`).
   - Keep `preparing` / `site.making` (or a dedicated feed/search render concurrency semaphore) held until `site.room.take` resolves so rendering cannot outrun egress admission uncontrollably.
2. **Tie per-visitor `unfinished` and `unread` tracking to `Held` chunk lifetime, and release `Room` permits per 64 KiB chunk** (`crates/adapter-http/src/page.rs`, `stream.rs`):
   - Split large `Bytes` into `64 KiB` pieces (`Bytes::from_owner` per chunk holding only that chunk's `OwnedSemaphorePermit` slice) so `Room` permits are returned progressively as chunks flush rather than pinning up to 8 MiB until the final byte leaves `h2`.
   - Attach the visitor's `Unfinished` token and an `unread` progress tracker to the owned `Bytes` chunk wrapper (`Held`) rather than solely to `AnswerBody`, so HTTP/2 buffered frames inside `h2` remain subject to `visitor_unfinished` and `limits.unread` even after `hyper` finishes polling `AnswerBody`.
3. **Enforce a minimum write rate / rolling window in `Progressing`** (`crates/adapter-http/src/connection.rs`):
   - Instead of resetting `self.stalled = None` on a 1-byte write, require at least `MIN_WRITE_BYTES` (e.g., `4_096` bytes) per `limits.stalled` window whenever pending write data remains (or enforce a bounded total drain deadline per response), terminating trickle-read sockets cleanly with `io::ErrorKind::TimedOut`.

---

## 4. Verification & Contract Tests

1. **HTTP/2 1-byte stream-window test** in [crates/whisper/tests/it/https_timing.rs](../../crates/whisper/tests/it/https_timing.rs): extend the existing `0`-window and `80 KiB + 1`-window tests with an explicit `initial_window_size = 1` test opening multiple streams from Visitor A, proving that:
   - Visitor A hits its per-visitor byte/unfinished cap and is aborted after `limits.unread`, and
   - Visitor B concurrently fetches HTML pages with `200 OK` and sub-second latency throughout.
2. **HTTP/1.1 trickle-read test**: open connections draining 1 byte every `stalled / 2` on a multi-megabyte feed/page and verify the slow connections time out while concurrent normal visitors continue receiving `200 OK`.
3. **Saturation backpressure test**: fill `Room` to capacity and assert excess requests fail fast with `503` within `room_wait` and release their rendered memory immediately rather than hanging indefinitely.
