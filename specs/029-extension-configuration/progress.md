# Progress: 029. Extension configuration

Branch: `029-extension-configuration`

- [x] specify — 2026-12-24
- [x] clarify — 2026-12-24: 2 questions answered (a separate file for each environment; groups one level deep)
- [x] spec approved by the user — 2026-12-24
- [x] plan — 2026-12-24: 4 spec changes proposed, no new crate, dependency, or port; changed after review: dates are stored as UTC
- [x] plan approved by the user — 2026-12-24, with its four spec changes
- [x] tasks — 2026-12-24: 54 tasks
- [x] analyze — 2026-12-24: 2 HIGH and 7 MEDIUM findings fixed in the tasks, the data model, and the contracts; none is left
- [x] implement — 2026-12-24: 54 of 54 tasks
- [x] gates verified — 2026-12-24: on macOS, from a clean coverage state, `cargo xtask check --except timing benchmarks` passes: toolchain, fmt, clippy, tests, coverage, doctests, mobile, dependency-graph, allowlist, source-rules, deny, audit, and miri; in a release build also the timing tests `settings_timing` and `random_settings_timing`; the benchmarks in a Linux container. The required CI checks run every merge gate on every platform before the merge

## Measured

On 2026-12-24, on one machine (macOS, 10 cores), release builds, each twice, taking turns:

| What | `84028a0` | This feature |
| ---- | --------- | ------------ |
| 95 % of the answers to 50 visitors, 10,000 posts, built-in pages | 2.57 and 2.61 ms | 2.63 and 2.48 ms |
| the same with a theme that always fails | 2.63 and 2.76 ms | 2.80 and 2.65 ms |
| a start with 1,000 posts | 94 and 92 ms | 93 and 95 ms |
| a start with a theme of 200 files | 103 and 102 ms | 101 and 104 ms |

The differences are those between two runs of the same version (SC-005). With 20 extensions of 100 settings each, all with values of the site, a start takes 107 ms, and 95 % of the pages are answered within 5.7 ms while every handler reads all of them (SC-006).

The benchmarks in a Linux container, against `84028a0`: none takes over 0.6 % more instructions than before. Reading a hundred settings is the new `extensions/setting`, 131,968 instructions.

The second and third runs of CI missed SC-006 on slow machines: 62.6 ms, and 53.5 ms after the first improvements, for 95 % of the pages, where 50 ms is allowed. The host was made faster, and the limit left as it was: a module's imports are found once and only those functions are made for an instance, an extension keeps four stacks instead of one, the exported memory is looked up once in an invocation, and settings are found by their hash. A fifth of the pages are lists whose items are rendered for their excerpts, so the sanitizer of content was made cheaper to set up too. Reading a hundred settings took 198,880 instructions before that; most invocations of extensions now take 4 to 11 % fewer than at `84028a0`. In a Linux container with four processors, 95 % of these pages went from 17.5 to 20.1 ms to 12.2 to 13.3 ms.

`a_thousand_requests_tell_the_same_plugins_the_same_in_the_same_order` failed in the whole suite because an invocation may take 100 ms of real time, and one that a crowded machine made wait longer was stopped, as it must be. It and the test like it now run with no other test beside them (`.config/nextest.toml`); no limit changed.

## By hand

On 2026-12-24 the quickstart was followed in Rust and in AssemblyScript, without a network: a project with a needed setting was built, tested, signed, and installed; the report of the install showed the lines to write and the grant to add, and no more was needed. Both plugins answered with their values. After `days = "fourteen"` was committed for one, `whisper validate` named its line and what is expected; the server started without that plugin, served the other, and never logged the value. Nobody else has tried it: that a person needs less than 5 minutes (SC-001) or 10 (SC-008) is not measured.
