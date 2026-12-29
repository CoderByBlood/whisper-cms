# `[#7d90b9]` Scope Extension Quarantine, Switch `wasmi` to Eager Preparation & Fix Outbound Permit-Order Deadlock

| Field | Value |
| --- | --- |
| **ID** | `[#7d90b9]` |
| **Slug** | `extension-quarantine-isolation-and-wasm-eager-prep` |
| **Priority** | **P0 Critical** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Wasm Sandbox — Availability, CPU Contention & Deadlock Prevention |
| **Affected Crates / Files** | `domain`, `application`, `adapter-sandbox`, `adapter-http`, `whisper` (`crates/domain/src/extension/{health,phase}.rs`, `crates/adapter-sandbox/src/engine.rs`, `crates/application/src/extensions/waits.rs`, `crates/whisper/src/{make,outbound}.rs`, `crates/adapter-http/src/{respond,endpoint}.rs`) |
| **Vendor Consensus** | **3-Vendor Convergence** (Gemini Neon XHigh Runtime + Claude Opus xhigh + Grok/Codex on `wasmi` lazy translation & quarantine mechanics) |
| **Evidence Class** | `READ` (WhisperCMS + `wasmi 2.0.6` source verified), `INFERRED` (multi-thread contention & 1 req/hr outage) |
| **Effort** | **M (2–4 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

### 1.1 Global per-`ExtensionId` quarantine + `Retry-After` oracle enables a 1-request/hour permanent outage
`Health` tracks failures globally per `ExtensionId` across all routes, endpoints, hooks, and visitors (`FAILURES = 5` in `1m`, doubling `1m → 2m → ... → 1h` on a single failed `State::OnTrial` probe) (`READ`: [crates/domain/src/extension/health.rs](../../crates/domain/src/extension/health.rs), `L64-L74`, `L140-L161`):

```rust
// crates/domain/src/extension/health.rs:64-70, 152-160
    pub const FAILURES: usize = 5;
    pub const WINDOW: Duration = Duration::from_mins(1);
    pub const FIRST_WAIT: Duration = Duration::from_mins(1);
    pub const LONGEST_WAIT: Duration = Duration::from_hours(1);
...
                Ending::Fault { .. }
                | Ending::OutOfWork
                | Ending::OutOfTime
                | Ending::BadAnswer { .. } => {
                    let wait = Self::LONGEST_WAIT.min(wait * 2);
                    (rest(wait), Some(QuarantineChange::Extended { wait }))
                }
```

Meanwhile, `respond.rs:664` and `endpoint.rs:413` send the **exact remaining quarantine seconds** in the HTTP `Retry-After` header (`READ`). Furthermore, `RequestBudget::share` divides the phase's total CPU time by the number of subscribed plugin handlers (`READ`: [crates/domain/src/extension/phase.rs](../../crates/domain/src/extension/phase.rs), `L265-L271`):

```rust
// crates/domain/src/extension/phase.rs:265-271
    pub fn share(self, handlers: usize, limits: &InvocationLimits) -> (u64, Duration) {
        let count = u64::try_from(handlers.max(1)).unwrap_or(u64::MAX);
        let divisor = u32::try_from(handlers.max(1)).unwrap_or(u32::MAX);
        let work = (self.work / count).min(limits.work);
        let time = (self.time / divisor).min(limits.time);
        (work, time)
    }
```

Consequences (`INFERRED` from `READ`):
- Any single input-dependent fault, `BadAnswer`, heavy query (`OutOfWork`), or CPU spike (`OutOfTime`) on one public route/endpoint allows **5 unauthenticated requests** to quarantine the entire active theme (degrading the whole site) or an entire plugin (killing its authenticated payment/Git webhooks too).
- Using the exact `Retry-After` countdown, an attacker fires **1 request** at the exact expiry second to claim the sole `OnTrial` slot, failing it and extending the outage to **1 hour** — sustaining a permanent outage at **1 request/hour**.
- Installing additional plugins shrinks every sibling's `time` budget (`self.time / divisor`) while still blaming and quarantining a healthy plugin for `Ending::OutOfTime`.

### 1.2 `wasmi` `CompilationMode::Lazy` + zero translation fuel + 5 separate `WasmSandbox` pools
`adapter-sandbox` configures `wasmi` with `CompilationMode::Lazy` and zero translation/validation fuel (`READ`: [crates/adapter-sandbox/src/engine.rs](../../crates/adapter-sandbox/src/engine.rs), `L183-L196`):

```rust
// crates/adapter-sandbox/src/engine.rs:183-196
    config
        .compilation_mode(CompilationMode::Lazy)
        .consume_fuel(true)
        ...
        .fuel_cost(CustomFuelCosts {
            bytes_copied_per_fuel: 32,
            fuel_per_bytes_translated: 0,
            fuel_per_bytes_validated: 0,
        })
```

And `whisper/src/make.rs:157, 274-283` + `outbound.rs:48` construct **5 independent `WasmSandbox::default()` pools per site instance** (`Themes`, `EventBus`, `endpoints`, `sitemap`, `outbound` — doubling to **10** during blue-green swaps!) (`READ`).
- First-call lazy compilation runs for **0 fuel** before `call_resumable` ever yields `OutOfFuel` to check `Clock` (`READ`).
- In `wasmi 2.0.6` (`code_map/mod.rs:646-650`, `READ`), concurrent threads calling a function currently in `state::COMPILING` execute a tight `core::hint::spin_loop()`, burning 100% OS thread CPU time (`CLOCK_THREAD_CPUTIME_ID` / `QueryThreadCycleTime`) while blocked and triggering false `Ending::OutOfTime` quarantines on cold start (`INFERRED`).
- Note that WhisperCMS's own `specs/021-extension-sandbox-host/research.md:9-17` measured `wasmi` **eager** compilation of 20 × 2 MB modules at just **411 ms** total (`READ`) — negligible at startup or background swap preparation!

### 1.3 Permit-order inversion in outbound-waiting plugin endpoints (`waits.rs:79`)
When an endpoint handler waits on an outbound HTTP service, `Waits::wait` releases `self.place` (endpoint concurrency slot) *outside* and `inside` (sandbox CPU slot) *inside* (`READ`: [crates/application/src/extensions/waits.rs](../../crates/application/src/extensions/waits.rs), `L79`):

```rust
// crates/application/src/extensions/waits.rs:79
            let outcome = self.place.without(until, || inside.without(until, call));
```

`without()` drops a permit, runs the closure, and **re-acquires** the permit on return (`READ`). Thus a resuming handler re-acquires `inside` (the sandbox CPU slot) *first* and then blocks waiting to re-acquire `self.place` (the endpoint slot) — while newly admitted endpoint requests already hold `self.place` and are blocked waiting for `inside` (`WasmSandbox::run` at `engine.rs:116`)! On low-core servers (`1–2` vCPUs), this classic AB/BA lock-order inversion stalls all waiting endpoints until their 3-second deadline expires (`INFERRED`).

---

## 2. Real-World Impact

- **Trivial Theme/Plugin Outage**: 5 public requests + 1 request/hour keep a theme or webhook plugin dead indefinitely (`INFERRED`).
- **False Quarantines & Endpoint Stalls Under Load**: Cold-start `wasmi` spin-loops, 5×–10× unshared sandbox pools, shrunken sibling time shares, and `waits.rs` AB/BA re-acquisition deadlocks cause healthy extensions to fail under normal traffic spikes (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Fix the AB/BA permit re-acquisition order in `Waits::wait`** (`crates/application/src/extensions/waits.rs:79`):
   - Invert the nesting to `inside.without(until, || self.place.without(until, call))`. That way `self.place` (outer) is re-acquired *before* `inside` (inner), matching the exact `self.place` → `inside` acquisition order of fresh requests and making deadlock impossible.
2. **Switch `wasmi` to `CompilationMode::Eager` (or `LazyTranslation` with pre-warmed validation) and share one `Places` concurrency pool** (`crates/adapter-sandbox/src/engine.rs`, `crates/whisper/src/{make,outbound}.rs`):
   - Set `.compilation_mode(CompilationMode::Eager)` in `engine::config()`. Because `WasmSandbox::prepare()` runs once at server startup and on background swap builder threads (never on the live HTTP path), eager compilation completely eliminates request-path compilation stalls, zero-fuel translation bypasses, and `wasmi` `spin_loop()` CPU storms while keeping per-request fuel 100% deterministic.
   - Share a single process-wide `Places` semaphore (sized to `available_parallelism()`, with optional reserved interactive vs background slots) across `Themes`, `EventBus`, `endpoints`, `sitemap`, and `outbound` instead of creating 5–10 independent pools.
3. **Harden `Health` against public quarantine poisoning & sibling blame** (`crates/domain/src/extension/health.rs`, `crates/application/src/extensions/invoke.rs`, `crates/adapter-http/src/{respond,endpoint}.rs`):
   - Track `Health` per `(ExtensionId, HandlerKey)` (separating each public endpoint, theme route handler, and system/event hook) so a bug in one public route never disables authenticated webhooks or unrelated hooks.
   - Do **not** count `Ending::OutOfTime` toward quarantine when the handler was given a reduced sibling time share (`allocated_time < limits.time`), nor when fuel consumption was low (indicating host OS scheduling contention rather than runaway guest code).
   - Require both a minimum sample and failure rate (or higher consecutive-fault threshold for visitor-triggered handlers) before entering quarantine, emit a coarse fixed/jittered `Retry-After: 60` header instead of leaking exact `until - now` timestamps, and require `N` (e.g., 3) trial outcomes or decay `wait` after clean intervals so a single timed probe cannot lock out an extension for an hour.

---

## 4. Verification & Contract Tests

1. **AB/BA `Waits::wait` concurrency test** (`crates/application/tests/it/`): configure `1` sandbox place and `2` endpoint places; run concurrent waiting and non-waiting endpoint calls and verify zero 3-second permit-reacquisition timeouts occur.
2. **Quarantine isolation & `Retry-After` opacity tests** (`crates/domain/tests/` & `crates/whisper/tests/it/`):
   - Trigger 5 faults on public endpoint `/a` of a plugin and verify sibling webhook endpoint `/b` of the same plugin remains `200 OK` and unquarantined.
   - Verify `Retry-After` does not reveal exact sub-minute expiry countdowns.
   - Verify a healthy plugin given a `1/8` shrunken time share due to 7 slow sibling plugins is not quarantined on `OutOfTime`.
3. **Cold-start concurrent Wasm invocation test**: hit a freshly prepared 2 MB Wasm module with 32 simultaneous requests immediately after swap and assert 0 `OutOfTime` endings.
