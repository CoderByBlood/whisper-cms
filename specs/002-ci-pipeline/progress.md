# Progress: 002. Continuous integration pipeline

Branch: `002-ci-pipeline`

- [x] specify — 2026-12-16: spec.md written, quality checklist passed
- [x] clarify — 2026-12-16: nothing to clarify (no markers; the only open decision, agent tasks in admin clients, belongs to feature 67)
- [x] spec approved by the user — 2026-12-16
- [x] plan — 2026-12-16: plan, research, data model, contracts, quickstart written; constitution check all rows answered, no deviations
- [x] plan approved by the user — 2026-12-16
- [x] tasks — 2026-12-16: 48 tasks (setup 3, foundational 4, US1 4, US2 8, US3 5, US4 4, US5 8, US6 6, polish 6); contract tests before each implementation
- [x] analyze — 2026-12-16: no CRITICAL or HIGH findings; fixed a wrong task reference (T007), made Windows/macOS test fixes, SC-003 timing and FR-009 cancellation explicit in T047, added T048 on applying required checks after merge
- [x] implement — 2026-12-16: all 48 tasks done; one fix after the first CI run (whisper returns its exit status, so Windows writes its coverage)
- [x] gates verified — 2026-12-17: on PR #54, `check (linux)`, `check (macos)`, `check (windows)`
  and merged `coverage` pass (fmt, clippy, tests and doctests on every desktop platform, merged
  coverage 100 % of 2,084 lines, 2,279 regions and 393 functions, no exclusions or `#[cfg(test)]`,
  `mobile` builds, dependency graph, allowlists, source rules, deny, audit); Miri not applicable
  (no allowlisted `unsafe`); arc42 07, 08, 09 updated; benchmarks, request-path invariants,
  index-rebuild, model-disabled suite, and mobile tests not yet applicable (features 10, 18, 17,
  68, 41)

## Notes

- Applying the required checks is a maintainer step after this pull request merges
  (quickstart §6): GitHub can require only checks that have reported, and none of the four has
  reported on `main` yet. This feature delivers the list (`.github/required-checks.toml`) and the
  command (`cargo xtask required-checks apply`); `cargo xtask required-checks apply --dry-run` was
  run against the repository on 2026-12-16 and showed the expected ruleset, with nothing written.
- Local results on macOS, 2026-12-16: `cargo xtask check` 12 passed, `miri` N/A; local
  coverage export and merge 100 % of lines, regions, and functions; `mobile` builds all five
  targets and fails on a deliberate iOS-only `compile_error!`; `scheduled audit --dry-run` finds
  nothing.
- CI on GitHub, 2026-12-17 (T047):
  - First run on PR #54: Linux and macOS passed; Windows failed only `coverage`, with
    `crates/whisper/src/main.rs` uncovered, because clap's `process::exit` skips writing the
    coverage profile on Windows. Fixed in `6fc45c0` (`main` returns the exit status).
  - Run on `6fc45c0`: all four checks passed, 3 min 20 s from push to merged coverage (SC-001,
    SC-003).
  - Draft PR #55 added an untested public function: all three `check` jobs failed naming
    `crates/xtask/src/settings.rs` lines 107–109, and `coverage` failed because they did (SC-002,
    SC-004). Closed, branch deleted.
  - Two empty commits pushed 15 s apart: the first run was cancelled, the second passed (FR-009).
