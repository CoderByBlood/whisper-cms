# Progress: 09. Posts and pages

Branch: `009-posts-and-pages`

- [x] specify — 2026-12-17: spec.md written with 3 user stories and 3 open questions
- [x] clarify — 2026-12-17: 3 questions answered (TOML and YAML front matter; authors are admins in the policy; `whisper validate` checks content)
- [x] spec approved by the user — 2026-12-17
- [x] plan — 2026-12-17: plan.md, research.md (R1–R12), data-model.md, contracts, quickstart.md; Constitution Check all 22 rows answered, no deviations
- [x] plan approved by the user — 2026-12-17, with `arraydeque` (TD-22) and the FR-001 and FR-006 amendments, applied to spec.md
- [x] tasks — 2026-12-17: tasks.md with 38 tasks; contract tests before each implementation; fakes and conformance suites for `FrontMatter` and `ContentFiles` in testkit
- [x] analyze — 2026-12-17: two runs; fixed 3 HIGH findings (two-format tests moved to `adapter-config`, allowed values in the schema, field citations), 4 MEDIUM and 1 LOW; none remain CRITICAL or HIGH
- [x] implement — 2026-12-17: T001–T038 done; 100 % regions, lines, and functions
- [x] gates verified — 2026-12-17: locally, `cargo xtask check` passed on macOS and in the Linux container (12 passed, miri N/A: no unsafe), Windows clippy (x86_64-pc-windows-gnu) passed, diagrams up to date; the required CI checks enforce them on every platform before merge

## Notes

- T037 (2026-12-17, macOS): every section of quickstart.md ran as written. Section 1 checked 0 posts
  and 0 pages, and section 2 one post and two pages, both exit 0. Each defect of section 3 exited 78
  with its code at its line and a fix: `unknown-setting` with `missing-setting`, `missing-setting`
  for the date at `status`, `unknown-author` suggesting `ana`, `wrong-type` suggesting quotes,
  `unknown-parent` suggesting `about`, `page-cycle` on both pages, `field-of-other-kind`, and
  `missing-front-matter`. Section 4 ended with `policy and content are invalid`, and section 5 gave
  `"content": {"posts": 1, "pages": 2}`. SC-001: a post written from the complete YAML example of
  docs/guide/content.md, changing only its text and dates, was valid at the first check. The run found
  that missing fields and unknown fields without a close match had no fix; both now have one.
- 2026-12-24: FR-008, scenario 4 of user story 1, research R5, and the data model changed after the
  feature was finished, by the user's decision: dates are stored in UTC only. Merged together with
  feature 29.
