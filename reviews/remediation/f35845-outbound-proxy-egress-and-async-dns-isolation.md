# `[#f35845]` Enforce Outbound Proxy IP Egress Policies & Replace Blocking `lookup_host` With Cancellable Async DNS

| Field | Value |
| --- | --- |
| **ID** | `[#f35845]` |
| **Slug** | `outbound-proxy-egress-and-async-dns-isolation` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Security & DoS — Outbound Network Service (`adapter-outbound`) |
| **Affected Crates / Files** | `adapter-outbound`, `application`, `sdk` (`crates/adapter-outbound/src/{lib,proxy,connect,lookup}.rs`, `crates/application/src/configuration/outbound.rs`, `docs/guide/extensions.md`) |
| **Vendor Consensus** | **3-Vendor Convergence** (Gemini Neon XHigh Security caught `CONNECT` proxy `permits()` bypass & `WAITING = 24` blocking-pool exhaustion; Grok 4.7 xhigh caught `http://` proxy link-local/metadata dial; Codex Astra xhigh caught webhook `CallRefusal::Room` doc/SDK mismatch) |
| **Evidence Class** | `READ` (all cited source files verified directly), `INFERRED` (proxy SSRF & blocking-pool exhaustion mechanics) |
| **Effort** | **M (2–3 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Outbound HTTP `CONNECT` proxy skips `ServiceGrant::permits()` IP checks, and `http://` proxy resolution accepts link-local/metadata IPs
Direct connections in `adapter-outbound` carefully resolve DNS once, filter IPs through `grant.permits(address)` (`is_public`), and dial the vetted `IpAddr` (`READ`: `crates/adapter-outbound/src/connect.rs`). However, by default (`OutboundSettings::Variables`), `adapter-outbound` inherits `HTTPS_PROXY`/`ALL_PROXY` from the environment and takes an early return that **never calls `grant.permits()`** (`READ`: [crates/adapter-outbound/src/lib.rs](../../crates/adapter-outbound/src/lib.rs), `L180-L188`):

```rust
// crates/adapter-outbound/src/lib.rs:180-188
    // What is in the own network is never asked of the proxy, and only that may be not encrypted.
    let proxy = client.proxy.as_ref().filter(|_| !grant.internal());
    if let Some(way) = proxy.and_then(|proxy| proxy.way(host)) {
        let connector = connector.ok_or(CallFailure::BadCertificate)?;
        let stream = way.open(&client.lookup, connector, host).await;
        // The proxy looked the name up, so nothing is sent before the other side has proved it.
        let stream = encrypt(connector, host.name(), stream).await;
        return exchange(stream, ready, &sent).await;
    }
```

And when dialing the proxy itself, `proxy.rs` passes `|_| true` as the IP filter (`READ`: [crates/adapter-outbound/src/proxy.rs](../../crates/adapter-outbound/src/proxy.rs), `L149-L157`, `L168-L173`):

```rust
// crates/adapter-outbound/src/proxy.rs:149-152
        let address = name.parse().ok();
        let name = address.map_or(HostName::Name(name), HostName::Address);
        let stream = reach(lookup, (name, port), |_| true).await;
```

Failure mechanics (`INFERRED` from `READ`):
1. **Internal TCP port-scan oracle & split-horizon HTTPS SSRF**: If a plugin's granted external domain resolves (via DNS rebinding or split-horizon enterprise DNS) to `127.0.0.1`, RFC 1918 `10.0.0.0/8`, or `169.254.169.254`, an egress proxy without strict IP ACLs opens the TCP tunnel. Closed internal ports return `CallFailure::NoProxy`, whereas open ports complete `CONNECT` and fail TLS with `CallFailure::BadCertificate` — exposing an internal port-reachability oracle to untrusted Wasm plugins. If an internal service holds an enterprise CA cert trusted by `rustls-platform-verifier`, full HTTPS SSRF succeeds despite `internal = false`.
2. **Proxy credential leak to metadata/loopback**: If an `http://` proxy hostname resolves to `169.254.169.254` or `127.0.0.1`, `tunnel()` transmits `Proxy-Authorization` in cleartext (`proxy.rs:168-173`).

### 1.2 Uninterruptible `lookup_host` (`getaddrinfo`) & `block_in_place` exhaust `WAITING = 24` OS threads
`OutboundServices` uses a 1-worker Tokio runtime capped at `WAITING = 24` blocking threads (`READ`: [crates/adapter-outbound/src/lib.rs](../../crates/adapter-outbound/src/lib.rs), `L30-L32`, `L82-L87`, `L161-L166`):

```rust
// crates/adapter-outbound/src/lib.rs:32, 82-87
const WAITING: usize = 24;
...
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .max_blocking_threads(WAITING)
            .thread_name("services")
            .enable_all()
            .build();
```

`SystemLookup` calls `tokio::net::lookup_host` (synchronous libc `getaddrinfo` on the 24-thread blocking pool), and `connect.rs:98-101` wraps every poll of the TLS handshake in `block_in_place` (`READ`). When a plugin sets a 1-second timeout (`domain/src/service/call.rs:314`), `attempt.abort()` (`lib.rs:164`) cancels only the async wrapper — leaving the underlying OS thread pinned inside `getaddrinfo` for 20–75s while immediately freeing the plugin's `under_way`/`waits` quota (`INFERRED`). One plugin calling a blackholed DNS subdomain pins all 24 blocking threads within seconds, starving `lookup_host` for **every other plugin on the server** (`INFERRED`).

### 1.3 Webhook `CallRefusal::Room` documentation vs guest-controlled status mismatch
[docs/guide/extensions.md](../../docs/guide/extensions.md) (`L2711`) tells plugin authors that callers exceeding the 8-global / 2-per-plugin waiting limit *"get 503 with `Retry-After`"* (`READ`). In reality, `CallRefusal::Room` is returned to guest Wasm code (`crates/adapter-sandbox/src/services.rs:126`), which can still return `200 OK` (`crates/whisper/tests/it/services_waiting.rs:35`), silently acknowledging an unprocessed webhook to Stripe/GitHub (`READ` / `INFERRED`).

---

## 2. Real-World Impact

- **Trust-Boundary Evasion in Proxied Containers/Enterprises**: Enterprise and cloud deployments routinely set `HTTPS_PROXY`, silently weakening WhisperCMS's flagship SSRF protection (`INFERRED`).
- **Cross-Plugin Outbound Denial of Service**: One slow/blackholed DNS dependency takes down outbound calls for all healthy plugins (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Enforce IP egress policy on proxied calls and proxy dials** (`crates/adapter-outbound/src/{lib,proxy}.rs`, `crates/application/src/configuration/outbound.rs`):
   - When `grant.internal() == false` and a proxy is used, either perform local async DNS resolution and verify `grant.permits(ip)` before issuing `CONNECT` (when local DNS is reachable), **or** require explicit operator opt-in in instance configuration (e.g., `outbound.proxy_enforces_ip_policy = true` rather than silent `HTTPS_PROXY` env inheritance without IP checks) and collapse `NoProxy` / `BadCertificate` failure codes on proxied calls so plugins gain zero port-state oracle.
   - In `proxy.rs:151`, replace `|_| true` with an explicit filter rejecting unspecified (`0.0.0.0`, `::`), link-local / cloud metadata (`169.254.0.0/16`, `fe80::/10`), and multicast addresses (and rejecting loopback unless explicitly configured by IP literal in instance settings).
2. **Use a cancellable pure-Rust async DNS resolver & bound in-flight OS threads** (`crates/adapter-outbound/src/{lookup,connect,lib}.rs`):
   - Replace `tokio::net::lookup_host` in `SystemLookup` with a pure-Rust async UDP/TCP resolver (`hickory-resolver`, multi-maintainer Bytecode Alliance/Hickory project, zero blocking `getaddrinfo` threads — cancelling the future drops the UDP socket immediately).
   - Confine blocking pool usage strictly to `spawn_blocking` around synchronous OS certificate verification (when needed) rather than `block_in_place` on every TLS stream poll on a 1-worker runtime, and hold the plugin's `under_way` concurrency slot until any spawned task actually exits.
3. **Align `CallRefusal::Room` documentation and add an SDK helper** (`docs/guide/extensions.md`, `crates/sdk`, `sdk/assemblyscript`):
   - Update `docs/guide/extensions.md:2711` to state accurately that `CallRefusal::Room` is returned to the endpoint handler, and add a convenience helper in both SDKs (`reply_overload_on_room_refusal` / `EndpointReply::retry_later(seconds)`) so webhook handlers map capacity refusals to `503` + `Retry-After` by default.

---

## 4. Verification & Contract Tests

1. **Proxied SSRF & port-oracle test** (`crates/adapter-outbound/tests/it/`): configure a local test HTTP `CONNECT` proxy and a granted domain resolving to `127.0.0.1` / `169.254.169.254`; assert the call is refused before opening a tunnel to non-public IPs, and assert closed vs open internal ports do not produce distinguishable plugin error codes.
2. **Proxy metadata-IP rejection test**: configure `http://proxy.invalid:8080` resolving to `169.254.169.254` with `Proxy-Authorization` credentials and assert no TCP connection is attempted.
3. **Blackholed DNS isolation test**: have Plugin A issue 30 timed-out 1-second calls against an unresponsive UDP DNS server while Plugin B calls a healthy local HTTPS service; assert Plugin B succeeds within `< 200 ms` with zero thread-pool starvation.
