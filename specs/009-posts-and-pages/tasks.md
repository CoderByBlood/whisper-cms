---

description: "Tasks for feature 009: Posts and pages"
---

# Tasks: Posts and Pages

**Input**: Design documents from `/specs/009-posts-and-pages/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US3 in spec.md): US1 and US2 (P1), US3 (P2).
The shared problem types, the schema walk, the ports, and their fakes are foundational.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US3)

## Path Conventions

- **Where tests live:** each crate's `tests/` directory or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry a
  file-level `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included (`source-rules`).
- **Coverage:** every path in shared code is reached by a test that runs on macOS, Windows, and
  Linux; in generic code, one instantiation runs every path; run `cargo llvm-cov clean --workspace`
  before measuring.
- **Both formats:** `application`'s tests have only the fake `FrontMatter`, so they check rules on
  document trees. Tests that need real TOML and YAML live in `crates/adapter-config/tests/`, and run
  every field and rule in both formats unless they are about one format's syntax (SC-002).
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`; the rule lives there and is
  not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies and guardrails

- [x] T001 Add `saphyr-parser` 0.4 and `unicode-normalization` 0.1 to `[workspace.dependencies]` in the root `Cargo.toml`, the first to `crates/adapter-config/Cargo.toml` and the second to `crates/domain/Cargo.toml` (research R1, R6).
- [x] T002 Run `cargo xtask check --only deny`, `--only audit`, `--only dependency-graph`, and `--only mobile` until they pass (no `deny.toml` change expected, plan Dependency Register), and add the dependency note on `saphyr-parser` and `arraydeque` to `docs/contributing/engineering-standards.md`.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The document tree, schema walk, problem types, ports, and fakes every story uses

- [x] T003 [P] Extend `crates/application/tests/configuration.rs` for `data-model.md` `configuration::Value` (`Nothing` and its kind name), `configuration::FieldKind` (`DateTime` and its names), the names of the new `configuration::ProblemCode`s, and `Invalid::new` keeping first-named file order for thousands of files (research R10).
- [x] T004 Implement T003 in `crates/application/src/configuration/{document,schema,problem}.rs`, with `Invalid::new` using a map, until T003 passes.
- [x] T005 Move the schema walk from `crates/application/src/configuration/validate.rs` to `crates/application/src/configuration/walk.rs`, giving it the noun to use in messages ("setting" or "field") (research R10); every existing configuration and policy test passes unchanged.
- [x] T006 Define the ports `FrontMatter` and `ContentFiles` with `ContentEntry` and `FrontMatterFormat` (contracts/library-api.md, data-model.md `ContentEntry`, `FrontMatterFormat`) in `crates/application/src/content.rs` and `crates/application/src/content/ports.rs`; `FrontMatter::render` is added by T020.
- [x] T007 [P] Write the conformance suite `crates/testkit/src/conformance/content_files.rs` and the fake `crates/testkit/src/fakes/content_files.rs` (entries of each kind, unreadable entries, a read limit, a root that is missing, a file, or a link), and run the suite against the fake, and against fakes that break each rule, in `crates/testkit/tests/content_conformance.rs`.
- [x] T008 [P] Write the conformance suite `crates/testkit/src/conformance/front_matter.rs` for `parse` and the fake `crates/testkit/src/fakes/front_matter.rs` (documents registered by text, as the fake configuration files do; the suite is given the texts to use, so it runs against both), and run the suite as in T007.

**Checkpoint**: shared types, ports, and fakes ready; existing behavior unchanged.

---

## Phase 3: User Story 1 — Write a post as a Markdown file (Priority: P1) 🎯 MVP

**Goal**: a content file in either format becomes an item with exactly its values and defaults.

**Independent Test**: a post with every field and one with only the required fields become posts with the expected values; the same post in TOML and YAML is equal.

### Tests for User Story 1 ⚠️

- [x] T009 [P] [US1] Write `crates/domain/tests/content_values.rs` and doctests for `data-model.md` `ContentKind`, `ContentPath`, `ContentId`, `ContentTitle`, `Slug` (scripts with marks, composed form, default from a file name, suggestions), `ContentStatus`, `Excerpt`, and `FeaturedImage`, and property tests in `crates/domain/tests/content_properties.rs` (every suggestion is a valid slug; printed forms parse to equal values).
- [x] T010 [P] [US1] Write `crates/domain/tests/content_dates.rs` for `data-model.md` `WrittenDate` (every TOML form, refused forms), `ContentDate` (instants in several zones, a missing and a repeated local time, a day that starts after midnight), `Dates`, `Post` (a published post needs a date), `Page`, `Details`, and `ContentItem` (`id`, `owner`).
- [x] T011 [P] [US1] Write `crates/application/tests/content_split.rs` for `split` (research R4): both delimiters, LF and CRLF, an empty body, a delimiter in the body, trailing spaces, the size limits at and just over their bound, encoding, byte-order mark, missing and unclosed blocks, and a property test that any bytes give a `Split` or a `SplitError` and that the parts make up the input.
- [x] T012 [P] [US1] Write `crates/adapter-config/tests/yaml.rs` for research R2: every row of its table, every refused construct with its position, 16 and 17 levels of nesting, block and quoted text, CRLF, an empty document, and a property test that arbitrary text never panics.
- [x] T013 [P] [US1] Write `crates/adapter-config/tests/content.rs`: the `front_matter` and `content_files` conformance suites against `DocumentFrontMatter` and `ContentDirectory`, links (where the platform allows making them), an unreadable folder, and a file at and just over the limit.
- [x] T014 [P] [US1] Write `crates/application/tests/content_validate.rs` for `validate_content_file` on valid files: every field and every default of posts and pages; the instant in the site's time zone; equality whatever the order of the fields. Write `crates/adapter-config/tests/content_items.rs` with the real parsers: the same from TOML and YAML files, equal whatever the spacing and comments, and equal between the formats.

### Implementation for User Story 1

- [x] T015 [US1] Implement `data-model.md` `ContentKind`, `ContentPath`, `ContentId`, `ContentTitle`, `Slug`, `ContentStatus`, `Excerpt`, and `FeaturedImage` in `crates/domain/src/content.rs` and `crates/domain/src/content/{id,slug,text,image}.rs`, with the `InvalidValue` additions of data-model.md in `crates/domain/src/configuration/invalid.rs`, until T009 passes.
- [x] T016 [US1] Implement `data-model.md` `WrittenDate`, `ContentDate`, `Dates.date`, `Dates.updated`, `Details.title`, `Details.slug`, `Details.status`, `Details.author`, `Details.dates`, `Details.excerpt`, `Details.featured_image`, `Post.path`, `Post.sticky`, the date rule of `Post`, `Page.path`, `Page.parent`, and `ContentItem` in `crates/domain/src/content/{date,item}.rs` (research R5) until T010 passes.
- [x] T017 [US1] Implement `split` and `SplitError` in `crates/application/src/content/split.rs` until T011 passes.
- [x] T018 [US1] Implement the YAML reader in `crates/adapter-config/src/yaml.rs` with an explicit stack (research R2), `DocumentFrontMatter` in `crates/adapter-config/src/front_matter.rs`, and `ContentDirectory` in `crates/adapter-config/src/content.rs`, until T012 and T013 pass.
- [x] T019 [US1] Implement `POST_SCHEMA`, `PAGE_SCHEMA`, and `CONTENT_SCHEMA_VERSION` in `crates/application/src/content/schema.rs` from the field table of `data-model.md` `application::content`, each summary stating the allowed values (FR-011), and `validate_content_file` with `ContentFile` in `crates/application/src/content/validate.rs`, until T014 passes.
- [x] T020 [US1] Write the tests for writing items (FR-017): `render` in the `front_matter` conformance suite `crates/testkit/src/conformance/front_matter.rs`, `write_content_file` in `crates/application/tests/content_validate.rs`, and property tests in `crates/adapter-config/tests/front_matter_properties.rs` that any item, with any text its rules allow, reads back equal in both formats and has equal values in both. Then add `FrontMatter::render`, its fake (which returns a text of its own and registers its document, so that `parse` reads it back), its implementation in `crates/adapter-config/src/front_matter.rs`, and `write_content_file` in `crates/application/src/content/write.rs` (research R11) until they pass.

**Checkpoint**: content files can be read and written without loss.

---

## Phase 4: User Story 2 — Get a precise error for every mistake (Priority: P1)

**Goal**: `whisper validate` reports every problem in the content at once.

**Independent Test**: a valid site passes; copies with one defect each fail with a message naming the defect, its place, and a fix.

### Tests for User Story 2 ⚠️

- [x] T021 [P] [US2] Extend `crates/application/tests/content_validate.rs` for every problem of one file, on document trees: code, field, expected, and help; three defects in one file; more than 50; statuses of later features; `sticky` on a page and `parent` on a post; no body text in any problem, and quoted text cut and escaped (FR-016). Write the defect catalogue `crates/adapter-config/tests/content_defects.rs` with the real parsers: one file per rule of FR-001 to FR-009 and FR-012 and per edge case that rejects one file, in both formats, each asserting the code, the field, the fix, and the line and column in the file (SC-002); and a property test that arbitrary bytes give an item or problems (SC-005).
- [x] T022 [P] [US2] Write `crates/domain/tests/content_set.rs` for `data-model.md` `ContentSet.check` and the `ContentConflict`s `DuplicateSlug` (posts), `DuplicatePath`, and `UnknownAuthor`: each given for every file concerned, enabled and disabled admins accepted, no author check without a policy, and the same result whatever the order of the items.
- [x] T023 [P] [US2] Write `crates/application/tests/content_check.rs` for `check_content` with the fakes: no `content` folder; `content`, `content/posts`, or `content/pages` being a file or a link; path order across files; valid items kept beside invalid ones; unexpected files and folders, links, unreadable files; dot names ignored; nothing read outside `content/` and nothing written (the fake's calls); and authors skipped without a policy.
- [x] T024 [P] [US2] Write `crates/application/tests/content_telemetry.rs` (research R12): the span with its outcome, one count per post and page by outcome, and no title, excerpt, body, author, or path in any label, span field, or event at INFO or above; extend `crates/application/tests/telemetry.rs` for the catalogue entry.
- [x] T025 [P] [US2] Write `crates/whisper/tests/validate_content.rs` (contracts/whisper-cli.md): valid and invalid sites in text and JSON, with settings and with `--site`; invalid configuration stops before content; a duplicate slug, two paths that differ only in composed form (where the file system allows both), and an unknown author, each in both formats (SC-002); policy and content problems together, with the last line naming both; exit statuses; `whisper policy validate` unchanged; files byte for byte the same afterwards.

### Implementation for User Story 2

- [x] T026 [US2] Complete the problems of `validate_content_file` in `crates/application/src/content/validate.rs` until T021 passes.
- [x] T027 [US2] Implement `data-model.md` `ContentSet` and `ContentConflict` for slugs, paths, and authors in `crates/domain/src/content/set.rs` until T022 passes.
- [x] T028 [US2] Implement `check_content` and `CheckedContent` in `crates/application/src/content/check.rs`, with conflicts placed at their field's line, and `CONTENT_ITEMS` in `crates/application/src/telemetry/catalogue.rs` with its row in `docs/contributing/observability.md`, until T023 and T024 pass.
- [x] T029 [US2] Extend `whisper validate` in `crates/whisper/src/validate.rs` (research R8) until T025 passes; update the expected reports of `crates/whisper/tests/validate.rs` only where contracts/whisper-cli.md changes them.

**Checkpoint**: authors and CI see every problem in one run.

---

## Phase 5: User Story 3 — Arrange pages in a hierarchy (Priority: P2)

**Goal**: pages know their ancestors, and a broken hierarchy is rejected.

**Independent Test**: a three-level set has the expected ancestors; a missing parent, a post as parent, and a loop are each rejected.

### Tests for User Story 3 ⚠️

- [x] T030 [P] [US3] Extend `crates/domain/tests/content_set.rs` for `ContentSet.ancestors` and the `ContentConflict`s `UnknownParent`, `PageCycle` (each page in the loop, none below it, a page that is its own parent), `PageTooDeep` (10 and 11 levels), and `DuplicateSlug` among pages with one parent; a parent whose file is invalid is not unknown; a chain of 10,000 pages is checked in one pass.
- [x] T031 [P] [US3] Extend `crates/application/tests/content_check.rs` and `crates/whisper/tests/validate_content.rs` with the hierarchy problems at the `parent` field's line, in both formats in the second (SC-002), the closest page suggested, and the loop shown.

### Implementation for User Story 3

- [x] T032 [US3] Implement the hierarchy rules and `ancestors` in `crates/domain/src/content/set.rs` (research R7), and their problems in `crates/application/src/content/check.rs`, until T030 and T031 pass.

**Checkpoint**: all user stories work.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [x] T033 [P] Write `crates/whisper/tests/content_timing.rs`: 10,000 files of 10 KB, posts and nested pages in both formats, checked within SC-003's bound without debug assertions, and within ten times it otherwise.
- [x] T034 [P] Write `docs/guide/content.md` (folders, identity, both formats with a complete example of each, the field tables, dates, hierarchy, limits, every problem code) and `crates/application/tests/content_docs.rs`, which checks that its tables match the schemas, summaries with allowed values included; `crates/adapter-config/tests/content_items.rs` checks that its examples are valid.
- [x] T035 [P] Update `docs/guide/usage.md` (`whisper validate`), `docs/changelog.md`, and `README.md`.
- [x] T036 [P] Update `docs/arc42/` as plan row 22 lists: 05, 06, 08, 09 (AD-050 and its index row), 11 (TD-22), and 12; run `cargo make check-diagrams`.
- [x] T037 Run every section of `specs/009-posts-and-pages/quickstart.md` on macOS and write a post from the complete example in `docs/guide/content.md`, changing only its text, author, and date (SC-001); record the results in `specs/009-posts-and-pages/progress.md` Notes.
- [x] T038 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Setup (T001–T002)** → **Foundational (T003–T008)** → user stories.
- **US1 (T009–T020)** first: the types and the reading of one file.
- **US2 (T021–T029)** needs US1.
- **US3 (T030–T032)** needs US1's `Page` and US2's `ContentSet` and `check_content`.
- **Polish (T033–T038)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: User Story 1

```text
T009 values   ┐
T010 dates    │
T011 split    ├─ in parallel (different files), then T015–T019 in order
T012 YAML     │
T013 adapters │
T014 items    ┘
```

User Story 2: T021–T025 in parallel. User Story 3: T030 and T031 in parallel.

## Implementation Strategy

1. Setup, Foundational, and US1: posts and pages can be read and written (MVP).
2. US2: `whisper validate` reports every mistake.
3. US3: the page hierarchy.
4. Polish, then the full guardrail run on macOS, Linux, and Windows clippy.
