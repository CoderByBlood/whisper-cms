# Progress: 014. Permalinks and URL resolution

Branch: `014-permalinks-url-resolution`

- [x] specify — 2026-12-18: spec.md written; one scope question left for clarify
- [x] clarify — 2026-12-18: 1 question answered (every WordPress archive, listing, and numbered page resolves); no other high-impact ambiguity found
- [x] spec approved by the user — 2026-12-18
- [x] plan — 2026-12-18: plan, research (R1–R11), data model, contracts, quickstart; spec wording changed for FR-001, FR-002, FR-005, FR-009a, and US3 scenario 2, to be approved with the plan
- [x] plan approved by the user — 2026-12-18: with the four spec changes (FR-001, FR-002, FR-005 and US3 scenario 2, FR-009a)
- [x] tasks — 2026-12-18: 46 tasks; contract tests before each implementation; port fake, conformance suite, and reference model in testkit
- [x] analyze — 2026-12-18: fixed 1 HIGH (`Visitors::resolve` needed the base address, which the index does not record: it now takes a `RequestPath` the caller parses) and 3 MEDIUM/LOW (the zone argument of `Permalinks::item`, the rebuild span field untested, four-digit literals); a second pass found no CRITICAL or HIGH
- [x] implement — 2026-12-18: T001–T046 done; deviations below
- [x] gates verified — 2026-12-18: `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container (toolchain, fmt, clippy, tests, doctests, 100 % coverage, mobile, dependency graph, allowlist, source rules, deny, audit; miri not applicable, no `unsafe`), clippy for `x86_64-pc-windows-gnu`, `cargo make check-diagrams`, and the index timing tests in release; the required CI checks enforce them on every platform before merge

## Notes

- Quickstart, 2026-12-18, macOS: every section runs end to end as process tests against a signed,
  pulled repository, or as the test commands it names. Section 1: `content_list` (each item's
  address under the base, `(no address)` for a draft), `rebuild_index` (custom items under
  `handbook`), `address_resolve::the_site_s_settings_shape_every_address_and_an_index_built_with_others_is_refused`
  (`/{category}/{slug}/` gives `/guides/rust/hello/`, every address under
  `https://example.com/blog/`, and `/{year}/{slug}/` after a rebuild), and `permalink_config`
  (`bad-structure`). Section 2: application `resolve` (7) and `resolve_reference` (4, the model on
  every structure and generated sites), `adapter-index` `resolve` on `redb`, and
  `address_resolve` (redirects for capitals and a missing `/`, `?x=1#top` ignored, a malformed
  path `not found`); the 3,000-byte, `..`, `//`, and `%2F` paths in the domain `request` tests.
  Section 3: `content_check` (5 new tests: collisions of two kinds, with a term archive and a
  type's listing, reserved author, numbered-page, and date shapes, and `no-address`) and
  `validate_content::address_problems_are_reported_where_they_are_in_both_formats`; slugs are
  lowercase and composed, so `Café` is not a slug and two slugs differing only so cannot occur.
  Section 4: application `resolve` (term archives while defined or holding a visible item, date,
  author, and listing archives only with a visible item, numbered pages to the last, `page/1/`
  redirected) and `address_resolve` (`/for/beginners/`, `/recipes/`, `/recipes/2026/11/`).
  Section 5: `address_resolve` (5), the JSON checked against
  `docs/schemas/address-resolution.schema.json`, and `other_configuration` (65) for both
  `content list` and `address resolve`. `index_timing` in release, all 3 tests passed one at a
  time (10,000 items over posts, pages, `recipes`, and `events` with 500 terms: every kind of
  address, redirected, not found, and malformed under 10 ms; computing and storing the addresses
  within 10 % of a full rebuild). `cargo make check-diagrams`: up to date.

### Deviations from the plan and contracts

- `domain::address::Addresses<'a>`: one view over the permalinks, types, taxonomies, and zone,
  used by the check, the rebuild, the index snapshot, and the reference model, in place of
  methods on `Permalinks` alone (`IndexBuild::addresses()` gives it from a build record).
- `SiteRules` gains `permalinks`; `resolve_address(store, checked_out, rules, base, request,
  moment)` takes it from there rather than as its own argument.
- `Permalinks::clash` finds equal bases for `same-base`; its message is "`<second>` uses the same
  base as `<first>`", and the contract's example now says so.
- `AddressReport { commit, moment, request, resolution }`: a malformed request is reported with
  the checked-out commit, as the index is never opened for it.
- A term archive is paged for each kind its taxonomy classifies on its own; an item's
  `page/1/` is redirected to the item, and its `page/2/` is not found.
- `TermSet::category(id)` gives the category an item's address takes (its first, or the
  default).
- The reference conformance runs use windows of 2 and 7 items a page, so numbered pages are
  exercised on small generated sites.
- `address-collision` is reported before `reserved-address` when both apply (an item at a term's
  archive is under the taxonomy's base too).
- The index timing tests take a shared lock while they measure, as three now run in one process.
- `ListError` refuses an index built with other permalinks as `other_configuration`, the reason
  feature 13 gave for other types.
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); research R4 and R6 and the documents that describe the index updated.
