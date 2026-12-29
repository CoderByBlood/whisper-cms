# `[#ff93af]` Add HTTPS/Auth OTLP, Portable Allocator Tuning, AssemblyScript Assertion/Heap Fixes & 5-Artifact Release/Backup Packaging

| Field | Value |
| --- | --- |
| **ID** | `[#ff93af]` |
| **Slug** | `observability-allocator-sdk-and-release-packaging` |
| **Priority** | **P2 Medium-High** |
| **Timing** | Immediate (Pre-Phase 3 / v0.1 Launch Readiness) |
| **Category** | Operations, SDK & Release Readiness (`adapter-telemetry`, `whisper`, `adapter-toolchain`, `sdk`) |
| **Affected Crates / Files** | `adapter-telemetry`, `whisper`, `adapter-toolchain`, `sdk/assemblyscript` (`crates/adapter-telemetry/src/{endpoint,settings,subscriber}.rs`, `crates/whisper/src/memory.rs`, `crates/adapter-toolchain/src/assemblyscript.rs`, `sdk/assemblyscript/assembly/json.ts`, `docs/guide/{default-theme,live-content,usage}.md`) |
| **Vendor Consensus** | **3-Vendor Consensus** (Neon-Run caught plaintext-only OTLP, `mallopt` 128 KiB TLB contention/musl gap & AS `json.ts` bump-allocator OOM; Claude caught `LevelFilter::WARN` hiding documented live-content logs & missing release/backup packaging; Codex caught AS `--noAssert` & unverified manual WCAG 2.2 AA rows) |
| **Evidence Class** | `READ` (all cited code & docs verified directly), `INFERRED` (glibc/musl allocator behavior & SaaS OTLP operational impact) |
| **Effort** | **M (3–4 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Plaintext-only OTLP rejects `https://` & auth headers, and default `WARN` filter hides documented operator logs
`CollectorEndpoint::parse` unconditionally rejects `https://` OTLP endpoints (`READ`: [crates/adapter-telemetry/src/endpoint.rs](../../crates/adapter-telemetry/src/endpoint.rs), `L85-L89`) even though `reqwest` with `rustls` is already in `Cargo.toml` (`L57`, `READ`):

```rust
// crates/adapter-telemetry/src/endpoint.rs:85-89
        if url.starts_with("https://") {
            return Err(EndpointError::Tls {
                url: url.to_owned(),
            });
        }
```

Meanwhile, `LogFilter::default()` (`crates/adapter-telemetry/src/settings.rs:41-45`, `READ`) sets `LevelFilter::WARN`, hiding the `INFO`-level live-update and serving events that [docs/guide/live-content.md](../../docs/guide/live-content.md) (`L103-L136`) explicitly instructs operators to watch for (`READ`).

### 1.2 Hardcoded `mallopt(M_MMAP_THRESHOLD, 128 KiB)` `unsafe` FFI causes multi-core TLB shootdowns & leaves Alpine/musl untuned
`memory.rs` is one of only two `unsafe_code` exceptions in the workspace (`READ`: [crates/whisper/src/memory.rs](../../crates/whisper/src/memory.rs), `L33-L44`):

```rust
// crates/whisper/src/memory.rs:33-44
pub fn begin() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let _ = unsafe { glibc::mallopt(glibc::OWN_FROM, 128 * 1024) };
}

pub fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let _ = glibc::malloc_trim(0);
}
```

Pinning `M_MMAP_THRESHOLD` to `128 KiB` disables glibc's dynamic threshold scaling, turning every ≥128 KiB buffer (Wasm linear memories, large rendered pages/feeds, Tantivy buffers) into a kernel `mmap` + zero-fault + `munmap` + cross-CPU TLB shootdown under `mmap_lock`, while `malloc_trim(0)` locks every glibc arena (`INFERRED`). On `linux-musl` containers (`Alpine`), `memory.rs` compiles to a no-op, leaving multi-threaded Tokio/Wasm workers on musl's contended default allocator (`INFERRED`).

### 1.3 AssemblyScript `--noAssert` silently strips assertions promised by the SDK, and `json.ts` leaks quadratic strings under `--runtime stub`
`assemblyscript.rs` passes `--noAssert` to both `asc` compilation passes (`READ`: [crates/adapter-toolchain/src/assemblyscript.rs](../../crates/adapter-toolchain/src/assemblyscript.rs), `L292`, `L306-L315`), stripping `assert(...)` traps promised by `sdk/assemblyscript/assembly/entry.ts:292-293` (`READ`). Simultaneously, `--runtime stub` never frees heap memory inside the 16 MiB Wasm limit while `sdk/assemblyscript/assembly/json.ts:220-235` uses quadratic `text += ...` concatenation on every JSON string escape (`READ`).

### 1.4 Unverified manual WCAG 2.2 AA rows & zero installable release / backup packaging
- [docs/guide/default-theme.md](../../docs/guide/default-theme.md) (`L165-L169`, `READ`) lists all five human WCAG 2.2 AA verification checks (keyboard order, screen reader, 400% zoom, high contrast, error recovery) as `"not yet"`, while [docs/features.md](../../docs/features.md) (`L409`, `READ`) already claims `"meets WCAG 2.2 AA"`.
- Nothing in Features 01–81 ships prebuilt signed release binaries, a hardened container image, a `systemd` unit, or a `whisper backup` / tested 5-artifact restore workflow (Git repo + instance config/`trusted_commit` + `ops/` + `secrets/store` + separate protection key) (`READ`).

---

## 2. Real-World Impact

- **Friction at Every Production Touchpoint**: Operators cannot install without compiling 213k LOC of Rust (`RAN`), cannot export telemetry to managed HTTPS OTLP endpoints without a sidecar, cannot see documented live-update log events at default log levels, and risk missing one of the 5 coupled backup artifacts during disaster recovery (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Support `https://` OTLP + secret-backed auth headers, and align operator log levels** (`crates/adapter-telemetry`, `Cargo.toml`):
   - Enable `reqwest-rustls` on `opentelemetry-otlp` in `Cargo.toml`, accept `https://` URLs in `CollectorEndpoint::parse`, and allow an optional OTLP `Authorization` header loaded from `adapter-secrets` / env (never CLI argv).
   - Either default `whisper serve` to `info` for high-level lifecycle milestones (`whisper::live`, `whisper::serve`, `whisper::swap`) while keeping noisy per-request spans at `debug`/`trace`, or elevate actionable refusal/update notices so default output matches `docs/guide/live-content.md`.
2. **Replace `unsafe` glibc `mallopt` FFI with a cross-platform Rust global allocator** (`crates/whisper/src/memory.rs`, `allowlist.toml`):
   - Evaluate `mimalloc` or `tikv-jemallocator` (with bounded decay, e.g. `dirty_decay_ms:1000,muzzy_decay_ms:1000`), giving fast multi-core allocation and automatic OS page reclamation across **glibc Linux, musl Linux, macOS, and Windows** while eliminating `memory.rs` from the `unsafe` allowlist!
3. **Re-enable AssemblyScript assertions and eliminate quadratic `json.ts` allocations** (`crates/adapter-toolchain/src/assemblyscript.rs`, `sdk/assemblyscript/assembly/json.ts`):
   - Remove `"--noAssert"` from both `asc` invocations in `assemblyscript.rs`.
   - Rewrite escaped string decoding in `sdk/assemblyscript/assembly/json.ts` to accumulate byte/code-unit slices into a single pre-sized buffer rather than repeated `text += ...` copies.
   - Complete and record the 5 manual WCAG 2.2 AA accessibility checks in `docs/guide/default-theme.md:165-169` (fixing any discovered focus/zoom/screen-reader issues).
4. **Ship reproducible release artifacts and `whisper backup` / restore verification**:
   - Add a release GitHub Actions workflow producing signed binaries (`linux-x86_64`, `linux-aarch64`, `macos-aarch64`, `windows-x86_64`), a non-root container image, and a reference `systemd` service unit.
   - Add `whisper backup` (exporting a consistent bundle of Git history + `ops/` + `secrets/store` + instance metadata while deliberately excluding the separate protection key and derived `index/`) and document + test a clean-machine restore drill in `docs/guide/usage.md`.

---

## 4. Verification & Contract Tests

1. **HTTPS OTLP endpoint test** (`crates/adapter-telemetry/tests/`): verify `https://collector.example.test:4318` with a local test root CA and `Authorization` header exports traces and metrics over TLS while cleartext non-loopback `http://` remains refused by default.
2. **AssemblyScript assertion trap & large escaped JSON test** (`crates/whisper/tests/it/sdk.rs`): package an AS plugin executing `assert(false, "invariant broken")` and verify it traps with the documented error message rather than returning `200 OK`; parse a 2 MB escaped JSON payload under `--runtime stub` without OOM.
3. **5-artifact backup & clean-host restore integration test**: back up a running site (with `served.toml`, `told.toml`, encrypted secrets, and verified commits), restore into a fresh directory with the protection key, rebuild `index/`, and verify identical served revision and intact notification checkpoints.
