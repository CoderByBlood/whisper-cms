# Progress: 023. Template engine

Branch: `023-template-engine`

- [x] specify — 2026-12-20: spec.md and checklists/requirements.md written
- [x] clarify — 2026-12-20: 4 questions answered (template_language, jinja and liquid, context-aware escaping, only host-cleaned HTML)
- [x] spec approved by the user — 2026-12-20 (again after Liquid was left for later, with the three changes the plan proposed)
- [x] plan — 2026-12-20: revised to jinja on minijinja behind our guard (research R1–R16); every Constitution Check row answered, no deviations
- [x] plan approved by the user — 2026-12-20: jinja on minijinja behind our guard, TD-50, and three spec changes (FR-012, FR-016, FR-021); 2026-12-21: rendering's target of 3× a hand-written page kept, with the timing test asserting 3.5× (R14); 2026-12-21: the spec's new SC-008 bounds rendering at 4× a hand-written page in instructions, checked by the benchmarks instead of a timing test (R14)
- [x] tasks — 2026-12-20: 27 tasks in 8 phases; contract tests before each implementation; fake and conformance suite in testkit
- [x] analyze — 2026-12-20: no CRITICAL or HIGH; fixed two MEDIUM (the unsigned check of `theme render` named as `try_templates`; the metrics added to docs/contributing/observability.md)
- [x] implement — 2026-12-21: all 27 tasks done; following the quickstart fixed two defects (an unclosed tag inside a closed one gave three problems; a stop for too much work had no line), and closing coverage added tests of the language's edges and made one `with` mistake one problem
- [x] gates verified — 2026-12-21: `cargo llvm-cov clean --workspace` and `cargo xtask check --except timing benchmarks` passed on macOS (12 passed, Miri not applicable, coverage 100 %); the five `templates_timing` tests passed in release. The required CI checks run every merge gate on every platform before merge
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); one mention of the engine in `research.md` updated.
