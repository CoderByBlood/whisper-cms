# `[#32ca35]` Fail Closed on Proxy `Visitor::Unknown` & Harden Ingress Rate-Limiter, Connection Table & HTTP/2 Rapid-Reset

| Field | Value |
| --- | --- |
| **ID** | `[#32ca35]` |
| **Slug** | `proxy-visitor-fail-closed-and-ingress-hardening` |
| **Priority** | **P0 Critical** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Security & DoS — HTTP Ingress, Reverse Proxies & HTTP/2 |
| **Affected Crates / Files** | `domain`, `adapter-http` (`crates/domain/src/{ingress/visitor,serving_way}.rs`, `crates/adapter-http/src/{ingress,ingress/visitors,ingress/check,budget,server,connection}.rs`) |
| **Vendor Consensus** | **4-Vendor Consensus** (All 4 vendors flagged `Visitor::Unknown` fail-open / proxy hazards; Neon-Run + Claude flagged 10-IP connection lockout, 200k-entry mutex stall & HTTP/2 rapid-reset health bypass) |
| **Evidence Class** | `READ` (all code paths verified directly), `INFERRED` (live traffic exhaustion behavior) |
| **Effort** | **M (3–4 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

WhisperCMS's ingress controller (`Feature 19`) is designed to face the public internet directly or sit behind a reverse proxy (`behind_proxy = true`). Direct code inspection (`READ`) confirmed **five ingress boundary weaknesses**:

### 1.1 `Visitor::Unknown` fails completely open behind a trusted proxy
When a peer IP is in `server.trusted_proxies` (which defaults to loopback `127.0.0.0/8`, `::1`), `TrustedProxies::visitor` parses `X-Forwarded-For` from right to left. If `X-Forwarded-For` is missing (e.g. Nginx without `proxy_set_header`, Caddy/Envoy sending RFC 7239 `Forwarded`, Cloudflare sending `CF-Connecting-IP`) or contains an unparseable token (`unknown`, `_hidden`, or garbage left of a trusted hop), it returns `Visitor::Unknown` → `None` (`READ`: [crates/domain/src/ingress/visitor.rs](../../crates/domain/src/ingress/visitor.rs), `L218-L236`; [crates/adapter-http/src/ingress.rs](../../crates/adapter-http/src/ingress.rs), `L375-L410`):

```rust
// crates/adapter-http/src/ingress.rs:375-384
    fn within_allowance(
        &self,
        limit: Option<RateLimit>,
        visitor: Option<VisitorAddress>,
    ) -> Result<(), Refusal> {
        limit.zip(visitor).map_or(Ok(()), |(limit, visitor)| {
            let admitted = self.allowances.admit(limit, visitor);
            admitted.map_err(Refusal::RateLimited)
        })
    }
```

When `visitor` is `None`:
- `within_allowance` returns `Ok(())` (**rate limiting completely disabled**, explicitly codified in `crates/adapter-http/tests/it/proxies.rs:63`: `a_visitor_whom_a_proxy_does_not_name_is_not_limited`, `READ`).
- Per-visitor answer concurrency (`site.ingress.share` in `respond.rs:457-459`), `visitor_unfinished` (`respond.rs:474-482`), and endpoint body memory caps (`visitor_messages` in `message.rs:117-125`) are all **skipped** (`READ`).
- Trusted proxies already receive `Place::unlimited()` connection slots (`ingress.rs:303-305`, `READ`).
- This deliberate availability fallback (`AD-069`) directly violates **Constitution Principle VII.1–2** (*"Safety → Performance → UX → DX... A design that weakens Safety is rejected regardless of other benefits"*).

### 1.2 Loopback proxy misclassification, Docker/K8s silent rejection & missing `Host` check on `Port::Plain`
- `ServingWay` (`crates/domain/src/serving_way.rs:366-412`, `READ`) classifies `(certificate: None, loopback: Some(listen))` as `SameMachine` even when `behind_proxy = true`, skipping the `BaseAddressInsecure` (`https://`) requirement and rejecting `server.additional_hosts` (`WayProblem::NoEffect`) while `ingress/check.rs:56-63` disables `Host` header validation on `Port::Plain` (`READ`).
- Conversely, in Docker/Kubernetes where `listen = 0.0.0.0:8080` and `behind_proxy = true`, the default `trusted_proxies` trusts **only loopback** (`READ`), silently dropping every ingress proxy and kubelet health-probe connection from pod/VPC subnets as `"not_a_proxy"` (`ingress.rs:299-302`) below default `WARN` log level (`READ`).

### 1.3 Global-Mutex `200,000`-entry `forget()` stalls Tokio async workers
`Allowances::admit` locks a single global `Mutex<Remembered>` synchronously on Tokio worker threads (`READ`: [crates/adapter-http/src/ingress/visitors.rs](../../crates/adapter-http/src/ingress/visitors.rs), `L38-L49`, `L72-L84`):

```rust
// crates/adapter-http/src/ingress/visitors.rs:38-49
    fn forget(&mut self, most: usize, now: u64) {
        self.scratch.extend(self.full_at.drain());
        self.scratch.retain(|(_, full)| *full > now);
        if self.scratch.len() > most {
            let quarter = (most / 4).max(1);
            self.scratch
                .select_nth_unstable_by_key(quarter.saturating_sub(1), |(_, full)| *full);
            self.scratch.drain(..quarter);
        }
        self.full_at.shrink_to(self.scratch.len());
        self.full_at.extend(self.scratch.drain(..));
    }
```

Under an IPv4/IPv6 `/64` flood (and every 60s via `Forgetting`), draining, partitioning, shrinking, and rehashing 150k–200k entries inside one global mutex blocks Tokio I/O workers (`INFERRED`).

### 1.4 10-IP connection-table lockout (`100` vs `1,000`) & uncapped TLS handshakes
`Limits::default()` fixes `connections = 1_000` and `visitor_connections = 100` with no configuration knob, and `shake()` runs up to 1,000 concurrent TLS handshakes with a `15s` timeout that does not select on graceful shutdown (`asked.times(1)`) (`READ`: [crates/adapter-http/src/server.rs](../../crates/adapter-http/src/server.rs), `L109-L114`; [crates/adapter-http/src/connection.rs](../../crates/adapter-http/src/connection.rs), `L65-L68`). Just **10 IPs** opening 100 idle connections each completely exhaust `open` (`1,000`) and halt `accept()` server-wide (`INFERRED`).

### 1.5 HTTP/2 Rapid-Reset protection bypassed by interleaving `/_whisper/health`
`Budget::read` only flags rapid-reset cancellations when `done.cancelled > self.cancelled && done.cancelled > done.finished` (`READ`: [crates/adapter-http/src/budget.rs](../../crates/adapter-http/src/budget.rs), `L112`):

```rust
// crates/adapter-http/src/budget.rs:112-113
        let cancels = done.cancelled > self.cancelled && done.cancelled > done.finished;
        if done.http2 && (done.read > allowed || cancels) {
```

Because `GET /_whisper/health` bypasses rate limits (`ingress.rs:389-391`) and completes immediately, interleaving 1 `/_whisper/health` stream per cancelled expensive stream keeps `done.finished >= done.cancelled` forever while also crediting `+32 KiB` (`FOR_A_REQUEST`) to `allowed` (`INFERRED`).

---

## 2. Real-World Impact

- **Silent Elimination of Rate & Concurrency Controls Behind Common Proxies**: A routine Nginx/Cloudflare/Caddy header oversight exposes the origin with zero per-visitor protection (`INFERRED`).
- **10-IP Connection Lockout on Direct Exposure**: Trivial connection exhaustion at `10 × 100 = 1,000` sockets, and ~65 visitors/sec with 15s keep-alive saturates the fixed 1,000-socket ceiling under legitimate traffic (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Fail closed (bounded bucket) on `Visitor::Unknown` and harden proxy configuration** (`crates/domain/src/ingress/visitor.rs`, `serving_way.rs`, `crates/adapter-http/src/ingress.rs`, `ingress/check.rs`):
   - Replace `None` fallback on `Visitor::Unknown` with a dedicated sentinel/peer bucket (`VisitorAddress::of(peer)` or `VisitorAddress::UNKNOWN_PROXY_BUCKET`) so unattributed proxy traffic shares one visitor allowance rather than becoming unlimited. Update `AD-069` and `proxies.rs` accordingly.
   - Reject startup (or emit an immediate high-visibility startup error) when `behind_proxy = true` is combined with a non-loopback `listen` address and `trusted_proxies` still contains only loopback.
   - Treat `behind_proxy = true` on loopback as `ServingWay::BehindProxy`, enforce `Host` validation and `additional_hosts` redirects on `Port::Plain { proxies: true }`, allow configuring the trusted client-IP header (`x-forwarded-for`, `cf-connecting-ip`, `x-real-ip`), and allow longer upstream keep-alive idle timeouts for trusted proxies (preventing AWS ALB / GCP LB 502 races).
   - Allow `/_whisper/health` on an optional dedicated loopback/internal probe port (or permit `GET /_whisper/health` from private cluster CIDRs without granting proxy trust).
2. **Shard `Allowances` into 64–128 lock stripes** (`crates/adapter-http/src/ingress/visitors.rs`):
   - Partition `200,000` visitor entries across `64` sharded `Mutex<Remembered>` buckets (~3,125 max entries per shard). Eviction inside a single shard takes microseconds without stalling other Tokio workers.
3. **Rebalance connection limits & bound TLS handshakes** (`crates/adapter-http/src/server.rs`, `connection.rs`, `domain/src/configuration`):
   - Raise default `connections` to `4_096` (configurable in `[server]`) and lower default `visitor_connections` from `100` to `24` (requiring 170+ distinct IPs/prefixes instead of 10 to fill defaults).
   - Add a dedicated `handshakes` semaphore (e.g., `256` concurrent TLS handshakes), tighten default `handshake` timeout to `5s–10s`, and `tokio::select!` `shake()` against `asked.times(1)` so stalled handshakes never delay graceful shutdown.
4. **Close the `/_whisper/health` HTTP/2 Rapid-Reset bypass** (`crates/adapter-http/src/budget.rs`, `respond.rs`):
   - Enforce an absolute rolling-window cancellation ceiling (e.g. `> 200` stream resets within `60s` aborts the connection regardless of `done.finished`), and exclude `/_whisper/health` from incrementing `done.finished` for rapid-reset forgiveness.

---

## 4. Verification & Contract Tests

1. **Proxy fail-closed test** in `crates/adapter-http/tests/it/proxies.rs`: verify a trusted proxy omitting `X-Forwarded-For` (or sending `X-Forwarded-For: unknown`) is rate-limited and concurrency-bounded under the fallback proxy bucket instead of bypassing `within_allowance` and `share`.
2. **Loopback `behind_proxy = true` Host & `additional_hosts` test**: verify `Host` header validation and canonical `additional_hosts` redirects work identically behind a loopback proxy and direct TLS.
3. **HTTP/2 Rapid-Reset + `/_whisper/health` interleave test**: interleave 250 `RST_STREAM` cancellations with 250 `GET /_whisper/health` requests on one HTTP/2 connection and assert the connection is aborted as `"abusive"`.
4. **10-IP connection resilience test**: verify 10 distinct IPs opening maximum per-visitor connections cannot exhaust the server's global listener capacity.
