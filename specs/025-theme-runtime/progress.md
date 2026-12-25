# Progress: 025. Theme runtime

Branch: `025-theme-runtime`

- [x] specify — 2026-12-21: 6 user stories, 33 requirements
- [x] clarify — 2026-12-21: 3 questions answered (`GET` and `HEAD` only; `POST` comes with feature 61; no cookies, light and dark modes in the browser; built-in pages when a theme gives no answer)
- [x] spec approved by the user — 2026-12-21, again after the built-in pages (FR-031 to FR-033, SC-011) and the statuses of handlers were added
- [x] plan — 2026-12-21: research R1–R18, 7 contracts; every row of the Constitution Check answered; revised the same day for the built-in pages (R19)
- [x] plan approved by the user — 2026-12-21, with the built-in pages (R19, AD-096); on the same day also `serde_json` as a dependency of `domain`, found missing in implementation; on 2026-12-22 also the lower memory limits, 4 MiB of rendered content instead of 32 and 4 MiB of the index instead of 8, after CI measured the idle server (R20)
- [x] tasks — 2026-12-21: 77 tasks in 9 phases, contract tests before each implementation
- [x] analyze — 2026-12-21: no CRITICAL; 1 HIGH fixed (FR-020 and FR-021 against the theme's own addresses); 5 MEDIUM and LOW gaps in the tasks closed; 44 of 44 requirements and success criteria have tasks
- [x] implement — 2026-12-21: 77 of 77 tasks; quickstart followed in both languages, the switch of modes in a browser and a failing theme included; for SC-007 a script took an author's documented commands from nothing to a shown site in under 10 seconds, without the first downloads and without the time that a person reads and writes
- [x] gates verified — 2026-12-21, locally on macOS from a clean coverage state: toolchain, fmt, clippy, tests, coverage (100 % of regions), doctests, mobile, dependency-graph, allowlist, source-rules, deny, audit, miri; the 5 `theme_timing` tests in release; diagrams. The required CI checks run every merge gate on every platform before merge
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); research R20 and the documents that describe the index updated.
