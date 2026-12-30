# Progress: 089. Repairs to pages and feeds

Branch: `089-page-feed-repairs`

- [x] specify — 2026-12-30: 6 user stories, 22 requirements
- [x] clarify — 2026-12-30: nothing to clarify; the review's cases were tried, and earlier decisions answer what was open
- [x] spec approved by the user — 2026-12-30
- [x] plan — 2026-12-30: no departure but the known one of coverage; six more gaps found and included
- [x] plan approved by the user — 2026-12-30
- [x] tasks — 2026-12-30: 58 tasks, tests before what they cover
- [x] analyze — 2026-12-30: 1 HIGH finding fixed: `hx-sse` and `hx-ws` of HTMX 1 were missing (FR-009; the user approved the addition to the spec on 2026-12-30); 8 smaller ones fixed in the tasks
- [x] implement — 2026-12-30: all 58 tasks; further gaps found on the way are closed within FR-001 to FR-009
- [x] gates verified — 2026-12-30: toolchain, fmt, clippy, tests, doctests, coverage (100 %), mobile-android, mobile-ios, dependency-graph, allowlist, source-rules, deny, audit, and accessibility passed locally, miri has nothing to check, and the 22 timing tests of quickstart.md 6 passed in a release build. The required CI checks run every merge gate on every platform before the merge; SC-006 is for the pull request to show

**SC-006 was not met as written**: in five runs of CI, categories and tags added 11.7 to 16.9 % to building the index (goal 16 %, limit 20 %); feeds stayed within their goal. The user saw the numbers and decided to merge (2026-12-30, research.md R15).

Changes to tests that existed before, each with its reason:

- `adapter-templates`, `language.rs`: `<svg><![CDATA[ a ]]>{{ x }}</svg>` was accepted and is now refused, as CDATA in a drawing is read in two ways (contracts/templates.md, FR-005).
- `application`, `serving_start.rs`: an index of another schema version was told as `Built` and is now told as `Renewed` (contracts/templates.md, *A start after an update*).
- `whisper`, `swap_failures.rs`: `what_can_pass_is_tried_again` made a folder of the index without the lock under which servers tidy, so one could remove it before it was said to be in use. It failed once here for that reason, and now takes the lock.
- `whisper`, `proposals_hostile.rs`: an insertion with a comment that never ends is refused, and was made whole before (FR-016).
- `whisper`, `swap_failures.rs`: three tests waited until the indexes were as many as expected and then counted them again. The next try, which makes another one for some 55 ms, could begin between the two (`one_that_takes_too_long_is_given_up` failed once here for that). They now judge the count that they waited for.
- `whisper`, `feeds_timing.rs`: `a_feed_of_a_thousand_items_with_parents_is_answered` is replaced by the one with 10,000 items and the limit of 50 ms (T043).
- `adapter-index`, `same_everywhere.rs`: the recorded checksum of an index is another, as its format changed with schema 20. That of the searches is the same.
