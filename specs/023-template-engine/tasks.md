---

description: "Tasks for feature 023: Template engine"
---

# Tasks: Template Engine

**Input**: Design documents from `/specs/023-template-engine/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story. P1: US1, US2, US3; P2: US4; P3: US5.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`. Tests that capture telemetry are in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included.
- **Time in tests:** ordinary tests never depend on how fast a machine is. Real time is measured only in modules `*_timing`.
- **Coverage:** every platform reaches 100 % on its own; run `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type.field`, as research R-numbers, or as `contracts/template-languages.md`; the rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 Add `minijinja = { version = "3.1", default-features = false, features = ["multi_template", "fuel", "std_collections"] }` to the workspace in `Cargo.toml` (research R1). Create the crate `crates/adapter-templates` (`Cargo.toml` with `application`, `domain`, `minijinja`, `jiff`, `url`, and `thiserror`, plus `testkit` and `html5ever` as dev-dependencies; `src/lib.rs`; `tests/it/main.rs`). Add the category `template-engine` with `minijinja` to `crates/xtask/banned-core-crates.toml`, and `adapter-templates` to `crates/xtask/request-path.toml`. Write the dependency rule of R1 (pin, conformance suite, checked-in bytes before an update; TD-50) in `docs/contributing/engineering-standards.md`. `cargo deny check`, the dependency graph, and the mobile builds pass.

---

## Phase 2: Foundational (blocking)

**Purpose**: The value types, the manifest's `template_language`, the port, and its fake and conformance suite.

- [X] T002 [P] Write `crates/domain/tests/it/template.rs`: `TemplateLanguage` by name and `ALL`; `TemplateName::new` and `TemplateName::of` by the rules of `data-model.md` `TemplateName` (no `..`, at most 8 parts, `.html` only); `Value` with sorted `Fields`, refusing non-finite decimals; `CleanedHtml` from `RenderedContent` only; `TemplateLimits` as `data-model.md` `TemplateLimits`; `RenderReason::as_str`; `FILTERS` holds the filters of research R11 in order.
- [X] T003 Implement T002 in `crates/domain/src/template.rs` and `crates/domain/src/template/{language,name,value,filters,limits}.rs`.
- [X] T004 Extend `crates/application/tests/it/extension_manifest.rs` with `template_language` (research R16): read for a theme; an unknown name, listing `jinja`; not a string; then implement it in `crates/application/src/extensions/manifest.rs` and `crates/domain/src/extension/manifest.rs` (`data-model.md` `TemplateLanguage`).
- [X] T005 Add the `ProblemCode`s of research R10 to `crates/application/src/configuration/problem.rs`. Write `crates/application/tests/it/templates.rs` for `TemplateProblem` into `Problem` (file, line, column, help). Then create `crates/application/src/templates.rs` and `src/templates/port.rs` with `TemplateEngine`, `TemplateSource`, and `TemplateProblem` (contracts/library-api.md).
- [X] T006 [P] Write `crates/testkit/src/fakes/templates.rs` (`FakeTemplates`: fixed outputs, problems, and failures by name; it records what it compiled) and the first part of `crates/testkit/src/conformance/template_engine.rs`: compiling an empty theme, `names`, `no-template`. Test the fake against what applies to it in `crates/testkit/tests/it/templates.rs`.

---

## Phase 3: User Story 1 — A theme's pages are made from templates, safely (P1) 🎯 MVP

**Goal**: `jinja` templates render with layouts, partials, and every output escaped for its place.

**Independent Test**: Render templates with hostile contexts and compare the bytes with those expected.

- [X] T007 [US1] Extend `crates/testkit/src/conformance/template_engine.rs` with rendering, per `contracts/template-languages.md`:
  - values, lookups, conditions, loops (`loop.*`, `else`, `items`, `if`), `include`, `with`, `set`, `extends`, `block`, `super()`, `raw`, and trimming of whitespace;
  - every filter and test of research R11;
  - missing values and their fields (R5); `wrong-kind` with template, line, and column;
  - every escaper of research R3, the schemes of URLs and `srcset` among them;
  - cleaned HTML unchanged in text and escaped elsewhere;
  - dates in a given time zone;
  - the same bytes for the same input.
- [X] T008 [US1] Write `crates/adapter-templates/tests/it/{conformance,escaping}.rs`: run the suite against `Templates`, plus the cases of each escaper at the edges of the HTML state machine (`data-model.md` States of escaping): `<title>`, `<textarea>`, attributes in single and double quotes, `xlink:href`, entities in static URL prefixes, uppercase tags and attributes.
- [X] T009 [US1] Implement the guard's lexer, HTML state machine, and rewrite in `crates/adapter-templates/src/{lex,html,rewrite}.rs` (research R2, R3), keeping the offsets of every insertion.
- [X] T010 [US1] Implement the minijinja environment, `Value` as an `Object`, the filters, and the escapers in `crates/adapter-templates/src/{environment,object,filters,escape,lib}.rs` (research R1, R4, R5, R11), with `Templates` implementing `TemplateEngine`.
- [X] T011 [P] [US1] Write `crates/testkit/src/random_templates.rs` (`data-model.md` States of escaping, every allowed place) and the property test of SC-001 and FR-010 in `crates/adapter-templates/tests/it/escaping.rs`, 10,000 cases: `html5ever` finds exactly the template's elements, attributes, and URL schemes, and each value's text reads back as written.
- [X] T012 [US1] Write `crates/application/tests/template_render_telemetry.rs` (its own binary) with `FakeTemplates`: the span `whisper.template.render`, the counter `whisper.template.renderings` by outcome and reason, the histogram `whisper.template.render.duration`, the warning with theme, template, line, column, and reason, and no value of the context anywhere (FR-022). Then implement `crates/application/src/templates/render.rs` and its entries in `crates/application/src/telemetry/catalogue.rs`, and add the three rows to `docs/contributing/observability.md`.

**Checkpoint**: Templates render safely through the port.

---

## Phase 4: User Story 2 — Mistakes are found before a server uses them (P1)

**Goal**: Every template is compiled in the one package check, and a broken theme is refused everywhere.

**Independent Test**: Validate themes with one kind of mistake each, and see exactly the problems expected.

- [X] T013 [US2] Extend `crates/testkit/src/conformance/template_engine.rs` with problems (research R2, R10):
  - every code with file, line, column, and help;
  - every refused construct of `contracts/template-languages.md`;
  - every refused place, and branches that end in different states;
  - a missing partial or layout, a circle, a block twice, a chain 33 deep;
  - too large, too many, not UTF-8, not `.html`;
  - all problems of all templates at once, but only the first syntax error inside an expression of each template;
  - positions mapped back across the guard's insertions;
  - SC-006: every theme that compiles renders every template without `no-template`.
- [X] T014 [US2] Implement `crates/adapter-templates/src/{graph,errors}.rs` and the compile-time limits (research R6, R10) until the suite passes for `Templates`.
- [X] T015 [US2] Extend `crates/application/tests/it/extension_check.rs`:
  - a theme with broken templates is refused with all their problems, beside the package's other problems;
  - `template_language` is missing with templates, present in a plugin, or unknown (research R16);
  - a theme without templates needs no language.

  Then implement `CheckPorts::templates`, the bytes of templates in `Contents`, and compiling in `Prepared` in `crates/application/src/extensions/{check,contents}.rs` (research R8). Adapt every caller of `CheckPorts` in `crates/whisper/src` and in tests.
- [X] T016 [US2] Extend `crates/application/tests/it/extension_load.rs` and `serving_start.rs`:
  - a loaded theme keeps its compiled templates, and a plugin has none;
  - a broken theme is refused with its problems, and the server starts without it (FR-014);
  - SC-007: a site without a theme compiles nothing (`FakeTemplates` records it);
  - FR-015: the fingerprint is unchanged in meaning.

  Then implement `LoadedExtension::templates` in `crates/application/src/extensions/load.rs`, and adapt `crates/application/src/serving/start.rs`.
- [X] T017 [US2] Write `crates/whisper/tests/it/templates.rs` and extend `extension_validate.rs` and `extension_install.rs`, then `crates/whisper/src/extension/{report,validate,install}.rs`, `crates/whisper/src/{validate,serve}.rs`, and `docs/schemas/extension-report.schema.json`, per contracts/whisper-cli.md:
  - the `templates` section, in text and JSON;
  - template problems in all four commands;
  - `serve` warns and serves without a broken theme.

**Checkpoint**: No server ever starts with a theme whose templates do not compile.

---

## Phase 5: User Story 3 — A template cannot slow or break the server (P1)

**Goal**: Every rendering is bounded, and a failure ends only that rendering.

**Independent Test**: Templates made to exceed each limit fail with their reason, and good renderings beside them succeed.

- [X] T018 [US3] Extend `crates/testkit/src/conformance/template_engine.rs` with limits (research R6):
  - output over 8 MiB is `too-large`, and the output buffer never grows past the limit;
  - nested loops are `too-much-work`;
  - `range` over 10,000 is `too-much-work`;
  - a rendering that fails leaves concurrent renderings of the same templates unaffected.

  Then implement the capped writer and the mapping of fuel in `crates/adapter-templates/src/{environment,errors}.rs`.
- [X] T019 [US3] Write `crates/adapter-templates/tests/it/templates_timing.rs` (beside the browser's reader that SC-001 needs; first planned in `crates/whisper`), calibrating `data-model.md` `TemplateLimits.WORK`:
  - SC-002: the typical post page renders within 1 ms at p95, using under 1 % of the work;
  - SC-003: 100 templates compile within 100 ms;
  - SC-004: a template that exhausts its work stops within 100 ms and takes at most 8 MiB more memory;
  - SC-001: a million cases of `random_templates`.

**Checkpoint**: Templates are bounded like any other untrusted input.

---

## Phase 6: User Story 4 — A theme author tries a template without a server (P2)

**Goal**: `whisper theme render`, as contracts/whisper-cli.md says.

**Independent Test**: Render a folder's template with a context file, and see the HTML or the problems.

- [X] T020 [P] [US4] Write `crates/adapter-config/tests/it/template_context.rs`, then `crates/adapter-config/src/template_context.rs`: TOML into `Value`; `$html` tables handed to `clean`; errors with line and column; no `Html` otherwise (research R4).
- [X] T021 [US4] Extend `crates/application/tests/it/extension_check.rs` for `try_templates` (contracts/library-api.md: an unsigned folder is checked as before sealing and its templates compiled), then implement it in `crates/application/src/extensions/seal.rs`. Write `crates/whisper/tests/it/theme_render.rs`, then `crates/whisper/src/{theme_render,cli}.rs` and `docs/schemas/theme-render.schema.json`:
  - human and JSON output, and exit statuses 0, 1, and 2;
  - problems of the theme and of the context, with file, line, and column;
  - a rendering failure;
  - JSON and TOML contexts, with `$html` cleaned through `ContentMarkup`;
  - `--time-zone`;
  - an unsigned folder accepted, nothing written, and no module run.

**Checkpoint**: Authors can build and try a theme's templates.

---

## Phase 7: User Story 5 — Write templates from the documentation (P3)

**Goal**: `docs/guide/templates.md` teaches the language, and tests keep it true.

**Independent Test**: The documentation's examples render to the bytes it shows.

- [X] T022 [US5] Write `docs/guide/templates.md` (research R15): the language, every tag, filter, and test, escaping and refused places, the limits, the problem codes, and a complete small theme. Add `template_language` to `docs/guide/extensions.md`, and update its line about templates. Extend `crates/application/tests/it/extension_docs.rs` so that the filter list matches `FILTERS` and the problem codes match `ProblemCode`. In `crates/whisper/tests/it/templates.rs`, render the example with its checked-in expected bytes (SC-005).

**Checkpoint**: A theme author can write templates from the documentation.

---

## Phase 8: Polish & Cross-Cutting

- [X] T023 [P] Add the benchmark `templates/render` to `crates/whisper/tests/benchmarks/templates.rs`: the SC-002 page against a hand-written function with the same escapers (`templates/by-hand`), which it may cost at most 4× in instructions (SC-008, research R14; first a timing test of 3×, asserted at 3.5×, replaced on 2026-12-21 by the bound that the benchmarks' gate checks).
- [X] T024 [P] Update arc42 per the plan's row 22: `docs/arc42/04–06, 08–12` (AD-084 to AD-086, R-28, TD-48 to TD-50); `docs/flows/WhisperCMS-Flow-Server-Startup.puml`; `docs/arc42/workspace.dsl`; regenerate and check the diagrams.
- [X] T025 [P] Update `docs/guide/usage.md` (`theme render`, the templates section of reports) and `docs/changelog.md`.
- [X] T026 Follow `quickstart.md` by hand and record anything that differs.
- [X] T027 Run the fast local checks: `cargo llvm-cov clean --workspace`, `cargo xtask check --except timing benchmarks`, and the timing tests of `templates_timing` by name in a release build; close every gap in coverage.

---

## Dependencies & Execution Order

- **Phase 1, then Phase 2:** T002 → T003 → T004; T005 after T003; T006 after T005.
- **US1 (Phase 3)** needs Phase 2: T007 → T008 → T009 → T010; T011 after T010; T012 after T005 and T006.
- **US2** needs US1's engine (T010): T013 → T014 → T015 → T016 → T017.
- **US3** needs T010. **US4** needs US2 (the check of a folder). **US5** needs US1 to US4.
- **Phase 8** needs all stories; T027 is last.

### Parallel Opportunities

- T002 beside T001's checks; T006 beside T004.
- T011 and T012 beside T009 and T010; T020 at any time after T003.
- T023, T024, and T025.

## Implementation Strategy

1. **MVP**: Phases 1 to 3: templates render safely through the port.
2. Then US2 and US3, so that no broken or unbounded theme reaches a server.
3. Then US4, US5, and Phase 8.
