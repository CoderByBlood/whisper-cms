# Progress: 016. Content rendering pipeline

Branch: `016-content-rendering`

- [x] specify — 2026-12-19: two questions left for clarify (HTML that is not permitted; whether a site may permit more)
- [x] clarify — 2026-12-19: 2 questions answered (a site may permit any extra elements and attributes, above a floor; HTML that is not permitted is a problem)
- [x] spec approved by the user — 2026-12-19 (with the list of HTML that no site can permit, FR-003a)
- [x] plan — 2026-12-19: five wording changes to the spec, to be approved with it
- [x] plan approved by the user — 2026-12-19 (with the six dependency exceptions, the five spec changes, and a sentence on reusing rendered content added to feature 18)
- [x] tasks — 2026-12-19: 40 tasks
- [x] analyze — 2026-12-19: no CRITICAL; 3 HIGH fixed (link rules and anchors moved before the tasks that use them; `Visitors::render` takes the site's rules, as it needs the base address), then none left; the changed signature approved by the user the same day
- [x] implement — 2026-12-19: all 40 tasks; deviations in Notes
- [x] gates verified — 2026-12-19: `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container (toolchain, fmt, clippy, tests, doctests, 100 % coverage, timing, mobile, dependency graph, allowlist, source rules, deny, audit; miri not applicable, no `unsafe`), and clippy for `x86_64-pc-windows-gnu`; regenerated diagrams equal those in the tree (`cargo make check-diagrams` needs them committed); the required CI checks enforce the gates on every platform before merge

## Notes

- Quickstart, 2026-12-19, macOS: every section run with the release `whisper` on a site made by
  `whisper init`, with signed commits, pulled and rebuilt after each. Section 1: every construct,
  the three anchors, and an empty body. Section 2: the four problems at their line and column,
  `<details>` and `<kbd>` kept, `iframe` permitted, `srcdoc` and `script` refused. Section 3: links
  with the base address `https://example.com/blog/`, after a changed slug, and to a draft; the three
  mistakes. Section 4: the JSON report (its schema is checked by a test) and status 65.
- Measured in release on macOS: a 10 KB post with 20 links rendered in 1.4 ms at the 95th percentile
  (SC-004: 5 ms); 10,000 such posts rebuilt in 4.6 s (SC-006: 60 s).
- SC-001: 67 examples of CommonMark and 2 of GFM differ, each listed with its reason.

### Deviations from the plan and contracts

- No limit of research R3 had to change. Testing found ways past three of them (elements in list
  entries that the parser closes, `&` split by elements that are taken out, and `<plaintext>`), and
  all are closed.
- The sanitizer runs until its result no longer changes, and a list entry outside a list is taken out,
  as it would close one of the theme (research R4).
- `LinkTarget::of` takes the item's identity instead of its file's path; `LinkError::NotMedia`,
  `RenderError::kind`, `ElementName::known`, and `AttributeName::known` are new.
- A page at exactly `/media/` is allowed; only addresses below it are reserved.
- The example messages of contracts/whisper-cli.md are those the code gives.
- The timing test of SC-005 checks a second doubling before it calls a pattern slow: one step of about
  three times is the body outgrowing the processor's cache. The bound is unchanged. Times under
  100 ms count as 100 ms, since a shared machine's noise is as large.
- Coverage no longer rests on chance: with one case for each property, nine regions were not reached
  (some in feature 15's code), and one test of `TestCollector` could end before the collector had read
  what it sent. Each has a fixed test now, and `adapter-markup`'s property of attributes counts names
  written twice, as the limit does.
- 2026-12-24: feature 30 stores the final HTML of each item in the index (AD-123, specs/030-site-search); research R9 and contracts/library-api.md updated.
