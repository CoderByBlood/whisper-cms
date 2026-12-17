# Progress: 002. Continuous integration pipeline

Branch: `002-ci-pipeline`

- [x] specify — 2026-12-16: spec.md written, quality checklist passed
- [x] clarify — 2026-12-16: nothing to clarify (no markers; the only open decision, agent tasks in admin clients, belongs to feature 67)
- [x] spec approved by the user — 2026-12-16
- [x] plan — 2026-12-16: plan, research, data model, contracts, quickstart written; constitution check all rows answered, no deviations
- [x] plan approved by the user — 2026-12-16
- [x] tasks — 2026-12-16: 48 tasks (setup 3, foundational 4, US1 4, US2 8, US3 5, US4 4, US5 8, US6 6, polish 6); contract tests before each implementation
- [x] analyze — 2026-12-16: no CRITICAL or HIGH findings; fixed a wrong task reference (T007), made Windows/macOS test fixes, SC-003 timing and FR-009 cancellation explicit in T047, added T048 on applying required checks after merge
- [ ] implement — in progress: T001–T046 and T048 done; T047 (verify on GitHub) waits for the user to approve pushing the branch and opening the pull request
- [ ] gates verified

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
