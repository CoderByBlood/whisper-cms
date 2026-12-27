# Progress: 021. Extension sandbox host

Branch: `021-extension-sandbox-host`

- [x] specify — 2026-12-20: two questions left for clarify
- [x] clarify — 2026-12-20: 2 questions answered (required and optional requests; quarantine after repeated failures, with retries)
- [x] spec approved by the user — 2026-12-20
- [x] plan — 2026-12-20: Wasmi as the engine; seven spec changes proposed
- [x] plan approved by the user — 2026-12-20: with Wasmi as the engine and the seven spec changes
- [x] tasks — 2026-12-20: 32 tasks, contract tests before each implementation
- [x] analyze — 2026-12-20: no CRITICAL; 1 HIGH fixed (order of T010 to T012), 3 MEDIUM and LOW fixed (a test that depended on speed, endings of the trial, the edge case of a server that ends); second pass clean; the shutdown wording approved by the user
- [x] implement — 2026-12-20: 32 tasks; departures from the contracts are recorded in `contracts/`, `data-model.md`, and `research.md`
- [x] gates verified — 2026-12-20: toolchain, fmt, clippy (also for Windows), tests, doctests, coverage 100 %, timing, mobile, dependency-graph, allowlist, source-rules, deny, and audit on macOS and Linux; benchmarks on Linux; miri not applicable. The required CI checks enforce them on every platform before merge

## Changed later

- 2026-12-27, with feature 38, by the user: limits in time are limits in *processor time*, so that no plugin is stopped or put in
  quarantine because the computer was busy with other things. By the clock, a delay is a warning, and only after 1 second is a
  call stopped, which is nobody's failure. Changed FR-007, FR-023, FR-026, SC-003; new FR-007a.
