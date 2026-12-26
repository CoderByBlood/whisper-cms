# Progress: 034. Navigation menus

Branch: `034-navigation-menus`

- [x] specify — 2026-12-25: spec written
- [x] clarify — 2026-12-25: 3 questions answered
- [x] spec approved by the user — 2026-12-25
- [x] plan — 2026-12-25: every row of the Constitution Check answered; 4 spec changes to approve
- [x] plan approved by the user — 2026-12-25, with its 4 spec changes
- [x] tasks — 2026-12-25: 73 tasks
- [x] analyze — 2026-12-25: no critical or high finding; 5 smaller ones fixed (a limit that the spec does not have, an unclear reason, two untested edge cases, two wordings in tasks.md)
- [x] implement — 2026-12-26: 73 of 73 tasks
- [x] gates verified — 2026-12-26, on macOS, after the signature: toolchain, fmt, clippy, doctests, tests, coverage, mobile, dependency-graph, allowlist, source-rules, deny, audit, miri, accessibility. Before it, with the same code: the timing tests `random_menus_timing`, `menus_timing`, `default_theme_timing`, `theme_timing`, `child_theme_timing`, and `serve_timing`. The required CI checks run every merge gate on every platform before the merge

## Measurements

T001, on 2026-12-25 at `2307ae6c`, release build on macOS/ARM. The benchmarks compare with this commit by themselves.

| Test | Figure |
| ---- | ------ |
| 95 % of answers, built-in pages, 50 visitors, 10,000 posts | 2.08 ms |
| 95 % of answers, default theme | 2.96 ms |
| 95 % of answers, a theme and an empty child | 2.70 ms and 2.70 ms |
| Start with 1,000 posts; memory when idle | 54 ms; 48 MB |
| Start with a theme of 200 files | 60 ms |
| Start with the default theme alone, and with a child | 60 ms and 61 ms |

T027, on 2026-12-25, the same machine and build, with menus:

| Test | Figure |
| ---- | ------ |
| 95 % of answers, built-in pages | 1.96 ms |
| 95 % of answers, default theme, no menus on the site | 3.07 ms |
| 95 % of answers, default theme, menus of 100 entries in both locations (SC-007: 50 ms) | 3.01 ms |
| 10,000 random menus against the plain reading of the rules (SC-004) | none differs, 0.36 s |

T072, on 2026-12-26, the finished feature, on the same machine (all 14 timing tests of the server, the themes, and the menus passed):

| Test | Figure |
| ---- | ------ |
| 95 % of answers, built-in pages | 1.98 ms (before: 2.08 ms) |
| 95 % of answers, default theme, no menus on the site | 2.92 ms (before: 2.96 ms) |
| 95 % of answers, default theme, menus of 100 entries in both locations | 2.79 ms |
| Start with 1,000 posts; memory when idle | 53 ms; 48 MB (before: 54 ms; 48 MB) |
| Benchmarks, in instructions on Linux/ARM, against `2307ae6c` | 34 of 34 within the tolerance; the largest rise is `serving/answer` with 1.0 % |
| `serving/menus`, new | 75,906 instructions, 3.4 µs |

`search/words` was not compared here; the required check compares it.

## Quickstart

Steps 1 to 6 passed on 2026-12-26; 1 to 5 as part of the local checks. Step 8: the user signed the default theme on 2026-12-26.

Not done: step 7 (SC-001), in which somebody who has never seen a menu of WhisperCMS makes one of five entries by the guide alone.
