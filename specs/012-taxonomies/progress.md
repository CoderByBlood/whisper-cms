# Progress: 012. Taxonomies

Branch: `012-taxonomies`

- [x] specify — 2026-12-18: spec.md written; 3 questions marked for clarification
- [x] clarify — 2026-12-18: 3 questions answered (undefined flat terms allowed; one file per taxonomy; configurable default category)
- [x] spec approved by the user — 2026-12-18; approved again with the plan's rewording (terms defined by path, research R2)
- [x] plan — 2026-12-18: plan.md, research.md (R1–R9), data-model.md, contracts/, quickstart.md; constitution check all rows answered, no deviations
- [x] plan approved by the user — 2026-12-18
- [x] tasks — 2026-12-18: 42 tasks (T001–T042); contract tests before each implementation; fake and conformance suite for the new port methods
- [x] analyze — 2026-12-18: no CRITICAL; fixed 1 HIGH (an unreachable `DuplicateTaxonomy` check, against XVII) and 2 MEDIUM (problem code for each conflict; the port term files are read through); 2 LOW left
- [x] implement — 2026-12-18: T001–T042 done
- [x] gates verified — 2026-12-18: `cargo xtask check` on macOS and in the Linux container (toolchain, fmt, clippy, tests, doctests, 100 % coverage, mobile, dependency graph, allowlist, source rules, deny, audit; miri not applicable, no `unsafe`), clippy for `x86_64-pc-windows-gnu`, and `cargo make check-diagrams`; the required CI checks enforce them on every platform before merge

## Notes

- Quickstart, 2026-12-18, macOS: sections 1, 2, 3, and 5 run end to end as process tests against
  a signed, pulled repository (`validate_content::categories_tags_and_term_files_are_checked`,
  `rebuild_index::the_built_index_answers_queries`, and `taxonomy_list::*`, including the visible
  counts before and at the scheduled post's instant, and the `other_taxonomies` refusal with 65);
  the problems of sections 1 and 3 (`unknown-term` with its suggestion, `reserved-name`,
  `wrong-kind` on a page) through application `content_check`, `content_validate`, and
  `taxonomy_config`. Section 4: application `visibility`, the conformance suites of testkit and
  adapter-index, whisper `index_equivalence`, and `index_timing` in release (SC-002 and SC-003
  hold: archives and filters of 2 and 3 terms within 10 ms, and the rebuild with 500 terms within
  120 % of the one without). Domain, application, testkit, adapter-index, and whisper suites pass.
- Implementation notes: no `TermRef` type, references are `TermPath`s; term files are read through
  `ContentFiles::read` and the `FrontMatter` port (T018); the starter file is rendered in
  `adapter-config/src/render.rs` (T028); `Visitors::term` counts what visitors see at the moment
  (FR-010, contracts/library-api.md); the rebuild counts each term's items in one pass
  (`TermSet::counts`), which the timing test showed SC-003 needs.
- Gate fixes: the index reader's filter passes the other terms' numbers as a slice instead of a
  `dyn` closure (allowlist); fixed codec tests now reach every decoding error, which the random
  draws reached on macOS but missed one of on Linux; the fake index store can fail `put_term`.
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); research R5 and the documents that describe the index updated.
