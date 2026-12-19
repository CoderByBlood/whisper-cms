# Progress: 017. Performance benchmark suite

Branch: `017-performance-benchmarks`

- [x] specify — 2026-12-19: no open questions; defaults are in Assumptions
- [x] clarify — 2026-12-19: nothing to clarify (no markers, and no open decision is touched)
- [x] spec approved by the user — 2026-12-19 (policy decisions included); two changes approved with the plan, 2026-12-19
- [x] plan — 2026-12-19: measured in a trial; no violations, no new crate
- [x] plan approved by the user — 2026-12-19, with its two spec changes; the two changes made while
  implementing (see Notes) approved 2026-12-19
- [x] tasks — 2026-12-19: 28 tasks
- [x] analyze — 2026-12-19: no critical finding; one high (`Measurement.cost` had no task citing it) and one medium (an unreadable explanations file at the base) fixed, then analyzed again
- [x] implement — 2026-12-19: all 28 tasks
- [x] gates verified — 2026-12-19: passed locally on macOS and in a Linux container (benchmarks on Linux only, where
  they apply), 100 % coverage on each; clippy passed for the Windows target. Not applicable: miri. The required CI
  checks enforce them on every platform before merge

## Notes

- Quickstart, 2026-12-19: every section gave what it says, §1 on macOS and the rest in the Linux container (arm64,
  Valgrind 3.22). Checking the content twice in `rebuild_index` was reported as +85.0 % and +58.0 %.
- The gate took 74 to 92 seconds there, with the dependencies already built. SC-003 (under 15 minutes) is confirmed
  only by the CI job.
- Precision: 20 further measurements of each benchmark were within 0.07 % of the first, and twice the rounds within
  0.13 % of twice the cost.
- Changed while implementing: the least work is 40 million instructions, not 10, because a set-up now and then takes
  330,000 more, which put one benchmark 1.06 % off (research R1); the program's contract tests are part of the
  program, as Cargo does not tell one test program where another is.
- After merging the workflow, the repository's owner applies `.github/required-checks.toml` (SC-005).
