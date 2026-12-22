# Progress: 026. Plugins and response proposals

Branch: `026-plugin-response-proposals`

- [x] specify — 2026-12-22: `spec.md` written, with two questions for the user (scripts, and how the theme decides)
- [x] clarify — 2026-12-22: 2 questions answered: scripts only from granted addresses (1C), and the theme decides by declared rules (2A)
- [x] spec approved by the user — 2026-12-22: with a documentation note that a plugin is no safe way to withdraw content (FR-031)
- [x] plan — 2026-12-22: plan, research, data model, 6 contracts, and quickstart; 5 spec changes
- [x] plan approved by the user — 2026-12-22: with 5 spec changes, and with caching, content policies, and links as headers
- [x] tasks — 2026-12-22: 58 tasks in 10 phases; contract tests before code, fakes and suites for both new ports
- [x] analyze — 2026-12-22: 8 findings fixed (3 HIGH: script addresses missing from the policy fingerprint, module order, key of kept snippets); no CRITICAL or HIGH left at the second pass
- [x] implement — 2026-12-22: 58 of 58 tasks
- [x] gates verified — 2026-12-22: on macOS, `cargo xtask check --except timing benchmarks` from clean coverage: toolchain, fmt, clippy, tests, doctests, coverage (100 %), mobile, dependency-graph, allowlist, source-rules, deny, audit, and miri passed; `proposals_timing` and `complexity_timing` passed in a release build; the benchmarks passed in a Linux container. The required CI checks run every merge gate on every platform before merge
