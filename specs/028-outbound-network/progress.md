# Progress: 028. Outbound network capability

Branch: `028-outbound-network`

- [x] specify — 2026-12-24: 7 user stories, 33 requirements, 9 success criteria (with the plan: 8, 35, 10)
- [x] clarify — 2026-12-24: 2 questions answered (only endpoints may wait; a granted host is honored, AI models included, which needs an amendment of the constitution)
- [x] spec approved by the user — 2026-12-24, with the amendment of the constitution to 5.0.0
- [x] plan — 2026-12-24: one new crate and two new ports; 8 spec changes proposed, calls and automatic certificates through a proxy added after the user's review; the constitution is amended to 5.0.0
- [x] plan approved by the user — 2026-12-24, with all eight spec changes
- [x] tasks — 2026-12-24: 71 tasks
- [x] analyze — 2026-12-24: no CRITICAL; 2 HIGH fixed (order of the rule for internal hosts; repeats during a pause), 2 MEDIUM, 2 LOW
- [x] implement — 2026-12-24: all 71 tasks; the guide's way from nothing to a call that a service gets was followed in both languages without a network (the call has its key; without the grant nothing arrives and the log names the host), and its commands take 10 s in Rust and 6 s in AssemblyScript; how long a person takes to read and type was not measured
- [x] gates verified — 2026-12-24: on macOS, from a clean coverage state: toolchain, fmt, clippy, tests, doctests, coverage (100 %), mobile, dependency-graph, allowlist, source-rules, deny, audit, and miri; the feature's four timing tests and the million random calls in a release build; and the benchmarks on Linux against `17caa0d`, none slower beyond its allowance. The required CI checks run every merge gate on every platform before merge
