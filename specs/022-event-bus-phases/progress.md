# Progress: 022. Event bus and request phases

Branch: `022-event-bus-phases`

- [x] specify — 2026-12-20: two questions left for clarify
- [x] clarify — 2026-12-20: 2 questions answered (events dispatched live; request-time events need the capability `observe-requests`)
- [x] spec approved by the user — 2026-12-20; renewed with the changes for WordPress parity (the event *sent*, the parity section, the visitor's address left out on purpose), and feature 81 added
- [x] plan — 2026-12-20: no new dependency or crate; host interface 0.3.0; one spec change proposed (SC-004)
- [x] plan approved by the user — 2026-12-20: with the header list and the change to SC-004
- [x] tasks — 2026-12-20: 32 tasks, contract tests before each implementation
- [x] analyze — 2026-12-20: no CRITICAL; 2 HIGH fixed (calls out of phase carried to the log and metrics; metrics by outcome, as FR-020 says), 3 MEDIUM fixed (nothing passes between requests; *stopping* bounded and skipped in quarantine; the order of grants for T014); second pass clean
- [x] implement — 2026-12-20: 32 tasks done; departures from the plan recorded in data-model.md and contracts/ (the JSON encoder in domain, `Event` constructors, `RequestPhases` with `observes` and `closing`, `Invoked` for outcomes, the metric `out_of_phase`, SC-004 in-process, the SC-005 test in testkit)
- [x] gates verified — 2026-12-20: on macOS from a clean coverage state, `cargo xtask check --except timing benchmarks`: toolchain, fmt, clippy, tests, doctests, coverage (100 %), mobile, dependency-graph, allowlist, source-rules, deny, audit passed (deny and audit after the network came back); miri not applicable. Timing tests `events_timing` and `extension_timing` passed by name in a release build. The required CI checks run every merge gate on every platform before merge.

## Changed later

- 2026-12-27, with feature 38, by the user: limits in time are limits in *processor time*, so that no plugin is stopped or put in
  quarantine because the computer was busy with other things. By the clock, a delay is a warning, and only after 1 second is a
  call stopped, which is nobody's failure. Changed FR-014, FR-016, SC-003; new FR-014a, FR-014b.
