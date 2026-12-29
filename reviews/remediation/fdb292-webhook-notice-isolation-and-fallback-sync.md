# `[#fdb292]` Isolate `/_whisper/notice` From Unauthenticated Starvation & Add Fallback Remote Polling

| Field | Value |
| --- | --- |
| **ID** | `[#fdb292]` |
| **Slug** | `webhook-notice-isolation-and-fallback-sync` |
| **Priority** | **P0 Critical** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | DoS / Live Content Updates & HTTP/2 Budget |
| **Affected Crates / Files** | `adapter-http`, `application`, `whisper` (`crates/adapter-http/src/{notice,server}.rs`, `crates/application/src/live/follow.rs`, `crates/whisper/src/fetch.rs`) |
| **Vendor Consensus** | **2-Vendor Consensus** (Gemini Neon XHigh Runtime, Claude Opus xhigh) |
| **Evidence Class** | `READ` (exact code verified), `INFERRED` (live webhook starvation under 4 slow requests) |
| **Effort** | **S (1–2 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

Live remote Git updates rely exclusively on `POST /_whisper/notice` webhooks because `Remote::follow` initializes `Following::new` with no periodic remote polling timer (`READ`: [crates/whisper/src/fetch.rs](../../crates/whisper/src/fetch.rs), `L95-L106`; [crates/application/src/live/follow.rs](../../crates/application/src/live/follow.rs), `L64-L72`).

However, `/_whisper/notice` allows only `notices = 4` concurrent in-flight requests globally across the entire server, with a `30s` body read timeout, no per-visitor concurrency cap, and a `25 MiB` pre-authentication HTTP/2 read budget credit (`READ`: [crates/adapter-http/src/notice.rs](../../crates/adapter-http/src/notice.rs), `L115-L127`; [crates/adapter-http/src/server.rs](../../crates/adapter-http/src/server.rs), `L124`, `L127-L128`):

```rust
// crates/adapter-http/src/notice.rs:118-126
        let pending = self.notices.key.begin(&named(headers), moment);
        let pending = pending.map_err(NotTaken::Unproven)?;
        let _place = self.places.try_acquire().map_err(|_| NotTaken::Busy)?;
        if let Some(asking) = asking {
            asking.reads(self.bytes as usize);
        }
        let read = timeout(self.time, digest(body, self.bytes as usize, pending)).await;
        let pending = read.unwrap_or(Err(NotTaken::TooSlow))?;
        pending.end().map_err(NotTaken::Unproven)
```

```rust
// crates/adapter-http/src/server.rs:124, 127-128
            message_time: Duration::from_secs(30),
...
            notice_bytes: 25 * 1024 * 1024,
            notices: 4,
```

Three defects combine here (`INFERRED` from `READ`):

1. **4 slow requests permanently halt remote publishing**: For HMAC webhook formats (`Form::Github`, `Form::Forgejo`, `Form::Shopify`), `ProofKey::begin` can only check header *syntax* (e.g., `X-Hub-Signature-256: sha256=<64 hex digits>`), not the cryptographic MAC, which requires the full body at `pending.end()` (`READ`: `crates/domain/src/proof/check.rs:193-214`). An unauthenticated attacker sending **4 concurrent `POST /_whisper/notice` requests** with a dummy 64-zero hex header and a stalled chunked body (8 requests/minute — 0.6% of the default 1,200/min visitor rate limit) holds all 4 `places` continuously. Every real GitHub/Forgejo push webhook fails immediately with `503 Service Unavailable` (`NotTaken::Busy`) (`INFERRED`).
2. **Zero self-healing after missed or starved webhooks**: Because `Remote::follow` never polls the configured Git remote on a fallback interval (and even transient GitHub webhook downtime or an LB routing a webhook to only 1 of N read-only replicas drops notices), missed webhooks leave the server permanently stale until manual operator intervention (`READ`).
3. **Pre-MAC HTTP/2 read-budget inflation**: Calling `asking.reads(self.bytes as usize)` *before* verifying the HMAC immediately grants an unauthenticated HTTP/2 client `25 MiB` (scaled by `Budget`) of connection read credit per fake notice header, defeating `idle_bytes = 256 KiB` (`READ`).

---

## 2. Real-World Impact

- **Trivial Remote Publishing Denial of Service**: At 8 requests/minute from a single IP, an attacker can freeze live content updates, urgent corrections, and remote policy revocations indefinitely while `/_whisper/health` continues returning `200 healthy` (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Cap concurrent notice slots per visitor and expand cheap streaming slots** (`crates/adapter-http/src/notice.rs`, `server.rs`):
   - Pass `visitor: Option<VisitorAddress>` into `Receiving::take` and enforce **at most 1–2 concurrent in-flight `/_whisper/notice` requests per `VisitorAddress`**.
   - Because `digest()` streams chunks directly into a constant-size SHA-256 HMAC state without buffering the `25 MiB` payload in memory (`READ`: `notice.rs:131-145`), safely raise global `Limits::notices` from `4` to `32` and tighten notice body timeout / minimum throughput (e.g., `10s` or `16 KiB/s` minimum progress).
   - Repeated `NotTaken::Unproven` or `NotTaken::TooSlow` outcomes from a `VisitorAddress` should consume steeper rate-limit tokens (or trigger a brief per-IP notice cooldown).
2. **Credit HTTP/2 read budget incrementally, not `25 MiB` upfront** (`crates/adapter-http/src/notice.rs`):
   - Remove `asking.reads(self.bytes as usize)` prior to authentication. Instead, allow bounded incremental frame credits (e.g., `64 KiB` at a time while actively streaming within rate limits) or credit the full read size only after `pending.end()` proves the MAC.
3. **Add configurable fallback remote head polling** (`crates/domain/src/configuration`, `crates/application/src/live/follow.rs`, `crates/whisper/src/fetch.rs`):
   - Add an optional `live.remote_poll_interval` setting (defaulting, when a remote `source` is configured, to a low-overhead `ls-remote` / `Ask::Heads` check every `5m`–`15m` with jitter, or configurable `off` for strictly air-gapped/push-only setups).
   - This guarantees self-healing after dropped webhooks, CDN/firewall hiccups, or read-only multi-replica deployments without noticeable remote load.

---

## 4. Verification & Contract Tests

1. **Single-IP starvation regression test** in `crates/adapter-http/tests/it/`: open 4 stalled `POST /_whisper/notice` requests with syntactically valid dummy `X-Hub-Signature-256` headers from IP A; verify IP A's 2nd/3rd concurrent attempt is rejected per-visitor while a valid signed webhook from GitHub IP B succeeds immediately with `202 Accepted`.
2. **HTTP/2 pre-auth budget test**: verify sending syntactically valid but invalid-MAC `/_whisper/notice` headers on an HTTP/2 connection does not grant `25 MiB` of unauthenticated connection read allowance.
3. **Fallback remote sync test**: simulate a dropped webhook while a remote Git repo advances and verify `Remote::follow` detects the new commit via `Ask::Heads` on the configured fallback poll interval.
