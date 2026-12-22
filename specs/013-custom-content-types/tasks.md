---

description: "Tasks for feature 013: Custom content types and fields"
---

# Tasks: Custom Content Types and Fields

**Input**: Design documents from `/specs/013-custom-content-types/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US5 in spec.md): US1, US2, and US3 (P1), US4
(P2), US5 (P3). The kind model (`TypeSlug`, `ContentKind`, `ContentTypes`), the shapes carrying
their kind, and the kind-generic index port are foundational, because every story needs them.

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
  cause is written with combinators; in generic code, one instantiation runs every path; error
  paths have fixed tests, not only generated ones; run `cargo llvm-cov clean --workspace` before
  measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

No setup: the feature adds no crate, dependency, or store (plan, Constitution Check rows 3, 5, 6).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Kinds named by slug, the site's registry of kinds, the shapes carrying their kind, and
the kind-generic index port with its fake, conformance suite, and adapter

- [X] T001 [P] Write `crates/domain/tests/it/content_types.rs` (registered in `crates/domain/tests/it/main.rs`) for `data-model.md` `TypeSlug` (ASCII only, 1–32 bytes, hyphen rules, `is_reserved`), `ContentKind` (`folder`, `name`, order posts, pages, then by slug; `Copy`), and `ContentType` and `ContentTypes` without fields (`Default`, `get`, `kind_of`, `kinds` order, `is_hierarchical`, `TooMany` beyond `ContentTypes.MAX_DECLARED`, `Reserved`).
- [X] T002 Implement T001 in `crates/domain/src/content/kind.rs` (new, exported from `crates/domain/src/content.rs`) and change `ContentKind` in `crates/domain/src/content/id.rs` (research R2: remove `ALL`, `from_folder`, and `From<ContentKind> for ItemKind`), with the new `InvalidValue` variants of `data-model.md` `domain::configuration` in `crates/domain/src/configuration/invalid.rs`, until T001 passes.
- [X] T003 Change `Post::new` and `Page::new` in `crates/domain/src/content/item.rs` to take their kind and add `ContentItem::item_kind` (research R4, R12; `InvalidValue::WrongShape`), with contract tests in `crates/domain/tests/it/content_values.rs`; make `ContentSet` in `crates/domain/src/content/set.rs` check slugs, parents, cycles, and depth per kind, with tests in `crates/domain/tests/it/content_set.rs` (two kinds of one shape never conflict); update every caller in every crate (`ContentKind::ALL` → the site's kinds, `from_folder` → `ContentTypes::kind_of`) until the workspace's tests pass.
- [X] T004 [P] Write contract tests in `crates/domain/tests/it/configuration.rs` for `SiteConfiguration::{content_types, with_content_types}` (`data-model.md` `domain::configuration`): a configuration without types and fields keeps its fingerprint; types change it whatever their order; a type slug equal to a taxonomy's is `Reserved`; a taxonomy whose `kinds` names an undeclared kind is `UnknownKind`.
- [X] T005 Implement T004 in `crates/domain/src/configuration/site.rs` and `crates/domain/src/configuration/fingerprint.rs`, and let `Taxonomy.kinds` name custom kinds (`crates/domain/src/content/taxonomy.rs`), until T004 passes.
- [X] T006 Make the `ContentIndex` port kind-generic in `crates/application/src/index/ports.rs` (research R9; contracts/library-api.md: `by_slug`, `newest_first`, `children`, `visible`, `filtered` with a `kind`), set `INDEX_SCHEMA_VERSION` = 4, and add `data-model.md` `IndexBuild.types`, `IndexBuild.custom`, and `IndexedTerm.custom`; update `Visitors`, `snapshot`, `rebuild_index`, `list_content`, and `list_terms` to pass `ContentKind::Post` or `Page` where they asked for posts or pages, so behavior is unchanged. `FakeIndexStore` and `RedbIndex` follow in T009 and T012; until then only `domain` and `application` are built and tested.
- [X] T007 [P] Extend `crates/application/tests/it/index_codec.rs` for record version 4 (research R11): the kind written by folder name round-trips for posts, pages, and custom kinds of both shapes; a record whose kind is undeclared in the build, or of the wrong shape, decodes to `IndexError::Damaged`; the build record round-trips `types` and `custom`; the version test uses 3 and 9.
- [X] T008 Implement T007 in `crates/application/src/index/codec.rs` until T007 passes.
- [X] T009 Change `FakeIndexStore` in `crates/testkit/src/fakes/index_store.rs` to the kind-generic port, by scanning, as the reference; add `content::sample_types()` and `sample_custom_items()` in `crates/testkit/src/content.rs` (a dated and a hierarchical custom type, items in every status) (contracts/library-api.md `testkit`).
- [X] T010 [P] Extend `crates/testkit/src/conformance/index_store.rs` so every existing query runs for posts, pages, and the custom kinds of `sample_types()`, against the reference, at every moment of `moments()`, in windows of 1, 2, and 7; add broken fakes in `crates/testkit/tests/it/index_conformance.rs` (a custom kind's items answered for another kind, a wrong-shape kind answered, a custom hierarchical item visible under a hidden parent).
- [X] T011 Make T010 pass on `FakeIndexStore` (`crates/testkit/tests/it/index_conformance.rs`, the generated-posts proptest extended with custom kinds).
- [X] T012 Re-key the tables of `data-model.md` "`adapter-index` tables" by kind name (`items`, `slugs`, `by_date`, `sticky`, `kind_order`, `archive`, `schedule`) in `crates/adapter-index/src/{tables,rebuild,reader}.rs` until the suite passes on `RedbIndex` in `crates/adapter-index/tests/it/conformance.rs`; `crates/adapter-index/tests/it/files.rs` reports version 3 as `Stale`.

**Checkpoint**: kinds are named by slug; every existing query answers any kind, on both stores.

---

## Phase 3: User Story 1 — Declaring a custom content type (Priority: P1) 🎯 MVP

**Goal**: `[types.<slug>]` in `site.toml`, items in `content/<slug>/`, checked as posts and pages.

**Independent Test**: `whisper validate`, `rebuild-index`, and `content list` on a site with a
dated and a hierarchical type (quickstart §1).

- [X] T013 [P] [US1] Write `crates/application/tests/it/type_config.rs` (registered in `crates/application/tests/it/main.rs`) for `validate_site` with `[types]` (research R1): a valid dated and hierarchical type; `name` missing; `hierarchical` not a boolean; a reserved slug (`posts`, `pages`, `taxonomies`, a taxonomy's slug) as `reserved-name`; a non-ASCII, upper-case, or too long slug; more than 32; a taxonomy `kinds` naming the type; each problem at its key with help; and `crates/application/tests/it/configuration_docs.rs` for docs/guide/configuration.md's `types` rows.
- [X] T014 [US1] Implement T013 in `crates/application/src/configuration/{schema,validate}.rs` (`TYPE_SCHEMA`) and docs/guide/configuration.md until T013 passes; give the starter file in `crates/adapter-config/src/render.rs` a commented `[types.recipes]` example, and render a site's own types so they read back equal.
- [X] T015 [P] [US1] Extend `crates/application/tests/it/content_check.rs` and the defect catalogue `crates/application/tests/it/content_validate.rs`: items of a dated and a hierarchical custom type check as posts and pages do (dates, status, `sticky` on a hierarchical type and `parent` on a dated one as `field-of-other-kind` naming the shape, duplicate slugs within a kind only, parents and cycles within a kind, depth); `content/events/` with no declared type as `unexpected-file` with the closest type as help (research R7); a declared type with no folder is valid.
- [X] T016 [US1] Implement T015 in `crates/application/src/content/{check,validate}.rs` (`validate_content_file` and `check_content` take `types`) until T015 passes; update `crates/whisper/src/validate.rs`.
- [X] T017 [P] [US1] Extend `crates/application/tests/it/index_rebuild.rs` and `crates/whisper/tests/it/rebuild_index.rs`: custom items are put and counted per kind, the build records the types, the report names each type's count and `schema_version` 4 (contracts/whisper-cli.md); `crates/application/tests/it/content_list.rs` and `crates/whisper/tests/it/content_list.rs` for custom kinds after pages, `data-model.md` `ListedItem.kind`, and `--type` (an undeclared kind is a bad option, 2); and `crates/application/tests/it/taxonomy_list.rs` and `crates/whisper/tests/it/taxonomy_list.rs` for each term's counts of custom kinds (`data-model.md` `IndexedTerm.custom`, contracts/whisper-cli.md `taxonomy list`).
- [X] T018 [US1] Implement T017 in `crates/application/src/index/rebuild.rs`, `crates/application/src/visibility/list.rs` (`data-model.md` `ListedItem.kind`; `ListError::OtherConfiguration` replacing `OtherTaxonomies`), `crates/application/src/visibility/terms.rs` (custom counts), `crates/whisper/src/{rebuild_index,content_list,taxonomy_list,cli}.rs` until T017 passes.
- [X] T019 [P] [US1] Extend `crates/whisper/tests/it/validate_content.rs` with a site holding custom types: valid, then each new problem of the US1 rows of contracts/whisper-cli.md in the human and JSON reports.

**Checkpoint**: custom types are declared, checked, indexed, and listed.

---

## Phase 4: User Story 2 — Typed custom fields with validation rules (Priority: P1)

**Goal**: `[fields.<kind>.<name>]` declarations and `fields` in front matter, every rule checked.

**Independent Test**: A defect catalogue of declarations and values in TOML and YAML (SC-001).

- [X] T020 [P] [US2] Write `crates/domain/tests/it/fields.rs` for `data-model.md` `FieldName`, `FieldType`, `FieldRules`, and `FieldDeclaration::new` (every refused declaration of research R6), and `FieldDeclaration::check` over every `FieldType`, with and without `list`, and every rule; property tests that every default `new` accepts passes `check`, and that the order of values of one declaration is total and agrees with equality.
- [X] T021 [P] [US2] Write `crates/domain/tests/it/field_values.rs` for `data-model.md` `FieldValue`, `Decimal` (finite only, total order), `FieldText`, `Fields`, `ContentType::{check_fields, complete, field, queryable}` (unknown and missing fields in name order; `complete` never changes a written value; queryable numbering in declaration order), `TooManyQueryable`, and `ContentItem::with_fields`.
- [X] T022 [US2] Implement T020 and T021 in `crates/domain/src/content/field.rs` and `crates/domain/src/content/value.rs` (new), and `Details.fields` in `crates/domain/src/content/item.rs`; update every `Details` literal until the workspace's tests pass.
- [X] T023 [P] [US2] Write `crates/domain/tests/it/content_set.rs` cases for references (`Conflict::UnknownReference`, `Conflict::ReferenceKind`; a reference to a hidden item is valid).
- [X] T024 [US2] Implement T023 in `crates/domain/src/content/set.rs` until T023 passes.
- [X] T025 [P] [US2] Extend `crates/application/tests/it/type_config.rs` for `[fields]` (`FIELD_SCHEMA`): every setting of `data-model.md` `FieldDeclaration`, an unknown kind, an unknown type, a rule the type does not have as `unknown-setting`, `min` above `max`, a refused default, `required` with `default`, `queryable` on `long_text`, `address`, or `media`, more than 64 fields or 8 queryable, an invalid field name; each problem at its key with help; and the docs test for docs/guide/configuration.md's field tables.
- [X] T026 [US2] Implement T025 in `crates/application/src/configuration/{schema,validate}.rs` and docs/guide/configuration.md until T025 passes; render declared fields in `crates/adapter-config/src/render.rs`.
- [X] T027 [P] [US2] Write `crates/application/tests/it/field_check.rs` (registered in `crates/application/tests/it/main.rs`), with the same files in `crates/adapter-config/tests/it/content_defects.rs` in TOML and YAML, for `fields` in front matter: each value of each type valid; wrong types; values each rule refuses; an unknown field with the closest declared one; a custom field written at the top level, with help to move it under `fields`; `fields` not a table; a missing required field; an empty list as no value; each problem at its line, column, and `fields.<name>`; and site-wide references through `check_content` (`unknown-reference`, `wrong-kind`).
- [X] T028 [US2] Implement T027 in `crates/application/src/content/fields.rs` (new), `crates/application/src/content/{schema,validate,check}.rs` (`POST_SCHEMA` and `PAGE_SCHEMA` gain `fields`; the `unknown-reference` code) until T027 passes; `crates/application/tests/it/content_docs.rs` checks docs/guide/content.md's post and page tables.
- [X] T029 [P] [US2] Extend `crates/adapter-config/tests/it/render.rs`: an item with every field type renders in TOML and YAML and parses back to the same `Fields`, defaults never added.
- [X] T030 [US2] Implement T029 in `crates/adapter-config/src/render.rs` until T029 passes.

**Checkpoint**: fields are declared and checked; every problem is reported at its place.

---

## Phase 5: User Story 3 — Custom types in the index and in visitors' answers (Priority: P1)

**Goal**: Fields in the index; custom items in every visitor answer, exactly as posts and pages.

**Independent Test**: `Visitors` over the fake and `RedbIndex` at fixed moments, compared with a
reference (SC-004).

- [X] T031 [P] [US3] Extend `crates/application/tests/it/index_codec.rs`: fields of every type round-trip; a field the build's declarations do not have, a value they refuse, or fields out of name order decode to `IndexError::Damaged`; dates of fields decoded in the index's time zone.
- [X] T032 [US3] Implement T031 in `crates/application/src/index/codec.rs` until T031 passes.
- [X] T033 [P] [US3] Extend `crates/application/tests/it/visibility.rs` for `Visitors::{items, item_by_slug, fields}`: a dated custom kind newest first with sticky items first in its main listing, a hierarchical one by path and parent, a custom item in a custom taxonomy's archive after posts, `fields` with defaults applied, `None` for hidden items.
- [X] T034 [US3] Implement T033 in `crates/application/src/visibility.rs` until T033 passes.
- [X] T035 [P] [US3] Extend `crates/application/tests/it/index_snapshot.rs` and `crates/application/src/index/snapshot.rs` with every kind's listings and items with fields at each moment, so `crates/whisper/tests/it/index_equivalence.rs` covers them (FR-008); give that test's site a dated and a hierarchical type with fields.

**Checkpoint**: custom items answer as posts and pages do, with their fields.

---

## Phase 6: User Story 4 — Filtering and sorting by custom fields (Priority: P2)

**Goal**: `Visitors::query` over queryable fields, checked, answered by one range scan.

**Independent Test**: Queries over the fake and `RedbIndex` against a reference, and every refusal.

- [X] T036 [P] [US4] Write `crates/application/tests/it/field_query.rs` (registered in `crates/application/tests/it/main.rs`) for `Visitors::query` and `QueryError` (research R10): every refusal of `data-model.md` `QueryError` naming the field; a checked query answered as the fake's reference.
- [X] T037 [US4] Add `data-model.md` `FieldQuery`, `Condition`, `Test`, `Direction`, and `ContentIndex::query` in `crates/application/src/index/query.rs` (new) and `crates/application/src/index/ports.rs`, and `Visitors::query` in `crates/application/src/visibility.rs`; implement `query` in `FakeIndexStore` by scanning, until T036 passes.
- [X] T038 [P] [US4] Extend `crates/testkit/src/conformance/index_store.rs` with `query` against a reference over `sample_custom_items()` and generated items: equality, contains, ranges with open ends, up to 8 conditions, sorts both ways with items without a value last, ties in the kind's order, hidden items never, exact paging; add broken fakes in `crates/testkit/tests/it/index_conformance.rs` (no-value items first, a hidden match, a list element counted twice, a range exclusive at an end, ties out of order).
- [X] T039 [US4] Make T038 pass on `FakeIndexStore`, then implement the `field_values` table and `query` of research R8 in `crates/adapter-index/src/{tables,rebuild,reader}.rs` until the suite passes on `RedbIndex`.
- [X] T040 [US4] Extend `crates/application/src/index/snapshot.rs` and its test with, for each kind, the equality query of each queryable value and the sort by each queryable field both ways, at each moment (FR-008).

**Checkpoint**: filters and sorts answer what visitors see.

---

## Phase 7: User Story 5 — Seeing a site's types and their schemas (Priority: P3)

**Goal**: `whisper type list`, its JSON against a published schema.

**Independent Test**: The command on an indexed site, in both formats, and each refusal
(contracts/whisper-cli.md).

- [X] T041 [P] [US5] Write `crates/application/tests/it/type_list.rs` (registered in `crates/application/tests/it/main.rs`) for `list_types` (contracts/library-api.md: kinds in order, fields in declaration order, item counts, refusals for another commit, time zone, or configuration) and `crates/application/tests/index_telemetry.rs` for the span `whisper.type.list` and its fields, with no slugs, names, or values (research R14).
- [X] T042 [US5] Implement `list_types`, `TypeListing`, and `ListedType` in `crates/application/src/visibility/types.rs` (new) until T041 passes.
- [X] T043 [P] [US5] Write `docs/schemas/content-types.schema.json` (research R13) and `crates/whisper/tests/it/type_list.rs` (registered in `crates/whisper/tests/it/main.rs`): the human and JSON outputs of contracts/whisper-cli.md, every JSON output checked against the schema's required keys and types (SC-005), and every refusal with its exit status.
- [X] T044 [US5] Implement `whisper type list` in `crates/whisper/src/type_list.rs` (new), `crates/whisper/src/cli.rs`, and `crates/whisper/src/main.rs` until T043 passes.

**Checkpoint**: every story works on its own.

---

## Phase 8: Verification & Cross-Cutting Concerns

- [X] T045 [P] Extend `crates/whisper/tests/it/index_timing.rs`: 10,000 items in posts and three custom types with 10 fields each, 4 queryable; the first 20 of a kind, one item with fields, filters of up to 3 conditions, and sorts within SC-002's bound in release; the rebuild with fields within 125 % of the one without (SC-003).
- [X] T046 [P] Update `docs/guide/content.md` (custom types, folders, `fields`, field types and rules, references, every new problem), `docs/guide/configuration.md`, `docs/guide/usage.md` (`whisper type list`, `content list --type`, the rebuild report), `docs/contributing/observability.md` (the span), `docs/changelog.md`, and `README.md` (FR-013).
- [X] T047 [P] Update `docs/arc42/` as plan row 22 lists: 05, 06, 08, 09 (AD-054, AD-055 and their index rows), 11 (TD-26, TD-27), and 12; run `cargo make check-diagrams`.
- [X] T048 Run every section of `specs/013-custom-content-types/quickstart.md` on macOS and record the results in `specs/013-custom-content-types/progress.md` Notes.
- [X] T049 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Foundational (T001–T012)** first: T001–T002 before T003–T005; T003 before T006; T006 before
  T007–T012; T009 before T010–T011; T011 before T012.
- **US1 (T013–T019)** needs the foundation. T013–T014 before T015–T018.
- **US2 (T020–T030)** needs US1's declarations (T014) and checks (T016). T020–T022 before
  T023–T028.
- **US3 (T031–T035)** needs US2's fields (T022).
- **US4 (T036–T040)** needs US3's codec (T032) and `Visitors` changes (shared file
  `crates/application/src/visibility.rs`).
- **US5 (T041–T044)** needs US2's declarations only.
- **Verification (T045–T049)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: Foundational

```text
T001 kinds         ┐
T004 site values   ┘ in parallel, then T002, T003, T005
T007 codec         ┐
T010 suite         ┘ in parallel after T006 and T009, then T008, T011, T012
```

User Story 2: T020, T021, T025, and T027 in parallel. User Story 5: T041 and T043 in parallel.

## Implementation Strategy

1. Foundational and US1: custom types declared, checked, and indexed (MVP).
2. US2: fields declared and checked.
3. US3: fields indexed; custom items in every visitor answer, with the equivalence gate extended.
4. US4: queries on queryable fields.
5. US5: the command.
6. Verification, then the full guardrail run on macOS, Linux, and Windows clippy.
