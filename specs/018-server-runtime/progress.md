# Progress: 018. Server runtime

Branch: `018-server-runtime`

- [x] specify — 2026-12-19: one open question
- [x] clarify — 2026-12-19: 1 question answered (no theme: a short page only, 503)
- [x] spec approved by the user — 2026-12-19
- [x] plan — 2026-12-19: research by trial server; six spec wording changes proposed
- [x] plan approved by the user — 2026-12-19: with the six spec wording changes, applied to spec.md;
  the later change to it, 8 MiB of index memory instead of 16, also approved 2026-12-19
- [x] tasks — 2026-12-19: 49 tasks
- [x] analyze — 2026-12-19: 0 critical, 1 high (the order in which `ServedSite` gets its ports), 4 smaller; all fixed, and none left on the second run
- [x] implement — 2026-12-19: all 49 tasks; the index keeps 8 MiB in memory instead of 16, for SC-005 on Linux
- [x] gates verified — 2026-12-19: toolchain, fmt, clippy, tests, doctests, coverage (100 %), timing, mobile,
  dependency-graph, allowlist, source-rules, deny, and audit on macOS and in a Linux container, where the
  benchmarks passed too; clippy for Windows; diagrams. Miri does not apply (no `unsafe`). The required CI checks
  enforce the gates on every platform before merge
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); research R6 and R12 and the documents that describe the index updated.
