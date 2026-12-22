---

description: "Tasks for feature 012: Taxonomies"
---

# Tasks: Taxonomies

**Input**: Design documents from `/specs/012-taxonomies/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US5 in spec.md): US1 and US2 (P1), US3 and
US4 (P2), US5 (P3). The taxonomy model, the site's `Taxonomies`, and the index's term records are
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
  cause is written with combinators; in generic code, one instantiation runs every path; run
  `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

No setup: the feature adds no crate, dependency, or store (plan, Constitution Check rows 3, 5, 6).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The taxonomy model, the site's declarations, the index's terms, and the fake and
conformance suite that every story builds on

- [X] T001 [P] Write `crates/domain/tests/it/taxonomy.rs` (registered in `crates/domain/tests/it/main.rs`) for `data-model.md` `TaxonomySlug`, `Taxonomy`, `Taxonomies` (the built-ins, `get`, `iter` order, `for_kind`, `default_category`, `ReservedTaxonomy` for `categories`, `tags`, and each name of `RESERVED_FIELDS`, `TooMany` beyond `Taxonomies.MAX_DECLARED`), `TermPath` (`new`, `parent`, `last`, `depth`, `is_within`, `TooDeep` beyond 10, composed form), `TermId` (order and display), `TermName`, `TermDescription`, and `Term`.
- [X] T002 Implement T001's types in `crates/domain/src/content/taxonomy.rs` and `crates/domain/src/content/term.rs` (declared and exported in `crates/domain/src/content.rs`), with the new `InvalidValue` variants of `data-model.md` `domain::configuration` in `crates/domain/src/configuration/invalid.rs`, until T001 passes.
- [X] T003 Add `data-model.md` `Details.terms` (`Assignments`) to `crates/domain/src/content/item.rs`, with contract tests in `crates/domain/tests/it/content_values.rs` (at most 100 references a taxonomy, no repeats, empty lists dropped); update every `Details` literal (`crates/adapter-config/src/content.rs`, `crates/testkit/src/content.rs`, `crates/application/src/content/validate.rs`, `crates/application/src/index/codec.rs`, tests) until the workspace's tests pass.
- [X] T004 [P] Write contract tests in `crates/domain/tests/it/configuration.rs` for `SiteConfiguration::taxonomies` and the fingerprint (`data-model.md` `domain::configuration`): a configuration without declarations keeps its fingerprint; declarations and the default category change it, whatever their order.
- [X] T005 Implement T004 in `crates/domain/src/configuration/site.rs` and `crates/domain/src/configuration/fingerprint.rs` until T004 passes; update the callers of `SiteConfiguration::new`.
- [X] T006 Add to `crates/application/src/index/ports.rs` `INDEX_SCHEMA_VERSION` = 3, `data-model.md` `IndexedItem.terms`, `IndexedTerm`, `IndexBuild.taxonomies`, `IndexRebuild::put_term`, and `ContentIndex::{terms, term, term_items, filtered_posts}` (contracts/library-api.md). `FakeIndexStore` and `RedbIndex` implement them in T009 and T012; until then only `domain` and `application` are built and tested.
- [X] T007 [P] Extend `crates/application/tests/it/index_codec.rs`: `terms` round-trip, and `encode_term`/`decode_term` round-trip as a property; an item record with unsorted, repeated, or invalid terms, or terms of a taxonomy not classifying its kind, decodes to `IndexError::Damaged`; the version test uses 2 and 9.
- [X] T008 Implement T007 in `crates/application/src/index/codec.rs` (`RECORD_VERSION` 3, `encode_term`, `decode_term`, research R5) until T007 passes.
- [X] T009 Extend `crates/testkit/src/content.rs` with `sample_taxonomies()`, `sample_indexed_terms()`, and terms on `sample_indexed_items()` (contracts/library-api.md `testkit`), and `FakeIndexStore` in `crates/testkit/src/fakes/index_store.rs` with `put_term` and the four queries, by scanning, as the reference.
- [X] T010 [P] Extend `crates/testkit/src/conformance/index_store.rs` with `terms`, `term`, `term_items`, and `filtered_posts` against a reference computed from every item and term, at every moment of `moments()`, in windows of 1, 2, and 7, each with its own verdict; add a broken fake per rule in `crates/testkit/tests/it/index_conformance.rs` (descendants left out, hidden included, an item twice, filter as "any", pages in date order, `terms` out of path order).
- [X] T011 Make T010 pass on `FakeIndexStore` (`crates/testkit/tests/it/index_conformance.rs`, with the generated-posts proptest extended with terms).
- [X] T012 Implement the `TERMS` and `ARCHIVE` tables of `data-model.md` "Index tables" in `crates/adapter-index/src/{tables,rebuild,reader}.rs` (research R5: expansion to ancestors at rebuild, `Never` items left out, filter scanning the term with the fewest items) until the suite passes on `RedbIndex` in `crates/adapter-index/tests/it/conformance.rs`; `crates/adapter-index/tests/it/files.rs` reports versions 1 and 2 as `Stale`.

**Checkpoint**: the model, the declarations, and the index answer every term query on both stores.

---

## Phase 3: User Story 1 — Filing posts under categories and tags (Priority: P1) 🎯 MVP

**Goal**: Categories and tags in front matter, term files, and every problem reported at its place.

**Independent Test**: `whisper validate` and `whisper rebuild-index` on a site with term files and
posts using them; a defect catalogue covers every rule (SC-001).

- [X] T013 [P] [US1] Write `crates/domain/tests/it/term_set.rs` for `TermSet::check` (contracts/library-api.md): every `data-model.md` `TermConflict` variant, bare-slug resolution, undefined flat terms named by their slug, the default category applied to posts without categories, `item_terms`, `holding` counting once; property tests that the result does not depend on input order.
- [X] T014 [US1] Implement `TermSet` and `TermConflict` in `crates/domain/src/content/terms.rs` until T013 passes.
- [X] T015 [P] [US1] Extend the defect catalogue `crates/application/tests/it/content_validate.rs` and `crates/adapter-config/tests/it/content_defects.rs` for term fields in TOML and YAML (research R3: not a list, not strings, invalid path, too deep, more than 100, repeated, a taxonomy not classifying the kind as `wrong-kind`, an unknown field with the closest taxonomy), and `crates/application/tests/it/content_docs.rs` for `categories` and `tags` in docs/guide/content.md's post table.
- [X] T016 [US1] Implement T015 in `crates/application/src/content/{schema,validate}.rs` (`POST_SCHEMA` gains `categories` and `tags`; `validate_content_file` takes `taxonomies`) and the front-matter rendering in `crates/adapter-config/src/render.rs`, until T015 passes.
- [X] T017 [P] [US1] Write `crates/application/tests/it/term_files.rs` for term files (research R2, `TERMS_SCHEMA`): syntax, unknown settings, missing `path` or `name`, invalid values, more than 10,000 terms, a file of an undeclared taxonomy, a folder or other file in `content/taxonomies/`, a nested path in a flat taxonomy; each problem at its line, column, and setting with help.
- [X] T018 [US1] Implement the term-file check in `crates/application/src/content/terms.rs`, reading each file through the existing `ConfigurationFiles::parse` port (TOML, with positions), until T017 passes. *Done differently:* term files are under `content/`, so they are read through `ContentFiles::read` and parsed through the `FrontMatter` port (`FrontMatter::parse` in TOML, with positions), as item files are; `ConfigurationFiles` reads only the configuration files.
- [X] T019 [P] [US1] Write site-wide tests in `crates/application/tests/it/content_check.rs`: `check_content` with `taxonomies` reports each `TermConflict` at its place (an item's field position; a definition's `path`; `site.toml`'s `site.default_category`), with "did you mean" help; `CheckedContent.terms` holds the resolved set; a site without taxonomies checks as before.
- [X] T020 [US1] Implement T019 in `crates/application/src/content/check.rs` (read `content/taxonomies/`, run `TermSet::check`, place its conflicts) until T019 passes; update `crates/whisper/src/validate.rs` to pass the site's taxonomies.
- [X] T021 [P] [US1] Extend `crates/application/tests/it/index_rebuild.rs` and `crates/whisper/tests/it/rebuild_index.rs`: every item is put with its resolved terms, every term with its counts, the build records the taxonomies, the report gives `terms` and `schema_version` 3 (contracts/whisper-cli.md).
- [X] T022 [US1] Implement T021 in `crates/application/src/index/rebuild.rs` (`rebuild_index` takes `taxonomies`) and `crates/whisper/src/rebuild_index.rs` until T021 passes.
- [X] T023 [P] [US1] Extend `crates/whisper/tests/it/validate_content.rs` with a site using categories, tags, and term files: valid, then one of each new problem in the human and JSON reports.

**Checkpoint**: authors classify posts; every problem is reported; the index holds terms.

---

## Phase 4: User Story 2 — Archives of a term (Priority: P1)

**Goal**: A term's visible items, descendants included, newest first, paged exactly.

**Independent Test**: `Visitors::archive` over the fake and `RedbIndex` at fixed moments (SC-004).

- [X] T024 [P] [US2] Extend `crates/application/tests/it/visibility.rs` for `Visitors::term` (by path, by unambiguous slug, `None` for an ambiguous slug or unknown term, found with only hidden items) and `Visitors::archive` (descendants once, hidden never, the scheduled post at its moment, pages by path, consecutive windows give every item once).
- [X] T025 [US2] Implement `Visitors::term` and `Visitors::archive` in `crates/application/src/visibility.rs` until T024 passes.
- [X] T026 [P] [US2] Extend `crates/application/tests/it/index_snapshot.rs` and `crates/application/src/index/snapshot.rs` with every term, and each term's items of each kind at each moment, so `crates/whisper/tests/it/index_equivalence.rs` covers them (SC-005); give that test's site categories and tags.

**Checkpoint**: archives answer what visitors see.

---

## Phase 5: User Story 3 — Custom taxonomies (Priority: P2)

**Goal**: Taxonomies declared in `site.toml`, used like the built-ins, on posts and pages.

**Independent Test**: Declarations validated with `whisper validate`; a page in a custom term's
archive.

- [X] T027 [P] [US3] Write `crates/application/tests/it/taxonomy_config.rs` for `validate_site` (research R1): a valid declaration; `name` and `kinds` missing; `hierarchical` not a boolean; an unknown kind; repeated kinds; a reserved slug (`reserved-name`); an invalid or too long slug; more than 32; `site.default_category` not a path; each problem at its key with help; and `crates/application/tests/it/configuration_docs.rs` for docs/guide/configuration.md's table.
- [X] T028 [US3] Implement T027 in `crates/application/src/configuration/{schema,validate}.rs` and docs/guide/configuration.md until T027 passes; give `init`'s starter file a commented example in `crates/application/src/configuration/init.rs`. *Done in* `crates/adapter-config/src/render.rs`, which renders the starter file; it also writes a site's own taxonomies and default category, so they read back equal.
- [X] T029 [P] [US3] Extend `crates/application/tests/it/content_validate.rs` and `crates/application/tests/it/visibility.rs` for a declared taxonomy: its field accepted on the kinds it classifies and `wrong-kind` on others; a hierarchical custom taxonomy's undefined term refused; a page in the archive of its term.
- [X] T030 [US3] Make T029 pass (the declared fields in `crates/application/src/content/validate.rs`).

**Checkpoint**: custom taxonomies work end to end.

---

## Phase 6: User Story 4 — Filtering by several terms (Priority: P2)

**Goal**: The visible posts having every one of up to 8 terms.

**Independent Test**: `Visitors::filtered` over the fake and `RedbIndex` against a reference.

- [X] T031 [P] [US4] Extend `crates/application/tests/it/visibility.rs` for `Visitors::filtered` (every term required, descendants counting, an unknown term gives an empty answer, more than 8 is `FilterError::TooManyTerms`, paging exact) and `Visitors::item_terms` (`None` for a hidden item, as for a missing one).
- [X] T032 [US4] Implement `Visitors::filtered`, `FilterError`, and `Visitors::item_terms` in `crates/application/src/visibility.rs` until T031 passes.
- [X] T033 [US4] Extend `crates/application/src/index/snapshot.rs` and its test with the filters of every pair of terms holding a common post at each moment (SC-005).

**Checkpoint**: filters answer what visitors see.

---

## Phase 7: User Story 5 — Seeing the terms of a site (Priority: P3)

**Goal**: `whisper taxonomy list`.

**Independent Test**: The command on an indexed site at fixed moments, in both formats, and each
refusal (contracts/whisper-cli.md).

- [X] T034 [P] [US5] Write `crates/application/tests/it/taxonomy_list.rs` for `list_terms` (contracts/library-api.md: counts total and visible, order, refusals for another commit, time zone, or taxonomies) and `crates/application/tests/index_telemetry.rs` for the span `whisper.taxonomy.list` and its fields, with no paths or names.
- [X] T035 [US5] Implement `list_terms`, `TermListing`, `ListedTaxonomy`, `ListedTerm`, and `ListError::OtherTaxonomies` in `crates/application/src/visibility/terms.rs` until T034 passes.
- [X] T036 [P] [US5] Write `crates/whisper/tests/it/taxonomy_list.rs` (registered in `crates/whisper/tests/it/main.rs`): the human and JSON outputs of contracts/whisper-cli.md, `--at`, `(no terms)`, `undefined`, and every refusal with its exit status.
- [X] T037 [US5] Implement `whisper taxonomy list` in `crates/whisper/src/taxonomy_list.rs`, `crates/whisper/src/cli.rs`, and `crates/whisper/src/main.rs` until T036 passes.

**Checkpoint**: every story works on its own.

---

## Phase 8: Verification & Cross-Cutting Concerns

- [X] T038 [P] Extend `crates/whisper/tests/it/index_timing.rs` (research R9): 500 terms, archives and filters of 2 and 3 terms within SC-002's bound in release, and the rebuild with taxonomies within 120 % of the one without (SC-003).
- [X] T039 [P] Update `docs/guide/content.md` (taxonomies, term files, term fields, the default category, every new problem), `docs/guide/configuration.md`, `docs/guide/usage.md` (`whisper taxonomy list`, the rebuild report), `docs/contributing/observability.md` (the span), `docs/changelog.md`, and `README.md` (FR-013).
- [X] T040 [P] Update `docs/arc42/` as plan row 22 lists: 05, 06, 08, 09 (AD-053 and its index row), 11 (TD-25), and 12; run `cargo make check-diagrams`.
- [X] T041 Run every section of `specs/012-taxonomies/quickstart.md` on macOS and record the results in `specs/012-taxonomies/progress.md` Notes.
- [X] T042 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Foundational (T001–T012)** first: T001–T002 before T003–T005; T006 before T007–T012; T009
  before T010–T011; T011 before T012.
- **US1 (T013–T023)** needs the foundation. T013–T014 before T019–T022; T015–T016 and T017–T018
  before T019–T020.
- **US2 (T024–T026)** needs US1's rebuild (T022).
- **US3 (T027–T030)** needs US1; independent of US2.
- **US4 (T031–T033)** needs US2's `Visitors` changes (shared file `crates/application/src/visibility.rs`).
- **US5 (T034–T037)** needs US1 only.
- **Verification (T038–T042)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: Foundational

```text
T001 taxonomy types  ┐
T004 site values     ┘ in parallel, then T002, T003, T005
T007 codec           ┐
T010 suite           ┘ in parallel after T006 and T009, then T008, T011, T012
```

User Story 1: T013, T015, and T017 in parallel. User Story 5: T034 and T036 in parallel.

## Implementation Strategy

1. Foundational and US1: classification checked and indexed (MVP).
2. US2: archives, with the equivalence gate extended.
3. US3 and US4: custom taxonomies and filters.
4. US5: the command.
5. Verification, then the full guardrail run on macOS, Linux, and Windows clippy.
