---

description: "Tasks for feature 014: Permalinks and URL resolution"
---

# Tasks: Permalinks and URL Resolution

**Input**: Design documents from `/specs/014-permalinks-url-resolution/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US5 in spec.md): US1 and US2 (P1), US3 and
US4 (P2), US5 (P3). The address types, the settings, and the index port's new queries are
foundational, because every story needs them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module (one test binary per crate), or doctests;
  no `#[cfg(test)]` in `src/`. Tests that capture telemetry with `testkit::telemetry::capture` are
  in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry
  an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included (`source-rules`).
- **Coverage:** every platform reaches 100 % on its own; a `?` whose error only a damaged index can
  cause is written with combinators; in generic code, one instantiation runs every path, and checks
  go in non-generic helpers; error paths have fixed tests, not only generated ones; run
  `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

No setup: the feature adds no crate, dependency, or store (plan, Constitution Check rows 3, 5, 6).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The address types and settings in `domain`, and the index port's new queries with
their fake, conformance suite, and adapter

- [X] T001 [P] Write `crates/domain/tests/it/structure.rs` (registered in `crates/domain/tests/it/main.rs`) for `data-model.md` `Segment` (lengths, characters, four digits refused), `Token`, `Structure` (`Structure::parse` over every refusal of FR-004 as `InvalidValue::BadStructure` with its reason: no `{slug}`, `{slug}` not last, unknown or repeated token, `{month}` without `{year}`, `{day}` without `{month}`, empty or invalid literal, missing leading or trailing `/`, over 255 characters; the WordPress structures of SC-005 accepted), and `PerPage` (1–100).
- [X] T002 Implement T001 in `crates/domain/src/address.rs` (new, exported from `crates/domain/src/lib.rs`) and `crates/domain/src/address/structure.rs` (new), with `InvalidValue::{BadStructure, SameBase}` in `crates/domain/src/configuration/invalid.rs`, until T001 passes.
- [X] T003 [P] Write `crates/domain/tests/it/addresses.rs` for `data-model.md` `Address`, `AddressKey`, and `Target`: `written` under a base address with and without a path (research R3: unreserved bytes kept, others `%XX` upper-case, trailing `/`, home with no segment); `key` lowercases and composes; property tests that `written` parsed back (T005) gives the same key and that writing is canonical.
- [X] T004 [P] Write `crates/domain/tests/it/request_path.rs` for `RequestPath::parse` (contracts/library-api.md): every `data-model.md` `Malformed` case, query and fragment dropped, a path outside the base path, the 2,048-byte boundary refused before decoding, raw UTF-8 and lower-case hex accepted but not canonical, decomposed forms composed; `split_page` (`page/2/` split, `page/0/`, `page/01/`, `page/1000000/` and a non-number left whole, `page/1/` split as 1).
- [X] T005 Implement T003 and T004 in `crates/domain/src/address/{address,request}.rs` (new) until they pass.
- [X] T006 [P] Write contract tests in `crates/domain/tests/it/configuration.rs` for `SiteConfiguration::{permalinks, with_permalinks}`, `ContentType::{base, permalink}`, and `Taxonomy::base` (`data-model.md` `domain::configuration`): defaults of research R1; a configuration without the new settings keeps its fingerprint; changed settings change it; `Permalinks::new` refuses `{category}` outside posts and equal bases as `SameBase`.
- [X] T007 Implement T006 in `crates/domain/src/address/permalinks.rs` (new), `crates/domain/src/configuration/{site,fingerprint}.rs`, `crates/domain/src/content/kind.rs`, and `crates/domain/src/content/taxonomy.rs` until T006 passes.
- [X] T008 Add `ContentIndex::{by_address, between, by_author}` in `crates/application/src/index/ports.rs` (contracts/library-api.md), `data-model.md` `IndexBuild.permalinks`, `IndexedItem.address`, and `IndexedTerm.address`, and set `INDEX_SCHEMA_VERSION` = 5 (research R8); `rebuild_index` stores no address yet (`None`, and terms' addresses from `Permalinks::term`).
- [X] T009 [P] Extend `crates/application/tests/it/index_codec.rs` for record version 5: item and term addresses and the build's permalinks round-trip; an address record that is not a valid `Address`, or a target whose kind is undeclared, decodes to `IndexError::Damaged`; the version test uses 4 and 9.
- [X] T010 Implement T009 in `crates/application/src/index/codec.rs` until T009 passes.
- [X] T011 Implement `by_address`, `between`, and `by_author` in `FakeIndexStore` (`crates/testkit/src/fakes/index_store.rs`) by scanning, as the reference, with `Failure` cases as before; add `content::sample_permalinks()` in `crates/testkit/src/content.rs` (each WordPress structure of SC-005, custom bases, a hierarchical and a dated type).
- [X] T012 [P] Extend `crates/testkit/src/conformance/index_store.rs`: `by_address` for every stored key and for absent ones; `between` over generated ranges, kinds, and moments, newest first, in windows of 1, 2, and 7; `by_author` likewise; add broken fakes in `crates/testkit/tests/it/index_conformance.rs` (a range's end included, a hidden item in `by_author`, another kind's item in `between`, an address answered for a folded key the index did not store).
- [X] T013 Make T012 pass on `FakeIndexStore` (`crates/testkit/tests/it/index_conformance.rs`).
- [X] T014 Add the `addresses` and `author_items` tables of `data-model.md` "`adapter-index` tables" and the three queries in `crates/adapter-index/src/{tables,rebuild,reader}.rs` until the suite passes on `RedbIndex` in `crates/adapter-index/tests/it/conformance.rs`; `crates/adapter-index/tests/it/files.rs` reports version 4 as `Stale`.

**Checkpoint**: addresses and settings exist in `domain`; the index can store and answer them on
both stores.

---

## Phase 3: User Story 1 — Every item has one public address (Priority: P1) 🎯 MVP

**Goal**: Settings in `site.toml`; every item's canonical address computed, stored, and listed.

**Independent Test**: quickstart §1.

- [X] T015 [P] [US1] Write `crates/application/tests/it/permalink_config.rs` (registered in `crates/application/tests/it/main.rs`) for `validate_site` with `[permalinks]`, `types.<slug>.{base, permalink}`, and `taxonomies.<slug>.base` (research R1): valid settings; each `bad-structure`, `same-base`, and `invalid-value` problem of contracts/whisper-cli.md at its key with help; `permalink` on a hierarchical type as `unknown-setting`; and `crates/application/tests/it/configuration_docs.rs` for docs/guide/configuration.md's new rows.
- [X] T016 [US1] Implement T015 in `crates/application/src/configuration/{schema,validate}.rs` and `crates/application/src/configuration/problem.rs` (`ProblemCode::{BadStructure, SameBase}`), document the settings in docs/guide/configuration.md, and give the starter file in `crates/adapter-config/src/render.rs` a commented `[permalinks]` example that reads back equal, until T015 passes.
- [X] T017 [P] [US1] Extend `crates/domain/tests/it/addresses.rs` for `Permalinks::item` (contracts/library-api.md): every token, dates in the site's zone across a day boundary, `{category}` from the first listed category's full path or the default category, `{author}`, pages and hierarchical types by their ancestors' slugs under their base, dated types by their structure or `/<base>/{slug}/`, `None` for an undated draft under a date token and for no category; the WordPress structures of SC-005 give WordPress's addresses; non-Latin slugs percent-encoded.
- [X] T018 [US1] Implement T017 in `crates/domain/src/address/permalinks.rs` (`AddressContext`) until T017 passes.
- [X] T019 [P] [US1] Extend `crates/application/tests/it/index_rebuild.rs` and `crates/application/tests/it/content_list.rs`: the rebuild stores each item's address and each listing's in `addresses`; `list_content` gives each item's `ListedItem.address`; an index built with other permalinks is refused as `ListError::OtherConfiguration` (FR-011).
- [X] T020 [US1] Implement T019 in `crates/application/src/index/rebuild.rs` (each item's `AddressContext` from the checked set and terms), `crates/application/src/visibility/list.rs`, and `Visitors::address` in `crates/application/src/visibility.rs` until T019 passes; the rebuild span gains `addresses` (research R10).
- [X] T021 [P] [US1] Extend `crates/whisper/tests/it/content_list.rs` and `crates/whisper/tests/it/rebuild_index.rs`: the address column and JSON `address` (or `null`) of contracts/whisper-cli.md, schema 5 and `addresses` in the rebuild report, `other_configuration` (65) after a permalink change.
- [X] T022 [US1] Implement T021 in `crates/whisper/src/{content_list,rebuild_index}.rs` until T021 passes.

**Checkpoint**: every item has its address, stored and listed.

---

## Phase 4: User Story 2 — Resolving a request address to content (Priority: P1)

**Goal**: `Visitors::resolve` for items: found, redirect, or not found, hidden as missing.

**Independent Test**: quickstart §2.

- [X] T023 [P] [US2] Write `crates/application/tests/it/resolve.rs` (registered in `crates/application/tests/it/main.rs`) for `Visitors::resolve` over the fake, each request parsed with `RequestPath::parse` (contracts/library-api.md, research R5 steps 3 and 6): a visible item found; a draft, a scheduled item before its date, a private item, and a page below a hidden page not found, equal to an unknown address; case, encoding, composed form, and missing trailing `/` redirected to the canonical address; equal answers for equal index, moment, and request.
- [X] T024 [US2] Implement T023 in `crates/application/src/visibility/resolve.rs` (new) and `crates/application/src/visibility.rs` until T023 passes.
- [X] T025 [P] [US2] Write the reference model in `crates/testkit/src/resolution.rs` (new: every address a site's files and settings give, and the resolution of any request at any moment, computed from the items without the index) and `crates/application/tests/it/resolve_reference.rs`: for generated sites, settings, and moments, every canonical address and generated non-canonical and malformed requests resolve as the model says (SC-002).
- [X] T026 [US2] Make T025 pass for item addresses on `FakeIndexStore`, and on `RedbIndex` in `crates/adapter-index/tests/it/resolve.rs` (new, registered).

**Checkpoint**: item addresses resolve as the model says, on both stores.

---

## Phase 5: User Story 3 — Addresses that cannot collide (Priority: P2)

**Goal**: `check_content` reports collisions and reserved shapes before publishing.

**Independent Test**: quickstart §3.

- [X] T027 [P] [US3] Extend `crates/domain/tests/it/addresses.rs` for `Permalinks::reserved` (research R7): the shapes of date archives under each listing and date base, of author archives, of numbered pages, and addresses under a taxonomy's or the author base, each reserved whether or not the archive exists; property test that a valid item's address is not reserved unless its slug or literal makes it so.
- [X] T028 [US3] Implement T027 in `crates/domain/src/address/permalinks.rs` until T027 passes.
- [X] T029 [P] [US3] Extend the defect catalogue `crates/application/tests/it/content_validate.rs` and `crates/application/tests/it/content_check.rs` (SC-003): `address-collision` between two items of different kinds, between items differing only in case or composed form, between an item and a term archive, and between an item and a type's listing, at both files; `reserved-address` for a page `author`, a page `page/2`, a page `2026`, and a post whose slug makes `/2026/12/`; `no-address` for a post without a category under `{category}`; sites without them report none; and `crates/application/tests/it/content_docs.rs` for docs/guide/content.md's new problems.
- [X] T030 [US3] Implement T029 in `crates/application/src/content/addresses.rs` (new) and `crates/application/src/content/check.rs`, with `ProblemCode::{AddressCollision, ReservedAddress, NoAddress}`, and document them in docs/guide/content.md, until T029 passes.
- [X] T031 [P] [US3] Extend `crates/whisper/tests/it/validate_content.rs`: each new problem in human and JSON output, alike in TOML and YAML front matter; `rebuild-index` refuses a site with one (78).

**Checkpoint**: collisions are found at validation; the rebuild refuses them.

---

## Phase 6: User Story 4 — Archive and listing addresses (Priority: P2)

**Goal**: Term, date, and author archives, listings, and numbered pages resolve.

**Independent Test**: quickstart §4.

- [X] T032 [P] [US4] Extend `crates/domain/tests/it/addresses.rs` for `Permalinks::{term, listing, target, shape}`: term archives under each taxonomy's base and path; the posts' listing at home and each type's at `/<base>/`; date archives under each listing and date base, with invalid dates (`/2026/13/`, `/2026/02/30/`) not a shape; author archives; numbered pages of each.
- [X] T033 [US4] Implement T032 in `crates/domain/src/address/permalinks.rs` until T032 passes.
- [X] T034 [P] [US4] Extend `crates/application/tests/it/resolve.rs` (research R5 steps 2–5, FR-009d): a term archive found while its term exists, also with no visible item; an unknown term not found; date and author archives found only with a visible item; a listing found only with a visible item; numbered pages found up to the last page of visible items and not beyond; `page/1/` redirected to the listing's address.
- [X] T035 [US4] Implement T034 in `crates/application/src/visibility/resolve.rs` until T034 passes.
- [X] T036 [US4] Extend the reference model and `crates/application/tests/it/resolve_reference.rs` and `crates/adapter-index/tests/it/resolve.rs` to every target and numbered page, until they pass on both stores (SC-002).
- [X] T037 [US4] Extend `crates/whisper/tests/it/index_equivalence.rs` so the snapshot covers `addresses` and `author_items`, and `snapshot` in `crates/application/src/index/snapshot.rs` includes them.

**Checkpoint**: every address WordPress has resolves as the model says.

---

## Phase 7: User Story 5 — Seeing and testing addresses from the command line (Priority: P3)

**Goal**: `whisper address resolve`, in human and JSON form.

**Independent Test**: quickstart §5.

- [X] T038 [P] [US5] Write `crates/application/tests/it/address_report.rs` (registered) for `resolve_address` (contracts/library-api.md: each outcome; refusals for another commit, time zone, or configuration, no index, stale, damaged, in use) and `crates/application/tests/index_telemetry.rs` for the span `whisper.address.resolve` with `outcome` and `target` only, never the address, a malformed request reported `malformed` without any index read (a fake that fails every read), and the rebuild span's `addresses` field (research R10).
- [X] T039 [US5] Implement `resolve_address` and `AddressReport` in `crates/application/src/visibility/resolve.rs` until T038 passes.
- [X] T040 [P] [US5] Write `docs/schemas/address-resolution.schema.json` and `crates/whisper/tests/it/address_resolve.rs` (registered in `crates/whisper/tests/it/main.rs`): the human and JSON outputs of contracts/whisper-cli.md for every target and outcome, every JSON output checked against the schema's required keys and types, full addresses and paths, `--at`, and every refusal with its exit status.
- [X] T041 [US5] Implement `whisper address resolve` in `crates/whisper/src/address_resolve.rs` (new), `crates/whisper/src/cli.rs` (`Command::Address`, name `address-resolve`), and `crates/whisper/src/main.rs` until T040 passes.

**Checkpoint**: every story works on its own.

---

## Phase 8: Verification & Cross-Cutting Concerns

- [X] T042 [P] Extend `crates/whisper/tests/it/index_timing.rs` (research R11): on 10,000 items over posts, pages, and two custom types with 500 terms, every kind of address (item, term, date, author, listing, numbered page, redirected, not found, malformed) resolved within SC-001's bound in release; the rebuild with addresses within 110 % of one without (SC-004).
- [X] T043 [P] Update `docs/guide/content.md`, `docs/guide/configuration.md` (a table of WordPress settings and their structures, FR-013), `docs/guide/usage.md` (`whisper address resolve`, the address in `content list`, the rebuild report), `docs/contributing/observability.md` (the span and the rebuild field), `docs/changelog.md`, and `README.md`.
- [X] T044 [P] Update `docs/arc42/` as plan row 22 lists: 05, 06, 08, 09 (AD-056, AD-057 and their index rows), 10, 11 (TD-28), and 12; run `cargo make check-diagrams`.
- [X] T045 Run every section of `specs/014-permalinks-url-resolution/quickstart.md` on macOS and record the results in `specs/014-permalinks-url-resolution/progress.md` Notes.
- [X] T046 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Foundational (T001–T014)** first: T001–T002 before T003–T007; T005 before T007; T007 before
  T008; T008 before T009–T014; T011 before T012–T013; T013 before T014.
- **US1 (T015–T022)** needs the foundation. T015–T016 before T019–T022; T017–T018 before T019.
- **US2 (T023–T026)** needs US1's stored addresses (T020).
- **US3 (T027–T031)** needs US1's `Permalinks::item` (T018) only.
- **US4 (T032–T037)** needs US2's resolution (T024; shared file
  `crates/application/src/visibility/resolve.rs`) and the reference model (T025).
- **US5 (T038–T041)** needs US2 and US4 for every outcome.
- **Verification (T042–T046)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: Foundational

```text
T001 structures    ┐
T006 settings      ┘ in parallel, then T002
T003 addresses     ┐
T004 requests      ┘ in parallel after T002, then T005, T007
T009 codec         ┐
T012 suite         ┘ in parallel after T008 and T011, then T010, T013, T014
```

User Story 1: T015, T017, T019, and T021 in parallel. User Story 3: T027 and T029 in parallel.
User Story 5: T038 and T040 in parallel.

## Implementation Strategy

1. Foundational and US1: settings, item addresses, stored and listed (MVP).
2. US2: item resolution, with the reference model.
3. US3: collisions and reserved shapes at validation.
4. US4: archives, listings, and numbered pages.
5. US5: the command.
6. Verification, then the full guardrail run on macOS, Linux, and Windows clippy.
