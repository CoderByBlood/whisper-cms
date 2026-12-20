# Progress: 020. Extension packages and manifests

Branch: `020-extension-packages`

- [x] specify — 2026-12-20
- [x] clarify — 2026-12-20: 2 questions answered (trust in publishers, signing)
- [x] spec approved by the user — 2026-12-20: including the five choices listed at the review (folders only, installed means loaded, reserved manifest parts, no dependencies between extensions, size limits)
- [x] plan — 2026-12-20: every row of the Constitution Check holds; seven changes to the spec's wording
- [x] plan approved by the user — 2026-12-20: including the seven spec changes, two of them after the question about memory ceilings; then the error of `installed_at`, found by the analysis
- [x] tasks — 2026-12-20: 41 tasks
- [x] analyze — 2026-12-20: 8 findings, 3 of them high (field citations, `installed_at` without an error), all fixed; none left on the second pass
- [x] implement — 2026-12-20: 41 tasks; departures from the contracts are recorded in `contracts/` and `data-model.md`
- [x] gates verified — 2026-12-20: toolchain, fmt, clippy (also for Windows), tests, doctests, coverage 100 %, timing, mobile, dependency-graph, allowlist, source-rules, deny, and audit on macOS and Linux; benchmarks on Linux; miri not applicable. The required CI checks enforce them on every platform before merge
