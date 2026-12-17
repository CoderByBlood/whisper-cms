# Progress: 003. Observability and typed errors

Branch: `003-observability-errors`

- [x] specify — 2026-12-17: spec.md written; quality checklist passes except one clarification (metrics export, FR-008)
- [x] clarify — 2026-12-17: 1 question answered: operators read metrics by push to a collector they configure, off by default
- [x] spec approved by the user — 2026-12-17 (metrics answer revisited and kept: push to a collector)
- [x] plan — 2026-12-17: plan.md, research.md (R1–R12), data-model.md, contracts/ (library-api, whisper-cli, xtask-rules), quickstart.md; Constitution Check all Yes or N/A; two spec wording amendments proposed
- [x] plan approved by the user — 2026-12-17, with the two spec wording amendments (FR-015, https edge case)
- [x] tasks — 2026-12-17: 42 tasks (T001–T042) by story US1–US6; contract tests before each implementation; `Metrics` port has a testkit fake and conformance suite
- [x] analyze — 2026-12-17: fixed 1 HIGH (no public way to build `OtelMetrics` on a test provider:
  added `OtelMetrics::new`, test via the SDK in-memory exporter) and 3 MEDIUM/LOW (multi-line JSON
  edge case untested; memory bounds undocumented; FR/SC references missing in tasks); re-run found
  no CRITICAL or HIGH
- [ ] implement
- [ ] gates verified

## Notes

- 2026-12-17, implementation: T001–T041 done; T042 (CI on GitHub) waits for the user's approval
  to push. Found while building: `testkit`'s capture layer needs one `&dyn fmt::Debug` (tracing's
  `Visit::record_debug`), allowlisted and recorded in plan.md; `contracts/library-api.md` and
  data-model.md updated to the API as built; quickstart §4 wording corrected (the exporter's own
  warnings appear alongside ours, never one per record); typo in FR-015 fixed.
- 2026-12-17, quickstart on macOS (T041):
  - §1 `cargo xtask check`: 12 passed, Miri not applicable (no `unsafe`); coverage 100 %.
  - §2 statuses: unavailable 69, input 65, configuration 78, internal 1, pass 0; three-line
    reports with `caused by:` lines.
  - §3 default shows warn and error; `--log debug` adds debug and info with span context;
    `--log error` beats `WHISPER_LOG=trace`; JSON lines carry `timestamp`, `level`, `fields`,
    `target`, `spans`; `--log loud` exits 2 naming the levels; `self-test-secret` never appears.
  - §4 with a stand-in OTLP/HTTP receiver on localhost:4318 (a local Python script, not the
    OpenTelemetry Collector): `/v1/metrics` carried `whisper.command.duration`, `/v1/traces`
    carried both self-test spans, both with `service.instance.id`, secrets only as `[redacted]`.
    Receiver stopped: exit 0, 1,523 ms against 8 ms without export. A remote `http://` endpoint
    exits 2 naming `--otlp-allow-insecure-remote`.
  - §5 the demo function gave exactly `untyped-error` and `direct-print` at
    `crates/application/src/lib.rs:10`; reverted.
  - §6 `cargo test -p testkit --test telemetry`: 5 passed.

