# `[#4ee6cb]` Harden Blue-Green Swap Lifecycle, Cooperative Builder Cancellation, Side-Effect Staging & Graceful Thread Shutdown

| Field | Value |
| --- | --- |
| **ID** | `[#4ee6cb]` |
| **Slug** | `swap-lifecycle-cancellation-and-graceful-shutdown` |
| **Priority** | **P1 High** |
| **Timing** | Immediate (Pre-Phase 3) |
| **Category** | Reliability — Blue-Green Swaps & Process Lifecycle (`whisper`, `application`) |
| **Affected Crates / Files** | `whisper`, `application` (`crates/whisper/src/{follow,swap,instances,serve,tell,fetch,certificate,main}.rs`, `crates/application/src/live/{swaps,look}.rs`, `crates/application/src/serving/sample.rs`, `crates/application/src/extensions/outbound.rs`) |
| **Vendor Consensus** | **4-Vendor Consensus** (Codex caught config-revert 0ms spin loop, pre-readiness side effects, `tell.rs` checkpoint loss & `sample.rs` readiness weakness; Neon-Run + Claude + Codex + Grok caught non-cancellable timed-out swap thread; Neon-Run + Claude caught unsupervised `follow` panic, dropped retirement queues & detached shutdown threads) |
| **Evidence Class** | `READ` (all lifecycle paths verified directly), `INFERRED` (runtime spin loop, restart lock race & dropped webhook/outbound effects) |
| **Effort** | **L (4–5 days)** |

Back to [Master Index](../README.md) · [Architecture & Implementation Evaluation](../01-architecture-and-implementation-eval.md)

---

## 1. Problem & Verbatim Evidence

WhisperCMS's in-process blue-green swap engine (`Feature 40`) and live follower (`Feature 39`) have **seven tightly related lifecycle bugs** verified across `crates/whisper/src/` and `crates/application/src/`:

### 1.1 Reverting a failed configuration swap triggers a 0ms infinite CPU spin loop
When a configuration swap fails (e.g., new hostname lacks a certificate), `swaps` schedules a retry `Instant` (`swaps.next()`). If the admin reverts `site.toml` back to the active configuration before the retry fires, `look.rs:326-345` sees `changed_configuration == empty` and applies the revert as `News::Content` — **never calling `swaps.succeeded()`** (`READ`: [crates/whisper/src/follow.rs](../../crates/whisper/src/follow.rs), `L93-L115`; `crates/application/src/live/swaps.rs:145-181`):

```rust
// crates/whisper/src/follow.rs:94-96, 102, 110-111
            let again = follower.swaps.next();
            let at = again.map_or(at, |again| again.min(at));
            let wait = at.saturating_duration_since(Instant::now());
            ...
            let again = again.is_some_and(|again| again <= Instant::now());
            ...
                    if again {
                        follower.looks.again();
                    }
```

Once `again` passes into the past, `wait` is permanently `Duration::ZERO`: the `follow` thread spins at 100% of a CPU core forever, invalidating cached heads on every iteration and permanently skipping `Turn::Tidy` index compaction (`INFERRED`).

### 1.2 Timed-out swap builder thread is never cancelled, blocking emergency hotfixes
When `Maker::make` exceeds `at_most`, `Maker::hear` stops waiting while the detached worker thread keeps running (`READ`: [crates/whisper/src/swap.rs](../../crates/whisper/src/swap.rs), `L77-L96`; `crates/whisper/src/follow.rs:274-277`). As long as `self.maker.is_busy()` is `true`, **every subsequent configuration swap — including an emergency hotfix — is refused** (`READ`), and `Manned::give_up()` (`instances.rs:82-85`) never calls `events.stopping()` (`READ`).

### 1.3 Candidate instances fire external side effects *before* readiness, and retired instances drop queued outbound calls
- `Manned::new` immediately starts `Calling` and dispatches `events.started(...)` (which permits `HostCall::ServiceCall`) **before** `write_sitemap()` and `shows()` readiness checks run (`READ`: `crates/whisper/src/instances.rs:52-53`, `swap.rs:340-359`). A failed candidate mutates external systems before being discarded (`INFERRED`).
- Conversely, when a swap succeeds, retiring the old instance immediately executes `Calling::stop`, dropping queued/ended outbound plugin calls instead of draining them within the 10-minute retirement window (`READ`: `crates/whisper/src/instances.rs:234`, `crates/application/src/extensions/outbound.rs:633-635`).

### 1.4 Swap readiness (`sample.rs`) can test an empty 404 listing and accept rendered 5xx error pages
`sample.rs:95-96` picks the first `ContentKind` listing without checking whether that kind has visible items (testing a 404 listing), and `sample.rs:181` (`Ok(_) => Ok(())`) accepts *any* valid `ThemeStatus` (`200..=203 | 400..=599` in `domain/src/theme/answer.rs:132`), approving a broken theme swap that renders `500`/`503` on every page (`READ` / `INFERRED`).

### 1.5 Failed `Teller` comparisons still advance `told.toml`, permanently skipping `content.changed`
If `Teller` fails to build the temporary comparison index (e.g., transient `ENOSPC`), `tell.rs:87-102, 129-170` logs a warning and **writes the new commit to `ops/told.toml` anyway**, violating `specs/039-live-content-updates/spec.md:255` (*"MUST NOT be lost if a server ends in between"*) (`READ`).

### 1.6 Unsupervised `follow` thread panics silently halt live updates, and 4 detached threads outlive `serve.lock` on shutdown
- `follow.rs:88` runs on an unsupervised `thread::spawn`; an unexpected panic leaves `/_whisper/health` returning `200 healthy` while live updates are dead forever (`READ`).
- On `SIGTERM`/`SIGINT`, `serve.rs:49-57, 406-408` and `main.rs:104-109` unbind TCP ports, run `instances.stop()`, and **`drop(alone)` (`serve.lock`) before `telemetry.shutdown(1.5s)`** while 4 detached threads (`follow`, `Remote::follow`, `Teller`, `Keeper`) have no stop signal or `JoinHandle::join()` — racing directly against a `systemd`/K8s replacement process over `ops/`, `secrets/`, `.git/`, and `index/` (`READ` / `INFERRED`).

---

## 2. Real-World Impact

- **100% CPU Spin on Routine Config Revert, Stuck Hotfixes, Silent Dead Updates & Restart File Corruption**: Every one of these affects single-server production operation under realistic config edits and restarts (`INFERRED`).

---

## 3. Concrete Remediation Plan

1. **Key `Swaps` retry state to the specific failing `CommitId`** (`crates/application/src/live/swaps.rs`, `crates/whisper/src/follow.rs`):
   - Store `target_commit: CommitId` inside `Swaps::last`. Clear `self.last = None` automatically whenever the branch head moves to a different commit (including a content-only revert to the active config!), and clear/re-arm `next` when consumed so an expired `Instant` can never spin at `0ms`.
2. **Thread a cooperative cancellation token into `Order::make` and join/supervise background threads** (`crates/whisper/src/{swap,follow,fetch,tell,certificate,serve,main}.rs`):
   - Pass `cancel: Arc<AtomicBool>` into `Order::make` (checked between integrity, extension prepare, index update/rebuild, and sitemap steps) so a timed-out swap exits promptly and unblocks hotfixes.
   - Wrap `follow` and `Remote::follow` in `catch_unwind` (recording a fatal health/diagnostic flag or restarting cleanly on panic, matching `Maker`).
   - Create one shared `Shutdown` coordinator (`Arc<(Mutex<bool>, Condvar)>`), signal all 4 background threads (`follow`, `Remote::follow`, `Teller`, `Keeper`) on server stop, join their `JoinHandle`s within a bounded shutdown budget, drain retiring instances, flush telemetry, and **drop `alone` (`serve.lock`) last**.
3. **Separate candidate preparation/readiness from external activation & drain retiring outbound queues** (`crates/whisper/src/{swap,instances}.rs`):
   - Split `Manned` into `PreparedInstance` (runs `write_sitemap()` and `shows()` readiness checks with no background `Calling` worker and no `events.started`) and `Manned::activate()` (fires `events.started` and starts `Calling` **only after** readiness passes and `instances.exchange()` commits to cutover!).
   - During retirement in `Instances`, let `Calling` drain already-accepted queued outbound calls within a bounded drain deadline (e.g., `30s`) before invoking `Calling::stop`.
4. **Tighten `sample.rs` readiness & preserve `told.toml` on transient `Teller` errors** (`crates/application/src/serving/sample.rs`, `crates/whisper/src/tell.rs`):
   - In `sample.rs`, choose a populated listing via visibility resolution and reject `5xx` responses (and unexpected `4xx` responses on routes that resolved to visible content).
   - In `tell.rs`, advance `ops/told.toml` only when diffing succeeds (or when the prior commit object is genuinely unreachable in Git), retrying transient I/O errors with backoff.

---

## 4. Verification & Contract Tests

1. **Failed config swap → revert spin-loop regression test** (`crates/whisper/tests/it/serve.rs`): push an unobtainable hostname change (scheduling a retry), push a revert to the original `site.toml`, advance past the retry deadline, and assert `follow` sleeps idle rather than spinning `look()`.
2. **Pre-readiness side-effect isolation & retirement queue drain test**: install a plugin that makes an outbound service call on `system.started` and queues an outbound call before swap; assert a **failed** swap emits **zero** `system.started` outbound requests, and a **successful** swap finishes delivering the retiring instance's already-queued call.
3. **500-rendering theme swap rejection test**: swap to a theme returning HTTP `503` on `/` and assert readiness rejects the swap and keeps the previous theme live.
4. **Graceful shutdown lock-ordering test**: assert all 4 background worker threads have exited before `serve.lock` can be acquired by a second process.
