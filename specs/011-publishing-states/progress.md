# Progress: 011. Publishing states and scheduling

Branch: `011-publishing-states`

- [x] specify — 2026-12-18: spec.md written
- [x] clarify — 2026-12-18: 3 questions answered (private is admins only; sticky only in the
  latest-posts listing; future-dated published posts are held)
- [x] spec approved by the user — 2026-12-18
- [x] plan — 2026-12-18: plan.md, research.md (R1–R10), data-model.md, contracts/, quickstart.md;
  no new crates, dependencies, stores, `dyn`, or `unsafe`
- [x] plan approved by the user — 2026-12-18
- [x] tasks — 2026-12-18: 36 tasks; contract tests before each implementation
- [x] analyze — 2026-12-18: 1 HIGH fixed (data-model citations in implementing tasks), 2 MEDIUM
  fixed (T015 no adapter in application tests; FR-011 checked in T012); 2 LOW left (FR-013 time-zone
  refusal follows from an edge case; SC-002 covered by CLI output tests on every platform)
- [x] implement — 2026-12-18: T001–T036 done
- [x] gates verified — 2026-12-18: `cargo xtask check` from a clean coverage state passed on
  macOS and in the Linux container (toolchain, fmt, clippy, tests, doctests, 100 % coverage,
  mobile, dependency graph, allowlist, source rules, deny, audit; Miri not applicable), clippy for
  the Windows target passed, and `cargo make check-diagrams` is current; the required CI checks
  confirm them on every platform before merge

## Notes

- Quickstart, 2026-12-18, macOS: sections 1 and 2 run end to end as process tests against a
  signed, pulled repository (`validate_content::a_scheduled_or_private_post_needs_a_date_and_a_private_page_does_not`,
  `validate_content::a_scheduled_post_whose_date_has_passed_is_valid`, and `content_list::*`,
  including the hidden-then-visible scheduled post and the next change). Section 3: domain
  `visibility` 5 passed, application `visibility` 12, adapter-index `conformance` 2 (samples and
  24 generated sets), whisper `content_list` 9, `index_equivalence` 1, `index_timing` (release) 1.
- Implementation notes: `VisibleFrom::of` takes the item's `Details` (the contract named the item);
  `adapter-index` merges its sticky and plain tables for `Sticky::Any` as research R4 says; the
  equivalence gate's site now holds every status, sticky posts, and scheduled pages.
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); research R4 and the documents that describe the index updated.
