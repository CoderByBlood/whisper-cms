# Progress: 010. Content ingestion and index

Branch: `010-content-index`

- [x] specify — 2026-12-17: spec.md written; two questions open
- [x] clarify — 2026-12-17: 2 questions answered (invalid content refuses; build from the checked-out commit)
- [x] spec approved by the user — 2026-12-17; FR-006 and one edge case reworded after analysis, approved 2026-12-17
- [x] plan — 2026-12-17: plan, research (R1–R14), data model, contracts, quickstart; every Constitution Check row answered, two Complexity Tracking entries
- [x] plan approved by the user — 2026-12-17: including `redb` (III.3 exception: one principal maintainer) and the hand-written item codec; amended during implementation with the user's approval on 2026-12-17: new port method `SiteRepository::unfinished_update` (research R4)
- [x] tasks — 2026-12-17: tasks.md with 34 tasks; contract tests before each implementation; `FakeIndexStore` and the `index_store` conformance suite in testkit; `site_repository` suite extended for `uncommitted`
- [x] analyze — 2026-12-17: no CRITICAL or HIGH findings; two MEDIUM wording points on processes other than the rebuilding one (FR-006, readers during a rebuild) proposed to the user
- [x] implement — 2026-12-17: all 34 tasks done; `whisper rebuild-index`, `adapter-index` (`redb`), the `IndexStore` ports, fake, and conformance suite; equivalence, interruption, and timing tests
- [x] gates verified — 2026-12-17: locally, from a clean coverage state, `cargo xtask check` passed on macOS and in the Linux container (toolchain, fmt, clippy, tests, doctests, coverage at 100 % of lines, regions, and functions, mobile, dependency-graph, allowlist, source-rules, deny, audit; Miri N/A, no `unsafe`); clippy for `x86_64-pc-windows-gnu` clean; `cargo make check-diagrams` up to date. The index-rebuild equivalence gate (`index_equivalence.rs`) is switched on and runs in `tests` on every platform. The required CI checks confirm the gates on every platform before merge.

## Notes

- Quickstart, run on macOS on 2026-12-17:
  - Sections 1 and 2 were run through `crates/whisper/tests/rebuild_index.rs`, which runs the built `whisper` binary against a site with a signed, pulled commit: human and JSON success, uncommitted `changed` and `added` files (65), invalid content with the `whisper validate` report (78) and the previous index kept, and an index in use (75). All 13 pass.
  - Section 3: `index_queries` (7) and the `adapter-index` conformance suite pass.
  - Section 4: `index_equivalence` passes for every starting state and insertion order, and `index_interrupt` passes, with a rebuild killed at 13 points.
  - Section 5: `index_timing` passes in a release build in 8.4 s for the whole test, including committing and pulling 10,000 posts of 10 KB, against SC-001's 60 s for the rebuild alone; 2,000 lookups each stay under 10 ms.
- Deviations from the plan's documents, recorded in them: `unfinished_update` was added to `SiteRepository` (approved); the policy is read before the repository's preconditions (contracts/whisper-cli.md); failures report the JSON outcome `failed`, and refusals `refused`; page slugs are keyed with a `\0` separator, not `/`, so a grandchild never matches a child's range; failures inside the write transaction are reported as damaged (exit 1).
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); research R1 to R3 and R7 and the documents that describe the index updated.
