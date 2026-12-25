# Progress: 015. Redirects

Branch: `015-redirects`

- [x] specify — 2026-12-18: one question left for clarify (FR-002)
- [x] clarify — 2026-12-18: 1 question answered (automatic redirects cover items, term archives, and listings)
- [x] spec approved by the user — 2026-12-18 (its five later wording changes approved with the plan; the base-path edge case approved after analysis)
- [x] plan — 2026-12-18: five small wording changes to the spec, to be approved with it
- [x] plan approved by the user — 2026-12-18 (again the same day, during implementation: the loop check of research R6 with the wording of FR-010 and T002, and three contract changes: the trailing `/` kept, `Declared::new` from parsed addresses, every problem reported)
- [x] tasks — 2026-12-18: 41 tasks, contract tests before each implementation
- [x] analyze — 2026-12-18: no critical finding; 3 high and 2 medium fixed (numbered pages of a declared archive address, a changed base path, field citations, parallel marking, listing both kinds)
- [x] implement — 2026-12-18: all 41 tasks done
- [x] gates verified — 2026-12-18: `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container (toolchain, fmt, clippy, tests, doctests, 100 % coverage, timing, mobile, dependency graph, allowlist, source rules, deny, audit; miri not applicable, no `unsafe`), clippy for `x86_64-pc-windows-gnu`, and `cargo make check-diagrams`; the required CI checks enforce them on every platform before merge

## Notes

- Quickstart, 2026-12-18, macOS: every section run with the release `whisper` on a site made by
  `whisper init`, with signed commits, pulled and rebuilt after each. Section 1: a slug changed
  twice, a page with a child, the post structure and `category_base`, a rename without an edit
  (redirected) and with one (not found), a draft (not found), a hidden post (not found), and the
  same `redirect list` after deleting the index. Section 2: exact, temporary, `below`, and
  `https://` redirects, also in capitals. Section 3: a loop, the home address, an `http://`
  destination, and hidden content, each at its setting with help; a valid site after. Section 4:
  both kinds, and only the declared ones with `automatic_redirects = false`.
- SC-003 measured in release on macOS: 10,000 items, 1,000 commits, 10,000 declared and 11,313
  automatic redirects rebuilt in 4.7 s.

### Deviations from the plan and contracts

- `site.toml` was read in time that grew with the square of its length, as each key's line was
  counted from the start of the file. `adapter-config` now finds lines by search; a file with
  10,000 redirects is read at once instead of in over 3 s.
- The example messages of `bad-redirect` in contracts/whisper-cli.md are those the code gives.
- Loops, duplicates, and hidden content are looked for once every entry is valid on its own, as
  for other settings; `redirect-hides-content` names its setting but no line, as content checks
  have the site's settings without their positions.
- `whisper.redirect.list` is a span beside those of research R11.
- `ListError::OtherConfiguration` now names permalinks and redirects too.
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); research R7 and the documents that describe the index updated.
