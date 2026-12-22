---

description: "Tasks for feature 025: Theme runtime"
---

# Tasks: Theme Runtime

**Input**: Design documents from `/specs/025-theme-runtime/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage
reached only through those tests. Every phase writes its contract tests before the implementation they cover, and sees them fail.

**Organization**: Tasks are grouped by user story. P1: US1, US2, US3; P2: US4, US5; P3: US6. Until US5, themes in tests are modules written in WebAssembly's text form by `testkit`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`. Tests that capture telemetry are in a binary of their own, `tests/<name>.rs`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Target `cfg`**: none in `domain` and `application`. In `sdk`, only as feature 24 has it.
- **Time in tests**: ordinary tests never depend on how fast a machine is. Real time is measured only in modules `*_timing`.
- **Coverage**: 100 % on every platform on its own; run `cargo llvm-cov clean --workspace` before measuring. The two deviations of plan.md, Complexity Tracking, are the only code not measured.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type`, as research R-numbers, or as a contract file. The rule lives there and is not repeated here.

---

## Phase 1: Setup

- [X] T001 [P] Extend the request-path guardrail: `application::themes` as a root and `adapter-sandbox` as a crate in `crates/xtask/request-path.toml`, with the test first in `crates/xtask/tests/it/request_path.rs`. The root is added with the module in T022 if the guardrail refuses one that does not exist
- [X] T002 [P] Move `tempfile` to the normal dependencies in `crates/whisper/Cargo.toml` with its first use in T061, and check that `cargo deny check` passes

---

## Phase 2: Foundational (blocking)

**Purpose**: The rules of routes and answers, the host interface 0.3.1, and the changed ports with their fakes and suites. The server still answers as before at the end of this phase.

### Rules in `domain`

- [X] T003 [P] Write `crates/domain/tests/it/theme_routes.rs` for `data-model.md` `RouteMethod`, `PageKind`, `RoutePattern`, `RouteTarget`, `Route`, and `Routes`: every form of research R2, every refusal, `PageKind::of` for every `Target`, `Routes::choose` with and without a route of its own, and property tests: writing and parsing a route gives the same route, and two patterns overlap exactly when an address exists that both match
- [X] T004 [P] Write `crates/domain/tests/it/theme_answer.rs` for `data-model.md` `PageStatus`, `PageHeader`, `ThemeAnswer`, `ContextValue`, `ValuePath`, and `AnswerProblem`: every permitted header of contracts/http.md, every refusal (line breaks, unknown and repeated headers, unknown directives, statuses at each limit, fields beginning with `$`, depth, size, and number of headers of research R7), and that no problem shows a value of the answer
- [X] T005 [P] Write `crates/domain/tests/it/theme_lookup.rs` for `data-model.md` `Lookup`: both forms of contracts/host-interface.md, each combination that is refused, and the limits of research R7
- [X] T006 Implement `crates/domain/src/theme.rs` and `crates/domain/src/theme/{kind,pattern,route}.rs` as `data-model.md` `RouteMethod`, `PageKind`, `RoutePattern`, `RouteTarget`, `Route`, and `Routes` define them (T003)
- [X] T007 Implement `crates/domain/src/theme/{header,answer,lookup}.rs` as `data-model.md` `PageStatus`, `PageHeader`, `ThemeAnswer`, `ContextValue`, `ValuePath`, `Lookup`, and `AnswerProblem` define them (T004, T005)
- [X] T008 Extend the host interface to 0.3.1 (research R17), with tests first in `crates/domain/tests/it/{extension_interface,extension_phase,extension_capability,extension_manifest}.rs` or the files that cover these now:
  - `data-model.md` `Capability` (`ReadContent`), `EntryPoint` (`Route`), `Phase` (`Answer`), `HostCall`, `Ending` (`BadAnswer`), and `HostInterface::CURRENT` in `crates/domain/src/extension/{capability,interface,phase,events,health,version}.rs`; `^0.3` still accepts 0.3.1;
  - `data-model.md` `Misuse` (`NotForKind`, `NoRoute`): `HostInterface::misuses` also takes the kind;
  - `data-model.md` `Manifest.routes` in `crates/domain/src/extension/manifest.rs`, written by `to_toml` after `events`.

### Ports, fakes, and suites

- [X] T009 Change `Sandbox::run` as contracts/library-api.md says (`Surroundings`, `NoSurroundings`, `Invocation.answer`) in `crates/application/src/extensions/sandbox.rs`, and every caller. Write first: the fake and the suite of `Surroundings` in `crates/testkit/src/{fakes,conformance}/surroundings.rs`, and in `crates/testkit/src/conformance/sandbox.rs` every function and return value of contracts/host-interface.md, each in and outside its phase, denied, over its limit, and with bad memory. Extend `crates/testkit/src/fakes/` and `crates/testkit/src/packages/modules.rs` with theme modules
- [X] T010 Implement the functions in `crates/adapter-sandbox/src/theme.rs` (new), `host.rs`, and `engine.rs`: the work of each call, the deadline after each lookup (research R7), and the suite of T009 on `wasmi` in `crates/adapter-sandbox/tests/it/`
- [X] T011 Add `invoke_judged` (research R9) to `crates/application/src/extensions/invoke.rs`, with tests first in `crates/application/tests/it/extension_invoke.rs`: a refused answer is one failure, counts towards quarantine, and is logged once. `invoke` keeps its contract
- [X] T012 Add the phase *answer* to `RequestPhases` (research R10) in `crates/application/src/extensions/events.rs`, with the `compile_fail` doctests for each skipped phase, and tests first in `crates/application/tests/it/` and `crates/testkit/src/fakes/request_phases.rs`: `request.received` and `content.resolved` are dispatched before it, `response.answering` in it, with the shares of today
- [X] T013 Split `Answers` into `find` and `answer` (contracts/library-api.md) in `crates/application/src/serving/{ports,answer}.rs`, `crates/testkit/src/fakes/answers.rs`, and `crates/adapter-http/src/respond.rs`, which runs the phases of T012 around them (FR-005). Every existing test of `crates/adapter-http/tests/it/` passes, and a new one in `phases.rs` fixes the order of FR-023
- [X] T014 [P] Change `TemplateEngine` (contracts/library-api.md: assets for `compile`, `RenderSettings` for `render`) in `crates/application/src/templates/{port,render}.rs`, `crates/adapter-templates/src/lib.rs`, `crates/testkit/src/{fakes/templates,conformance/template_engine}.rs`, and `crates/whisper/src/theme_render.rs`. The assets are empty until US4
- [X] T015 [P] Read `routes` from a manifest: tests first in `crates/application/tests/it/extension_manifest.rs`, for each `route-…` code of `data-model.md` *Problems* with its place; then `crates/application/src/extensions/{manifest,check}.rs` and `crates/application/src/configuration/problem.rs`. A theme without a fallback is refused, and a plugin with routes too. Update every fixture theme in `crates/testkit/src/packages.rs` and in the tests

**Checkpoint**: All tests pass; a site answers as before.

---

## Phase 3: User Story 1 - A site is shown through its theme (Priority: P1) 🎯 MVP

**Goal**: The active theme answers every page kind, from published content, through its templates.

**Independent Test**: Serve a site with a small theme, ask for every page kind, and compare each page with what the templates give.

### Contract tests for User Story 1 (MANDATORY) ⚠️

- [X] T016 [P] [US1] Write `crates/application/tests/it/theme_facts.rs`: the request and found data of `data-model.md` *The data that a theme gets*, for every page kind; the 64 KiB limit; excerpts, given and made of 55 words (R6); numbers of pages, previous and next; the second page of 25 posts (scenario 2); no visitor's address, cookie, or other header (FR-010)
- [X] T017 [P] [US1] Write `crates/application/tests/it/theme_lookups.rs`: every lookup of contracts/host-interface.md on the fake index; 20 lookups and 8 MiB of bodies; one moment for all (FR-013); `Visitors::count` against the reference model of `testkit`
- [X] T018 [P] [US1] Write `crates/application/tests/it/theme_answer.rs`: `themes::answer` for each page kind, the fallback, 404 for *not found*, a context with `$value` at every depth, an unknown path refused, redirects, and a status and headers of the theme
- [X] T019 [P] [US1] Write `crates/adapter-http/tests/it/pages.rs`: the page rows of contracts/http.md: default headers, the theme's policy beside the default one, `Vary` with CORS, `ETag` and 304, `HEAD`, 405 for `POST` with no handler called, HTTP/1.1 and HTTP/2, and the 64 MiB of pages being sent (R7) with visitors who do not read
- [X] T020 [P] [US1] Write `crates/whisper/tests/it/theme_serve.rs`: a real server with a theme of `testkit` shows every page kind; redirects and media call no handler; events come in the order of FR-023; two servers give the same bytes, equal to those written in the test (SC-006)

### Implementation for User Story 1

- [X] T021 [US1] Add `Visitors::count` in `crates/application/src/visibility.rs`, kept with its validity as R6 says
- [X] T022 [US1] Implement `crates/application/src/themes/{active,facts,lookup,context}.rs`: `ActiveTheme` (contracts/library-api.md), the data (T016), the `Surroundings` that borrow the index (T017), and contexts with the host's values
- [X] T023 [US1] Implement `themes::answer` in `crates/application/src/themes/answer.rs` with the span and metrics of plan row 13, in `crates/application/src/telemetry/catalogue.rs` (T018); test them in a binary of its own, `crates/application/tests/theme_telemetry.rs`, also that no query, header, or context value is recorded (FR-029)
- [X] T024 [US1] Give `ServedSite` in `crates/application/src/serving/answer.rs` its theme, and `Answer` its new variants
- [X] T025 [US1] Implement pages in `crates/adapter-http/src/page.rs` (new), `pages.rs`, and `respond.rs` (T019). Until US2, a failure of the theme is the short page with 500
- [X] T026 [US1] Add `site.theme` (`data-model.md` `SiteConfiguration.theme`): tests first in `crates/domain/tests/it/` and `crates/application/tests/it/configuration_*.rs`; then `crates/domain/src/configuration/site.rs`, `crates/application/src/configuration/schema.rs`, the fingerprint, and the starter file of `whisper init`
- [X] T027 [US1] Wire it in `crates/whisper/src/serve.rs`: the theme's own `WasmSandbox` (R8), and the line and JSON `theme` of contracts/whisper-cli.md with `docs/schemas/serve.schema.json` (T020)

**Checkpoint**: A site is shown through its theme.

---

## Phase 4: User Story 2 - A bad theme cannot harm the site (Priority: P1)

**Goal**: Every failure ends one call; visitors still get the content, on the built-in pages.

**Independent Test**: Themes made to fail in each way, while others ask for media, health, and content.

### Contract tests for User Story 2 (MANDATORY) ⚠️

- [X] T028 [P] [US2] Write `crates/application/tests/it/theme_built_in.rs`: `BuiltInPages` for every page kind; what FR-033 has and has not on them, custom fields above all; used for each reason of FR-031; a rendering that stops at its limit gives the short page's answer; no sandbox is called
- [X] T029 [P] [US2] Write `crates/application/tests/it/theme_failures.rs`: a crash, no end, too much memory, no answer, a refused answer, a template that fails or is missing, each for a page kind, *not found*, and an address of the theme's own (R9), and never part of a page (FR-018, SC-003); 5 failures, quarantine, and the trial that ends it; `Busy` is no failure
- [X] T030 [P] [US2] Write `crates/application/tests/it/theme_hidden.rs`: SC-005, everything that a theme can get, compared for a site with and without each hidden item
- [X] T031 [P] [US2] Write `crates/application/tests/it/theme_hostile.rs`: SC-004, random answers from a generator in `crates/testkit/src/random_answers.rs`: 20,000 here, and a million in the scheduled run, as feature 23 does
- [X] T032 [P] [US2] Write `crates/whisper/tests/it/theme_failures.rs` and `theme_built_in.rs`: scenarios 1 to 5 on a real server, with the rows of contracts/http.md for built-in pages, 500, and 503; the log names theme, route, and reason; the checks of WCAG 2.2 AA of plan.md, *Testing*; a theme that takes all its places leaves plugins theirs, and the reverse (FR-021); a module that imports anything else is refused (FR-022)
- [X] T033 [P] [US2] Write `crates/whisper/tests/it/theme_timing.rs`: SC-002 and SC-011

### Implementation for User Story 2

- [X] T034 [US2] Write the built-in templates in `crates/whisper/pages/{layout,item,listing,not-found}.html` as FR-033 and R19 say
- [X] T035 [US2] Implement `crates/application/src/themes/built_in.rs`, and `Shown::BuiltIn`, `Failed`, and `Unavailable` in `answer.rs` (T028, T029)
- [X] T036 [US2] Remove `Answer::NoTheme` and its page from `crates/application/src/serving/ports.rs` and `crates/adapter-http/src/{respond,pages}.rs`, and add the outcomes, `Cache-Control: no-store`, and `Retry-After` of contracts/http.md. Change the fake in `crates/testkit/src/fakes/answers.rs` and the tests that use `NoTheme`, in `crates/adapter-http/tests/` and `crates/testkit/tests/it/answers.rs`
- [X] T037 [US2] Compile the built-in templates at the start in `crates/whisper/src/serve.rs`, and pass T030 to T033

**Checkpoint**: No theme can take the content away.

---

## Phase 5: User Story 3 - The site has exactly one active theme (Priority: P1)

**Goal**: One setting chooses the theme, and mistakes are found before publishing.

**Independent Test**: Validate and serve with no theme named, one, a plugin, one that is not installed, and two installed.

### Contract tests for User Story 3 (MANDATORY) ⚠️

- [X] T038 [P] [US3] Write `crates/application/tests/it/theme_check.rs`: `check_site` for `theme-not-installed`, `theme-not-a-theme`, `theme-refused`, and the notice `theme-not-chosen` (`data-model.md` *Problems*), each with the setting's place and the installed themes
- [X] T039 [P] [US3] Extend `crates/application/tests/it/extension_load.rs`: only the named theme is prepared, tried, and kept; others are checked and *installed*; with none named no theme is (SC-010)
- [X] T040 [P] [US3] Write `crates/whisper/tests/it/theme_validate.rs`, and extend `theme_serve.rs`: scenarios 1, 2, 3, and 5, for people and as JSON; a theme that is refused at a start, with its warning

### Implementation for User Story 3

- [X] T041 [US3] Implement `check_site` in `crates/application/src/themes/check.rs`, and call it in `crates/whisper/src/validate.rs`, with `docs/schemas/validate.schema.json`
- [X] T042 [US3] Give `load_installed` the active theme's name in `crates/application/src/extensions/load.rs` and `serving/start.rs`, and `serve.rs` the state `installed` and the warnings

**Checkpoint**: All P1 stories work.

---

## Phase 6: User Story 4 - A theme's style sheets, scripts, fonts, and pictures (Priority: P2)

**Goal**: Assets are served, versioned, and named safely in templates.

**Independent Test**: Ask for each asset, with and without what a browser has kept.

### Contract tests for User Story 4 (MANDATORY) ⚠️

- [X] T043 [P] [US4] Write `crates/domain/tests/it/theme_assets.rs` for `data-model.md` `AssetPath`, `Assets`, and `MediaType`: each type, `asset-type`, and an address that changes only with its own file
- [X] T044 [P] [US4] Extend `crates/testkit/src/conformance/media_files.rs` to `SiteFiles` with `ServedPath` (contracts/library-api.md), for the fake and for `crates/adapter-git/tests/it/`: nothing outside `media/` and the theme's `assets/` can be reached
- [X] T045 [P] [US4] Extend `crates/testkit/src/conformance/template_engine.rs`: `asset("…")` of research R13, `template-asset-missing` with line and column, and each other form refused
- [X] T046 [P] [US4] Write `crates/adapter-http/tests/it/assets.rs` and `crates/whisper/tests/it/theme_assets.rs`: the asset rows of contracts/http.md, a wrong version, ranges, a base address with a path, scenario 4, and the problem `assets-taken`

### Implementation for User Story 4

- [X] T047 [US4] Implement `crates/domain/src/theme/asset.rs` and the types in `crates/domain/src/media.rs` as `data-model.md` `AssetPath`, `Assets`, and `MediaType` define them
- [X] T048 [US4] Rename the port to `SiteFiles` in `crates/application/src/serving/ports.rs`, and `crates/adapter-git/src/media.rs` to `files.rs` with `CommitFiles`
- [X] T049 [US4] Implement `asset()` in `crates/adapter-templates/src/{parse,graph,rewrite,lib}.rs`, and pass a package's assets from `crates/application/src/extensions/templates.rs` and to `whisper theme render` in `crates/whisper/src/theme_render.rs`
- [X] T050 [US4] Serve them: `crates/application/src/serving/answer.rs`, `crates/adapter-http/src/media.rs`, the `asset` of `Surroundings` in `crates/application/src/themes/lookup.rs`, and `asset-type` and `assets-taken` in the checks

**Checkpoint**: Pages have their styles.

---

## Phase 7: User Story 5 - Write a theme with the SDK (Priority: P2)

**Goal**: Themes in Rust and AssemblyScript, started, built, and tested by one command each.

**Independent Test**: Start a project in each language, build it, run its tests, install it, and see its pages.

### Contract tests for User Story 5 (MANDATORY) ⚠️

- [X] T051 [P] [US5] Write `crates/sdk/tests/it/{theme,theme_answer,theme_found}.rs` for contracts/sdk-rust.md: decoding of the host's own examples, unknown fields, `Answer` and `Items` read back by `domain::theme`, `Recorder` as a `Site`; doctests with `compile_fail` for E0560, E0062, and E0063
- [X] T052 [P] [US5] Extend `crates/testkit/src/conformance/{toolchain,folder}.rs`, for kind, routes, `templates/`, and `assets/`, with fixture themes in both languages in `crates/whisper/tests/fixtures/sdk/`, `broken-*` among them
- [X] T053 [P] [US5] Extend `crates/domain/tests/it/extension_{project,trial}.rs` and `crates/application/tests/it/extension_build.rs`: a composed theme manifest, scenario 2, and the comparison of each expectation of contracts/test-file.md
- [X] T054 [P] [US5] Write `crates/application/tests/it/index_files.rs`: an index of a folder answers as one of a commit with the same files
- [X] T055 [P] [US5] Extend `crates/adapter-config/tests/it/test_file.rs`: every key of contracts/test-file.md, and every refusal with its line, such as `send` beside `get` and no `moment`
- [X] T056 [P] [US5] Write `crates/whisper/tests/it/{theme_sdk,theme_starter,theme_parity}.rs`: build, test, seal, install, and serve in both languages; every page kind of both starters; the same test file and the same pages for both (SC-009); each kind, lookup, and part of an answer in both SDKs; the harness against a server (FR-028)

### Implementation for User Story 5

- [X] T057 [US5] Implement `crates/sdk/src/theme.rs` and `theme/{request,found,answer}.rs`, `section.rs`, `wasm.rs`, and `recorder.rs` (T051)
- [X] T058 [P] [US5] Implement `sdk/assemblyscript/assembly/{theme,site,answer}.ts`, and `entry.ts` and `index.ts` (contracts/sdk-assemblyscript.md)
- [X] T059 [US5] Build themes: `crates/domain/src/extension/project.rs`, `crates/application/src/extensions/build.rs`, and `crates/adapter-toolchain/src/{cargo,assemblyscript,module,folder}.rs`
- [X] T060 [US5] Split `index_files` from `crates/application/src/index/rebuild.rs` (R16)
- [X] T061 [US5] Test themes: `crates/domain/src/extension/trial.rs`, `crates/application/src/extensions/trial.rs` through `themes::answer`, `crates/adapter-config/src/test_file.rs`, `crates/whisper/src/extension/test.rs`, and `docs/schemas/extension-test.schema.json`
- [X] T062 [US5] Extend `crates/sdk-test/src/test.rs` with the steps of a theme, with tests in `crates/sdk-test/tests/it/`
- [X] T063 [US5] Write the starters `crates/whisper/starters/{rust-theme,assemblyscript-theme}/`, with every page kind, tests, and the light and dark modes of FR-027, and `--kind` in `crates/whisper/src/extension/new.rs` and `cli.rs`

**Checkpoint**: An author can write a theme from nothing.

---

## Phase 8: User Story 6 - Addresses of the theme's own (Priority: P3)

**Goal**: A theme answers addresses beside the site's content.

**Independent Test**: Install a theme with its own routes, see them in the report, and ask for each.

### Contract tests for User Story 6 (MANDATORY) ⚠️

- [X] T064 [P] [US6] Extend `crates/application/tests/it/{theme_answer,theme_check}.rs`: named segments, redirects to the canonical form (R3), content first, and `route-taken` for an item, an archive, a listing, a redirect, media, and the reserved shapes
- [X] T065 [P] [US6] Write `crates/whisper/tests/it/theme_addresses.rs`: scenarios 1 to 3, routes in `extension validate` and `install`, and the warning at a start for a hidden route

### Implementation for User Story 6

- [X] T066 [US6] Answer the theme's addresses after the content index in `crates/application/src/serving/answer.rs` and `themes/answer.rs`
- [X] T067 [US6] Check them against the site's addresses in `crates/application/src/themes/check.rs`, with those of `crates/application/src/content/addresses.rs`
- [X] T068 [US6] Show routes in `crates/whisper/src/extension/{report,validate,install}.rs` with their schemas

**Checkpoint**: All stories work.

---

## Phase 9: Verification & Cross-Cutting Concerns

- [X] T069 Add SC-001, SC-008, and SC-010 to `crates/whisper/tests/it/theme_timing.rs`, and pass all of it in a release build. If SC-001 fails, stop: R18 makes a kept page a change to the plan
- [X] T070 [P] Add the three benchmarks of plan row 2 to `crates/whisper/tests/benchmarks/`; the request benchmark does not get slower without an explanation
- [X] T071 [P] Write `docs/guide/themes.md` (FR-030): writing, testing, installing, and choosing a theme in both languages; tables of page kinds, routes, data, lookups, headers, limits, and problem codes; light and dark modes; what the built-in pages show, also of an item that a theme hides. Its examples run in `crates/whisper/tests/it/theme_docs.rs`, and its tables are compared with the code
- [X] T072 [P] Update `docs/{extensions,templates,configuration,usage,observability,changelog}.md`, `usage.md` also where it tells of the page *no theme installed yet*: host interface 0.3.1, `routes`, `read-content`, the phase *answer*, `asset()`, and `site.theme`
- [X] T073 [P] Update arc42 as plan row 22 says: `docs/arc42/` 03, 05, 06, 08 to 12, with AD-091 to AD-096, S-17, P-20, P-21, D-09, and R-30, `docs/flows/`, and `docs/arc42/workspace.dsl`; then `cargo make generate-diagrams` and `cargo make check-diagrams`
- [X] T074 Extend `source-rules` in `crates/xtask/src/source_rules.rs` to the new exports of the AssemblyScript SDK, test first
- [X] T075 Remove code that no contract reaches (XVII.2), and reach 100 % coverage on this platform
- [X] T076 Follow quickstart.md by hand, both languages and the switch of modes in a browser included, and time an author's way from nothing for SC-007
- [X] T077 Run the fast local check of `docs/contributing/engineering-standards.md` from a clean coverage state, and `theme_timing`

---

## Dependencies & Execution Order

- **Setup** (T001, T002) → **Foundational** (T003 to T015) → every story.
- In the foundation: T003–T005 are independent; T006, T007, T008 follow; then T009 → T010, T011; T012 → T013; T014 and T015 stand alone after T008.
- **US1** first, as every story shows pages. **US2** needs US1. **US3** needs US1 (`site.theme`, T026), and US2 for its built-in pages.
- **US4** needs US1. **US5** needs US1, US2, and US4, as its starters have assets. **US6** needs US1 and US3 (`check_site`), and US5 only for its SDK example in `docs/guide/themes.md`.
- **Verification** comes last. Within a story: tests, `domain`, `application`, adapters, `whisper`.

## Parallel Examples

- **Foundation**: T003, T004, and T005 together.
- **US1**: T016 to T020 together. **US2**: T028 to T033. **US3**: T038 to T040. **US4**: T043 to T046. **US5**: T051 to T056, then T058 beside T057. **US6**: T064 and T065.

## Implementation Strategy

1. **MVP**: Phases 1 to 3. A site is shown through its theme.
2. **Safe to serve**: Phases 4 and 5. Nothing before them may be released, as themes are untrusted code.
3. **For authors**: Phases 6 and 7, then 8.
4. At every checkpoint the whole suite passes. The feature is one pull request.

## Coverage of the Specification

| Requirement | Tasks |
|---|---|
| FR-001 | T039, T042 |
| FR-002 | T038, T041 |
| FR-003 | T027, T042 |
| FR-004 | T037, T040 |
| FR-005 | T013, T020 |
| FR-006 | T003, T006, T018 |
| FR-007 | T064, T066, T067 |
| FR-008 | T015, T065, T068 |
| FR-009 | T003, T015, T019 |
| FR-010 | T016, T022 |
| FR-011 | T016, T022 |
| FR-012 | T005, T017, T022 |
| FR-013 | T017, T022 |
| FR-014 | T004, T018, T031 |
| FR-015 | T004, T007, T019 |
| FR-016 | T019, T025 |
| FR-017 | T019, T025 |
| FR-018 | T029, T035 |
| FR-019 | T009, T010 |
| FR-020 | T011, T029, T035 |
| FR-021 | T027, T029, T032 |
| FR-022 | T008, T009, T032 |
| FR-023 | T012, T013, T020 |
| FR-024 | T043, T044, T047, T050 |
| FR-025 | T045, T049, T050 |
| FR-026 | T051, T053, T057, T058, T059 |
| FR-027 | T056, T063 |
| FR-028 | T053, T055, T056, T061 |
| FR-029 | T023 |
| FR-030 | T071, T072 |
| FR-031 | T028, T035 |
| FR-032 | T028, T036 |
| FR-033 | T028, T032, T034 |
| SC-001 | T069 |
| SC-002 | T033 |
| SC-003 | T029, T032 |
| SC-004 | T031 |
| SC-005 | T030 |
| SC-006 | T020 |
| SC-007 | T076 |
| SC-008 | T069 |
| SC-009 | T056, T074 |
| SC-010 | T039, T069 |
| SC-011 | T033 |
