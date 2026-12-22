---

description: "Tasks for feature 016: Content rendering pipeline"
---

# Tasks: Content Rendering Pipeline

**Input**: Design documents from `/specs/016-content-rendering/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US5 in spec.md): US1, US2, and US3 (P1), US4
(P2), US5 (P3). The permitted list, the port with its fake and suite, and the new crate are
foundational: no Markdown may be rendered, even in US1, without the sanitizer behind it.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests;
  no `#[cfg(test)]` in `src/`. Tests that capture telemetry with `testkit::telemetry::capture` are
  in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry
  an `expect` with a reason.
- **Target `cfg`:** none in `domain`, `application`, and `adapter-markup`, tests included.
- **Coverage:** every platform reaches 100 % on its own; error paths have fixed tests, not only
  generated ones; run `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

- [X] T001 Create `crates/adapter-markup/` (`Cargo.toml`, `src/lib.rs`, `tests/it/main.rs`) with `comrak`, `ammonia`, and `html5ever` in the `[workspace.dependencies]` of `Cargo.toml` as the plan's Dependency Register says, and add the crate to `admin-client-crates`.
- [X] T002 Add the one-crate licence exception for `finl_unicode` to `deny.toml`, with its reason, and the `markup` category (`comrak`, `ammonia`, `html5ever`, `pulldown-cmark`, `markdown`) to `crates/xtask/banned-core-crates.toml`, with the case first in `crates/xtask/tests/`; name both, and the approved maintenance exceptions, in `docs/contributing/engineering-standards.md`; `cargo deny check` passes.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: What HTML and which addresses are permitted, how anchors are made, and the port every
renderer implements

- [X] T003 [P] Write `crates/domain/tests/it/html.rs` for `data-model.md` `ElementName`, `AttributeName`, `AddressUse`, and `PermittedHtml` (`PermittedHtml.elements`, `PermittedHtml.everywhere`): the whole built-in list; every refusal of research R8 with its reason; the maximum numbers; `permits_attribute` with values (`class` on `code`, `input` only as a disabled checkbox, footnotes); a property test that no set of additions permits a name that R8 refuses.
- [X] T004 Implement T003, `ElementName`, `AttributeName`, `PermittedHtml.elements`, and `PermittedHtml.everywhere` of `data-model.md`, in `crates/domain/src/html.rs` and `crates/domain/src/html/{names,permitted}.rs` (new, exported from `crates/domain/src/lib.rs`) until T003 passes.
- [X] T005 [P] Write `crates/domain/tests/it/links.rs` for `data-model.md` `LinkTarget` and `LinkError`: every row of research R6 for `AddressUse::Link` and `AddressUse::Load`, queries and anchors kept in `LinkTarget.suffix`, percent-encoding, composed form, `.` and `..`, leaving the folders, credentials, control characters; a property test that `LinkTarget::of` is total and that no accepted address has another scheme than FR-005 allows.
- [X] T006 Implement T005, with `data-model.md` `LinkTarget.path` and `LinkTarget.suffix`, in `crates/domain/src/content/link.rs` (new) until it passes.
- [X] T007 [P] Write `crates/domain/tests/it/anchors.rs` for `data-model.md` `Anchor` (research R7): equal, empty, accented, and non-Latin headings, composed form, hyphens at the ends, and numbering.
- [X] T008 Implement T007 in `crates/domain/src/html/anchor.rs` (new) until it passes.
- [X] T009 Define the port `ContentMarkup` and `data-model.md` `MarkupReport` (`MarkupReport.links`, `MarkupReport.refused`, `MarkupReport.excess`), `FoundLink` (`FoundLink.written`, `FoundLink.used`, `FoundLink.position`), `RefusedHtml` (`RefusedHtml.what`, `RefusedHtml.position`), `Excess`, and `LinkAnswer` in `crates/application/src/markup.rs` (new), and `OutlineEntry` (`OutlineEntry.level`, `OutlineEntry.anchor`) and `RenderedContent` (`RenderedContent.html`, `RenderedContent.outline`) in `crates/domain/src/html.rs`, with doctests.
- [X] T010 Write the `ContentMarkup` suite, one check for each of the nine rules of contracts/library-api.md, in `crates/testkit/src/conformance/markup.rs` (new), the fake `FakeMarkup` in `crates/testkit/src/fakes/markup.rs` (new), which reads a small line format of its own, and a broken fake for each rule in `crates/testkit/tests/it/markup_conformance.rs` (new).

**Checkpoint**: the rules and the port exist, and the fake passes the suite.

---

## Phase 3: User Story 1 — Markdown becomes the page's HTML (Priority: P1) 🎯 MVP

**Goal**: `adapter-markup` converts, finishes, and sanitizes a body.

**Independent Test**: quickstart §1.

- [X] T011 [P] [US1] Add the CommonMark 0.31.2 and GFM 0.29 examples with their source and licence to `crates/adapter-markup/tests/data/`, and write `crates/adapter-markup/tests/it/examples.rs` (SC-001, research R11): every example gives the published HTML after steps 2 and 3, or is in the list of differences with its reason; a listed example that does not differ fails the test.
- [X] T012 [P] [US1] Write `crates/adapter-markup/tests/it/markdown.rs` for every acceptance scenario of US1, footnotes, an empty body, Windows line endings, a NUL character, and a half-written tag that does not swallow the Markdown after it (research R4).
- [X] T013 [US1] Implement step 1 in `crates/adapter-markup/src/markdown.rs` and step 3 in `crates/adapter-markup/src/sanitize.rs` (`ammonia` built from `PermittedHtml`, with no setting on which it panics), and the type `Markdown` in `crates/adapter-markup/src/lib.rs`, until T011 and T012 pass.

**Checkpoint**: Markdown renders, sanitized.

---

## Phase 4: User Story 2 — Nothing in content can harm a visitor (Priority: P1)

**Goal**: Hostile bodies are made safe or refused, a site can permit more above the floor, and
unpermitted HTML is reported.

**Independent Test**: quickstart §2.

- [X] T014 [P] [US2] Write `crates/adapter-markup/tests/it/attacks.rs` (SC-002, research R11): a catalogue of at least 100 attacks (script, handlers, addresses with entities and control characters, `srcset`, `srcdoc`, mutation, SVG and MathML, raw-text elements, identifiers, tags that end a theme's element), and at least 10,000 generated bodies with generated additions; an independent reader checks every element, attribute, and address, that a second pass changes nothing, and that the result inside a theme's `<ul><li>` leaves the elements around it as they were.
- [X] T015 [P] [US2] Write `crates/adapter-markup/tests/it/limits.rs` for `data-model.md` `Excess` (research R3): each limit at its last accepted and first refused value, in Markdown and in HTML, with attribute values counted for the limit on text; and a property test that the attribute scanner counts as `html5ever` does.
- [X] T016 [P] [US2] Write `crates/adapter-markup/tests/it/agreement.rs` (research R5): a body without a report loses no element or attribute, and one with a report does, over generated bodies; the line and column of every kind of refused HTML, in paragraphs, in HTML blocks, in lists and quotes, after multi-byte characters; unknown elements never named (FR-018); comments and unclosed elements not reported.
- [X] T017 [US2] Implement the tag reader in `crates/adapter-markup/src/tags.rs`, the limits in `crates/adapter-markup/src/limits.rs`, `inspect` in `crates/adapter-markup/src/markdown.rs`, and addresses, `style`, `iframe`, and `textarea` (research R8) in `crates/adapter-markup/src/sanitize.rs` until T014 to T016 pass.
- [X] T018 [P] [US2] Write `crates/application/tests/it/html_config.rs` for `[html]` (contracts/whisper-cli.md): valid settings, every refusal with its reason at its entry, wrong types, and the maximum numbers; extend `crates/domain/tests/it/configuration.rs` (a site without `[html]` keeps its fingerprint, each addition changes it), `crates/application/tests/it/configuration_docs.rs`, and `crates/adapter-config/tests/it/render.rs` (the commented example reads back).
- [X] T019 [US2] Implement T018: `SiteConfiguration::{html, with_html}` in `crates/domain/src/configuration/{site,fingerprint,invalid}.rs`; the schema in `crates/application/src/configuration/{schema,validate}.rs` and `crates/application/src/configuration/html.rs` (new); `data-model.md` `SiteRules.html` in `crates/application/src/content/validate.rs` and its users; the example in `crates/adapter-config/src/render.rs`; the settings in docs/guide/configuration.md.
- [X] T020 [P] [US2] Write `crates/application/tests/it/link_check.rs` for `html-not-permitted` and `too-complex` from `check_content`, with positions counted from the start of the file in TOML and YAML front matter, for hidden items too, and an item whose site stopped permitting an element.
- [X] T021 [US2] Implement T020: `data-model.md` `Formats` (`Formats.front_matter`, `Formats.markup`) through `crates/application/src/content/check.rs`, `crates/application/src/index/rebuild.rs`, and their callers in `crates/whisper/src/{validate,rebuild_index}.rs` and the tests; the problem codes in `crates/application/src/configuration/problem.rs`; `crates/application/src/content/links.rs` (new).
- [X] T022 [US2] Write `crates/adapter-markup/tests/it/complexity_timing.rs` (SC-005): every pattern of research R3 and R1, for `inspect` and `render`, at two sizes and at 16 MiB, at most 3 times as long when twice as large; lower a limit of R3 if it fails, and record the final numbers there.

**Checkpoint**: no body can harm a visitor or stop the process.

---

## Phase 5: User Story 3 — Links between items keep working (Priority: P1)

**Goal**: Links by file lead to present addresses, hidden items stay hidden, broken links are found.

**Independent Test**: quickstart §3.

- [X] T023 [P] [US3] Extend `crates/adapter-markup/tests/it/markdown.rs` for answers: `Leads` and `Nowhere` for links and images in Markdown and HTML, in `srcset`, for reference links, and for a link around an image; each address asked for once, as written.
- [X] T024 [US3] Implement T023 in `crates/adapter-markup/src/finish.rs` (new) until T023 and the conformance suite pass in `crates/adapter-markup/tests/it/conformance.rs` (new), except the rule on headings, which T031 completes.
- [X] T025 [P] [US3] Extend `crates/application/tests/it/link_check.rs` with a catalogue of every `unknown-link`, `bad-link`, `insecure-address`, and `credential-in-address` of contracts/whisper-cli.md at its line and column with its help (SC-007), capitals with the right name, and near-misses that report none; and in `crates/domain/tests/it/` and `crates/application/tests/it/` the case of `data-model.md` `Reserved::Media`, with and without a base path.
- [X] T026 [US3] Implement T025 in `crates/application/src/content/{links,check,addresses}.rs` and `crates/domain/src/address/` until it passes, and document the problems in docs/guide/configuration.md.
- [X] T027 [P] [US3] Write `crates/application/tests/it/content_render.rs` for `Visitors::render` (FR-006 to FR-009, FR-014): every acceptance scenario of US3, a hidden target and one without an address alike, a link to the item itself, base addresses with and without a path, a moment before and after a target is published; and over generated sites and changes of settings, every link against the reference `resolution::link_reference` in `crates/testkit/src/resolution.rs` (SC-003).
- [X] T028 [US3] Implement T027 in `crates/application/src/visibility/render.rs` (new) and `crates/testkit/src/resolution.rs` until it passes.
- [X] T029 [US3] Extend `crates/whisper/tests/it/validate_content.rs` for each new problem in human and JSON output, and `rebuild-index` refusing a site with one; pass `Markdown` in `crates/whisper/src/{validate,rebuild_index}.rs`.

**Checkpoint**: links follow their items, and broken ones are refused.

---

## Phase 6: User Story 4 — Linking to a section (Priority: P2)

**Goal**: Anchors and the outline.

**Independent Test**: quickstart §1.

- [X] T030 [P] [US4] Extend `crates/adapter-markup/tests/it/markdown.rs`: every acceptance scenario of US4, the outline in order with each level and text, headings with links, code, and emphasis, headings in HTML, an author's identifier that equals an anchor, one written twice, footnote identifiers, and `example-1` written beside two `Example`.
- [X] T031 [US4] Implement T030, with `data-model.md` `OutlineEntry.level`, `OutlineEntry.text`, and `OutlineEntry.anchor`, in `crates/adapter-markup/src/finish.rs` until T030 and the whole conformance suite pass.

**Checkpoint**: every heading can be linked to.

---

## Phase 7: User Story 5 — Seeing what an item renders to (Priority: P3)

**Goal**: `whisper content render`.

**Independent Test**: quickstart §4.

- [X] T032 [P] [US5] Extend `crates/application/tests/it/content_render.rs` for `render_content`: a visible and a hidden item, `data-model.md` `RenderError` in each case, every refusal of `list_content`, and `data-model.md` `ContentReport`; and write `crates/application/tests/render_telemetry.rs` for research R12, checking that no path, address, or text is recorded (FR-018).
- [X] T033 [US5] Implement T032, with `data-model.md` `ContentReport.rendered` and `RenderError`, in `crates/application/src/visibility/render.rs` until it passes.
- [X] T034 [P] [US5] Write `docs/schemas/content-render.schema.json` and `crates/whisper/tests/it/content_render.rs` (new) for the outputs of contracts/whisper-cli.md, JSON checked against the schema, `--at`, every refusal with its exit status, and two runs giving the same bytes (FR-013).
- [X] T035 [US5] Implement T034 in `crates/whisper/src/content_render.rs` (new) and `crates/whisper/src/{cli,main}.rs` until it passes.

**Checkpoint**: every story works on its own.

---

## Phase 8: Verification & Cross-Cutting Concerns

- [X] T036 Extend `crates/whisper/tests/it/index_timing.rs` for SC-004 (a 10 KB post with 20 links on 10,000 items) and SC-006 (a rebuild of 10,000 items with links).
- [X] T037 [P] Update `docs/guide/content.md` (Markdown supported, permitted HTML, links and images, anchors, limits), `docs/guide/configuration.md` (what each common addition to `[html]` lets content do to visitors, FR-019), `docs/guide/usage.md`, `docs/contributing/observability.md`, and `docs/changelog.md`.
- [X] T038 [P] Update `docs/arc42/` as plan row 22 lists, regenerate the diagrams with `cargo make generate-diagrams`, and run `cargo make check-diagrams`.
- [X] T039 Run every section of `specs/016-content-rendering/quickstart.md` on macOS and record the results in `specs/016-content-rendering/progress.md` Notes.
- [X] T040 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- Setup → Foundational → US1 → US2 → US3 → US4 → US5 → Verification.
- US2 needs US1's converter. US3 needs US2's tag reader and `Formats`. US4 needs US3's `finish.rs`.
  US5 needs `Visitors::render` of US3, and the outline of US4.
- Within a story, each test task comes before the task that implements it.
- T022 may change the limits of research R3; T015's values follow them.

### Parallel Opportunities

- US1: T011 and T012. US2: T014, T015, and T016; then T018 beside T017.
- Foundational: T003, T005, and T007. US3: T023 and T025. US5: T032 and T034. Verification: T037 and T038.

## Implementation Strategy

1. **MVP**: Setup, Foundational, and US1: safe HTML from Markdown, by the port.
2. US2 and US3 complete the P1 stories; content can then be published safely.
3. US4 and US5 add anchors and the command.
4. Nothing is released before Phase 8 passes.
