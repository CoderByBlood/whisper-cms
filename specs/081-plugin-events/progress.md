# Progress: 081. Plugin events

Branch: `081-plugin-events`

- [x] specify — 2026-12-22: `spec.md` written, with two questions for the user (who may receive, and whether subscribers may propose)
- [x] clarify — 2026-12-22: 2 questions answered: receiving during a request needs `observe-requests` (1A), and subscribers may propose (2A)
- [x] spec approved by the user — 2026-12-22
- [x] plan — 2026-12-22: every row of the Constitution Check answered; 3 changes to the spec proposed
- [x] plan approved by the user — 2026-12-22, with the 3 changes to the spec, which are applied
- [x] tasks — 2026-12-22: 47 tasks; every requirement and success criterion has one
- [x] analyze — 2026-12-22: nothing CRITICAL or HIGH; 3 small mismatches between documents fixed (crate of the random test, the notice for a package alone, the meaning of `unheard`)
- [x] implement — 2026-12-22: all 47 tasks done
- [x] gates verified — 2026-12-22: passed locally on macOS from a clean coverage state: toolchain, fmt, clippy, tests, coverage (100 %), doctests, mobile, dependency-graph, allowlist, source-rules, deny, audit, miri; the timing tests `plugin_events_timing` and `random_emissions_timing` in release; the Linux benchmarks against `76383d4`, none slower. The required CI checks run every merge gate on every platform before merge
