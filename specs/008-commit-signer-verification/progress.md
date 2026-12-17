# Progress: 08. Commit signer verification

Branch: `008-commit-signer-verification`

- [x] specify — 2026-12-17: spec.md written with 4 user stories and 3 open questions
- [x] clarify — 2026-12-17: 3 questions answered (pinned trusted commit; SSH signatures only; new `signers` policy kind)
- [x] spec approved by the user — 2026-12-17
- [x] plan — 2026-12-17: plan.md, research.md (R1–R14), data-model.md, contracts, quickstart.md; Constitution Check all 22 rows answered, no deviations
- [x] plan approved by the user — 2026-12-17, with the FR-016a and FR-017 amendments (research R7, R3, R8), applied to spec.md
- [x] tasks — 2026-12-17: tasks.md with 49 tasks; contract tests before each implementation; fakes and conformance suites for `SignatureVerifier` and the extended ports in testkit
- [x] analyze — 2026-12-17: 3 HIGH fixed (trusted_commit setting moved to Foundational T020; feature 07 process-test fixtures signed with a policy in T027; damaged verified record treated as empty, data-model.md), 2 MEDIUM fixed (integrity without trusted_commit; FR-004 test); rerun: no CRITICAL or HIGH; coverage 22/22 FR, 5/5 SC
- [x] implement — 2026-12-17: 49 of 49 tasks
- [x] gates verified — 2026-12-17: `cargo xtask check` on macOS and in the Linux container: toolchain, fmt, clippy, tests, doctests, coverage (100 %), mobile, dependency-graph, allowlist, source-rules, deny, audit passed; miri not applicable (no `unsafe`); clippy for the Windows target passed; `cargo make check-diagrams` passed. Windows tests were not run locally. The required CI checks enforce the gates on every platform before merge

## Notes

- 2026-12-17, during implementation: the first-parent rule let a removed admin re-enter through a
  merge with the old line first. Implementation stopped, the change to FR-012, the edge cases, and
  research R5 was proposed, and the user agreed ("Keep the main line"), so both approvals stand as
  amended.
- 2026-12-17, quickstart.md on macOS with the release build: every step of sections 2 to 6 gave the
  expected report and exit status. Section 2: clone 0, no `trusted_commit` 78, one the remote lacks
  65. Section 3: signed commit 0, unsigned commit 65 with `main` left at `ok`. Section 4: recovery 0.
  Section 5: bob adding himself 65, ana adding bob 0, bob's content 0, bob's `site.toml` change 65.
  Section 6: sound 0, a branch moved by hand 65.
