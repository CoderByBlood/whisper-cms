# Progress: 035. Theme regions and widgets

Branch: `035-theme-regions-widgets`

- [x] specify — 2026-12-26: spec written and checked
- [x] clarify — 2026-12-26: 2 questions answered
- [x] spec approved by the user — 2026-12-26
- [x] plan — 2026-12-26: research, data model, 6 contracts, quickstart
- [x] plan approved by the user — 2026-12-26, with 4 spec changes
- [x] tasks — 2026-12-26: 68 tasks
- [x] analyze — 2026-12-26: 2 HIGH and 2 lower findings fixed; no CRITICAL or HIGH left
- [x] implement — 2026-12-26: all 68 tasks
- [x] gates verified — 2026-12-26: on macOS, from a clean coverage state: fmt, clippy, source-rules, allowlist, dependency-graph, toolchain, deny, audit, tests, doctests, coverage, miri, mobile, accessibility; and the timing tests of the feature by name in a release build. The required CI checks run every merge gate on every platform before merge

## Measurements

macOS on Apple silicon, release build, unless something else is said. The limit is what the test demands.

| What | Before (`39428e53`) | Now | Limit |
| ---- | ------------------- | --- | ----- |
| Pages of a site with 10,000 posts and one widget of each kind, 50 visitors, 95 % within (SC-006) | – | 3.8 ms | 50 ms |
| 10,000 random sidebars, compared with a plain reading of the rules (SC-003) | – | all equal | – |
| Pages with menus of 100 entries, 95 % within | 3.0 ms | 3.2 ms | 50 ms |
| Built-in pages with 10,000 posts, 95 % within | 2.1 ms | 2.0 ms | 50 ms |
| The same beside one visitor who asks too much | 2.1 ms | 2.2 ms | 50 ms |
| Pages of the default theme, without widgets, 95 % within | – | 2.6 ms | 50 ms |
| Start with 1,000 posts | 62.8 ms | 54.7 ms | 1 s |
| Memory when idle with 1,000 posts | 48,304 KB | 44,160 KB | 51,200 KB |

Instructions compared with `39428e53`, on Linux (ARM), for sites without widgets (SC-007): all 35 earlier benchmarks that were run are between −4.0 % and +0.7 %, where 5 % is allowed;
`search/words` was not run here. `proposals/none` was at +4.3 % at first, and is at −4.0 % since a page without proposals returns at once. The new `serving/regions`, a page with each kind of widget: 323,465
instructions, 14.1 µs.

CI's first run failed two timing tests: the sidebar of this feature (54.1 ms) and the settings of feature 29 (60.0 ms), where 50 ms are allowed. The settings are as fast as on `39428e53`, and had failed on CI
before (53 to 67 ms in features 29 and 30). Up to 64 pages were made at once and interrupted each other; now it is four for each processor (AD-144). On Linux (ARM), 95 % within, with four and with two processors:
the sidebar 13.1 → 7.9 ms and 25.6 → 12.2 ms, the settings 12.4 → 8.4 ms and 16.5 → 11.4 ms.

Not done: the trial by somebody who has never placed a widget (SC-001, step 7 of `quickstart.md`). The user was asked on 2026-12-26 who could do it, and has named nobody yet.
