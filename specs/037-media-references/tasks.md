---

description: "Tasks for feature 037: Media references and media providers"
---

# Tasks: Media References and Media Providers

**Input**: Design documents from `/specs/037-media-references/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story, in order of priority. P1: US1, US2, US4; P2: US3, US5, US6.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **CI**: no job is added, no time limit raised, and nextest's configuration stays as it is.
- **Coverage**: 100 % on every platform on its own. The deviation of plan.md, *Complexity Tracking*, is the only one.
- **Paths in tests**: compared with `/` on every platform.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **One new dependency** (`imagesize`) and **one new port** (`PictureReader`). No new crate, `dyn`, or `unsafe`. An index of an older schema is made anew; no code reads it.
- **Words**: `media/` is the folder in the repository, a *library* is media with a service. Both have media of every sort, so messages, names, and guides do not speak of photos only.
- **No connection** to a media service is made by any code, test, or tool.

---

## Phase 1: Setup

- [X] T001 Measure the benchmarks `rendering/*`, `serving/*`, and those of `crates/whisper/tests/benchmarks/ingestion.rs`, the time of `whisper validate` and `whisper rebuild-index` for 10,000 posts with 50,000 files in `media/`, the timing tests `crates/whisper/tests/it/{serve_timing,content_timing,index_timing}.rs`, and the memory of an idle server in a release build on `4f7660db`, as the base for T034 and T073. Record the figures in `specs/037-media-references/progress.md`
- [X] T002 [P] Try what the plan has not tried, in a temporary folder: `imagesize` with WebP and AVIF pictures, whole and damaged; and that a browser with the window of a telephone takes the small variant of a `srcset` without `sizes` (R5, R9). Record the result in `specs/037-media-references/research.md`. If one fails, stop and tell the user what the plan needs
- [X] T003 Add `imagesize` 0.15 with the features of R5 to `Cargo.toml`, `crates/adapter-markup/Cargo.toml`, and the record of dependencies in `docs/contributing/engineering-standards.md`, if it lists them; run the dependency checks

---

## Phase 2: Foundational

**Purpose**: References, texts, and media as types, and the beginnings of files.

### Tests

- [X] T004 [P] Write `crates/domain/tests/it/media_reference.rs`: each form of R1 in front matter and, through `LinkTarget::in_file`, in a body; every edge case of the spec on names; `library:` with capitals, unfinished, with `..`, `?`, `#`, `%`, or a whole address; that no reference is both local and of a library, as a property; `Sort` for each row of R3; every rule of `data-model.md` `Alt`, `Medium`, `Gallery`, and `Attachments` at its limits
- [X] T005 [P] Extend `crates/application/tests/it/{content_validate,content_check}.rs`, `crates/adapter-config/tests/it/{content_items,content_defects,front_matter_properties}.rs`, and `crates/domain/tests/it/{fields,field_values}.rs`: *Front matter* of contracts/configuration.md with every key, a string and a table, in the featured image, galleries, attachments, and fields; mistakes with their place; and what `write` makes of an item is read back as the same
- [X] T006 [P] Write the suite `crates/testkit/src/conformance/picture_reader.rs` with its fake and run it in `crates/testkit/tests/it/`, also against broken fakes, and in `crates/adapter-markup/tests/it/conformance.rs`: known pictures of each format of R5; damaged, empty, and cut ones. Write `crates/domain/tests/it/turned.rs` for `turned`: each orientation, both byte orders, no note, a damaged one, and any bytes as a property
- [X] T007 [P] Extend the suites `crates/testkit/src/conformance/{repository,content_files}.rs` for `beginning`, and run them in `crates/adapter-git/tests/it/`, `crates/adapter-config/tests/it/`, `crates/application/tests/it/`, and for the fakes: a loose file, one in a pack, one kept as a difference, one in several packs, an empty one, one shorter and one longer than asked, a link, a folder, one that is missing, and a damaged pack

### Implementation

- [X] T008 Implement in `crates/domain/src/media.rs` and `crates/domain/src/media/{reference,medium,turned}.rs`, pure and total: `data-model.md` `LibraryName`, `MediumName`, `MediaReference`, `Alt`, `Medium.reference`, `Medium.alt`, `Medium.caption`, `Medium.name`, `Medium.width`, `Medium.height`, `Gallery`, `Attachments`, `Sort`, `PictureSize.width`, `PictureSize.height`, and `LocalFacts`; take `FeaturedImage` away from `crates/domain/src/content/image.rs`, and give `crates/domain/src/content/link.rs` `LinkTarget::Library` (R1, R3, T004)
- [X] T009 Implement `data-model.md` `Details.featured_image`, `Details.gallery`, `Details.attachments`, and `FieldValue::Media` in `crates/domain/src/content/{item,value,written,taxonomy}.rs` and `crates/domain/src/setting/value.rs`; read and write them in `crates/application/src/content/{schema,validate,fields,write}.rs` (R2, T005)
- [X] T010 Add the port `PictureReader` in `crates/application/src/media.rs`, and implement it in `crates/adapter-markup/src/pictures.rs` (R5, T006)
- [X] T011 Add `beginning`, with `data-model.md` `Beginning.bytes` and `Beginning.whole`, to `SiteRepository` in `crates/application/src/repository/ports.rs` and to `ContentFiles` in `crates/application/src/content/ports.rs`, and implement it in `crates/adapter-git/src/beginning.rs`, `crates/adapter-config/src/content.rs`, `crates/application/src/index/commit_content.rs`, and `crates/testkit/src/fakes/{repository,content_files}.rs`, without unpacking a whole file unless Git keeps it as a difference (R5, T007)

**Checkpoint**: media can be written, read, and measured.

---

## Phase 3: User Story 1 - Pictures that everybody can understand (Priority: P1)

**Goal**: Every picture has a text or is decorative, and the text reaches every place that shows the picture.

**Independent Test**: A site with local pictures only: in a body, as a featured image, and in a custom field; each with a text, without one, and decorative.

### Tests

- [X] T012 [P] [US1] Extend the suite `crates/testkit/src/conformance/markup.rs`, `crates/adapter-markup/tests/it/conformance.rs`, and the fake for the pictures that `inspect` reports: Markdown and HTML, `![](…)`, `<img>` without `alt`, `<img alt="">`, text of white space, formatted text, alone in a link, in patterns and components; each with line and column
- [X] T013 [P] [US1] Write `crates/application/tests/it/media_alt.rs`: `missing-alt` in each place of FR-001 that shows a picture, with its help; `alt-is-file-name` and `link-without-name`; the text at its limits. Extend `crates/application/tests/it/former_addresses.rs`: items of earlier commits without texts keep their former addresses (R2)
- [X] T014 [P] [US1] Extend `crates/domain/tests/it/component_form.rs`: an `<img>` in a form without `alt`, with one that may be missing, with a required value, and with a default (R2)
- [X] T015 [P] [US1] Extend the suite `crates/testkit/src/conformance/index_store.rs` and `crates/application/tests/it/{index_codec,index_rebuild,stored_content}.rs`: media of items, `LocalFacts`, each file read once, a picture of more than 64 MiB, turned photos, damaged records, schema 15; texts, captions, and names are found by the search (FR-011); the same digest for each way Git keeps a file
- [X] T016 [P] [US1] Extend `crates/application/tests/it/theme_facts.rs`, `crates/adapter-templates/tests/it/`, and the suite `crates/testkit/src/conformance/template_engine.rs` for *A medium* and *The filter `picture`* in contracts/host-interface.md: every value and when it is missing, `image` and `fields` as before, hostile texts and arguments, what is no medium
- [X] T017 [P] [US1] Write `crates/whisper/tests/it/media_pages.rs`: the independent test on pages, listings, feeds, built-in pages, a theme of the test's own, and the default theme (SC-001); width and height at pictures in bodies, and none where the author gave one of them; bodies otherwise byte for byte as before (FR-030); a hidden item with media, byte for byte against a site without it (FR-028)

### Implementation

- [X] T018 [US1] Report pictures in `crates/application/src/markup.rs`, `crates/adapter-markup/src/{markdown,finish,components}.rs`, and `crates/testkit/src/fakes/markup.rs`; add `Source::picture` and the attributes it gives, for local pictures `width` and `height` (R9, T012)
- [X] T019 [US1] Check texts in `crates/application/src/content/check.rs` and `crates/application/src/content/media.rs`, with the codes in `crates/application/src/configuration/problem.rs` and `data-model.md` `CheckedContent.notices`, reported in `crates/whisper/src/validate.rs` (T013)
- [X] T020 [US1] Require `alt` in `crates/domain/src/component/form/check.rs`, and correct the forms in `crates/whisper/starters/`, `crates/whisper/tests/`, and `docs/guide/components.md` that have none (T014)
- [X] T021 [US1] Keep `data-model.md` `IndexedItem.media` with `LocalFacts.path`, `LocalFacts.bytes`, and `LocalFacts.pixels` in `crates/application/src/index/{ports,codec,digest,rebuild,rendered,words}.rs`, `crates/adapter-index/src/`, and `crates/testkit/src/fakes/index_store.rs`; schema 15; pass the `PictureReader` from `crates/whisper/src/{rebuild_index,serve,content_render}.rs` (R5, R10, T015)
- [X] T022 [US1] Give themes media in `crates/application/src/themes/facts.rs` and `crates/application/src/feeds/facts.rs`, and add the filter in `crates/domain/src/template/filters.rs` and `crates/adapter-templates/src/`; host interface 0.3.14 in `crates/domain/src/extension/version.rs` (R11, T016)
- [X] T023 [US1] Show the featured image with its text in `crates/whisper/default-theme/templates/parts/item.html`, `crates/whisper/pages/{item,listing}.html`, and `crates/whisper/starters/theme/`, with `height: auto` for pictures in their styles, and correct the content of tests, starters, and guides that has pictures without texts (R9, R12, T017)

**Checkpoint**: no picture without a text.

---

## Phase 4: User Story 2 - Learn of missing media before visitors do (Priority: P1)

**Goal**: Each wrong reference is told at its place, with what would be right.

**Independent Test**: A site with one wrong reference of each sort, checked and served.

### Tests

- [X] T024 [P] [US2] Write `crates/application/tests/it/media_check.rs`: `unknown-media`, `wrong-media`, and `unknown-library` of contracts/configuration.md in every place of FR-001, each with file, line, and column and the nearest name (SC-002); other capitals, accents written in two ways, a link, a name with `.` first; each mix-up of FR-012 with the right form; `media/` listed at most once, not at all without a local reference, and no file in it opened (R4)
- [X] T025 [P] [US2] Extend `crates/application/tests/it/settings_check.rs` and `crates/whisper/tests/it/settings_mistakes.rs`: settings of the type `media` that lead nowhere, and `library:` in them (R13)
- [X] T026 [P] [US2] Write `crates/whisper/tests/it/media_mistakes.rs`: `whisper validate` in words and in JSON, status 78, without a network; no server starts with such a commit, and one that runs goes on with the one before
- [X] T027 [P] [US2] Write `crates/whisper/tests/it/media_timing.rs` for SC-003, with the site of T001

### Implementation

- [X] T028 [US2] List and compare local media in `crates/application/src/content/media.rs`, called by `crates/application/src/content/{check,links}.rs` and `crates/application/src/components/judge.rs` (R4, T024)
- [X] T029 [US2] Check `media` settings in `crates/application/src/extensions/settings/` and `crates/whisper/src/validate.rs` (R13, T025, T026)

**Checkpoint**: local media are checked everywhere.

---

## Phase 5: User Story 4 - Keep media outside the repository (Priority: P1)

**Goal**: `library:…` leads visitors to the service of a granted provider.

**Independent Test**: A provider for tests and a service that stands in for a real one; the same item with a local picture and one of the provider.

### Tests

- [X] T030 [P] [US4] Write `crates/domain/tests/it/library.rs`: every rule of *A provider* in contracts/configuration.md with its place and reason; `Library::new` for each reason why a source cannot be used, several sources of one provider, any order; `Library::shown` for each form; `digest` changes when an address would; as properties, that every address has a granted host and is never markup. Beside it `random_media.rs` with few references and declarations, and `random_media_timing.rs` with a million (SC-007)
- [X] T031 [P] [US4] Extend `crates/domain/tests/it/{extension_manifest,extension_project}.rs`, `crates/application/tests/it/{extension_manifest,validate,policy_validate,policy_grants}.rs`, `crates/adapter-config/tests/it/manifest_text.rs`, and `crates/adapter-policy/tests/it/`: `[media]`, `[library.<name>]`, `media.variants`, `serve-media` with `media` hosts and each without the other, the help for older host interfaces, reading back what is written, and the fingerprints
- [X] T032 [P] [US4] Write `crates/application/tests/it/library_site.rs` for `site_library` and `list` in contracts/library-api.md: sound, unsigned, not trusted, not granted, damaged, and quarantined plugins (R8); a site without a source reads nothing; the notices `library-not-usable` and `library-not-used`. Extend `crates/application/tests/{render_telemetry,serving_telemetry}.rs` for the field `pictures` and the warning at start
- [X] T033 [P] [US4] Write `crates/whisper/tests/it/{library_pages,library_command}.rs`: the independent test in every place of FR-001, with a picture, a sound, a video, and a document; two sources of one provider and two providers; the server makes no connection (FR-018); the service switched off; the provider taken away from 200 items, not granted, and back (SC-005), without a word of the reference; a provider changed for another without a change of content; a new version with other addresses makes the index anew; the warning at start; `whisper library list` in words and in JSON against its schema

### Implementation

- [X] T034 [US4] Extend `crates/whisper/tests/it/media_timing.rs` for SC-004 with 20 pictures on each page, and add the benchmark `rendering/pictures` in `crates/whisper/tests/benchmarks/rendering.rs`. After T035 to T039, run them with T027, T030, and the benchmarks, and compare with T001 (SC-003, SC-004, SC-007, SC-008), also the memory of an idle server, the time to make the index, and how long the million of T030 takes, which must not lengthen the CI loop of about 15 minutes. Make the code faster if a target is missed. Record the figures in `specs/037-media-references/progress.md`
- [X] T035 [US4] Implement `data-model.md` `AddressForm`, `MediaProvider.description`, `MediaProvider.address`, `MediaProvider.variants`, `MediaProvider.local`, `MediaProvider.values`, `Variants.widths`, `Variants.address`, `LibrarySource.name`, `LibrarySource.plugin`, `LibrarySource.values`, `MediaHosts`, `Library`, and `Shown` in `crates/domain/src/media/{form,provider,library}.rs` (R6, T030)
- [X] T036 [US4] Read `[media]` with the code `media-address` and implement `data-model.md` `Capability::ServeMedia` in `crates/domain/src/extension/{access,capability,manifest,project,version}.rs`, `crates/application/src/extensions/{manifest,offered,tables,check}.rs`, and `crates/adapter-toolchain/src/{cargo,assemblyscript,settings}.rs` (R6, T031)
- [X] T037 [US4] Read sources in `crates/domain/src/configuration/{site,fingerprint}.rs` and `crates/application/src/configuration/{schema,validate,library}.rs`, and grants in `crates/domain/src/policy/{grants,fingerprint,set}.rs`, `crates/application/src/policy/`, and `crates/adapter-policy/src/` (R7, T031)
- [X] T038 [US4] Implement `site_library` and `list` in `crates/application/src/media/{site,list}.rs`, give `data-model.md` `SiteRules.library` to every use of the rules as feature 36 did with components, and put `IndexBuild.library` into `crates/application/src/index/{ports,codec,rebuild}.rs` (R8, R10, T032)
- [X] T039 [US4] Lead references of a library to their addresses in `crates/application/src/index/rendered.rs`, `crates/application/src/visibility/render.rs`, `crates/application/src/themes/facts.rs`, `crates/application/src/feeds/`, `crates/adapter-markup/src/components/shown.rs`, and for settings in `crates/domain/src/setting/value.rs`; without an address, the text or name alone (R8, R13, T033)
- [X] T040 [US4] Report in `crates/whisper/src/{validate,rebuild_index,serve}.rs` and `crates/application/src/serving/start.rs`, add `pictures` to the span `whisper.content.render`, and add `whisper library list` in `crates/whisper/src/{library_list,cli,main}.rs` with `docs/schemas/{library-list,serve}.schema.json` (T033)

**Checkpoint**: sites can keep media with a service.

---

## Phase 6: User Story 3 - Galleries and attachments (Priority: P2)

**Goal**: Any theme can show them, and the default theme and built-in pages do.

**Independent Test**: An item with a gallery and attachments, on the default theme, on a theme of the test's own, and on the built-in pages.

### Tests

- [X] T041 [P] [US3] Write `crates/whisper/tests/it/gallery_pages.rs`: the independent test, with local media, those of a library, and those of a library that cannot be used; order, texts, captions, names, types, and sizes; the same medium twice; an empty gallery; 200 pictures and 50 attachments; on the item's page only, not in listings; a post, a page, and a declared type
- [X] T042 [P] [US3] Extend `crates/application/tests/it/theme_check.rs` and `crates/whisper/tests/it/theme_built_in.rs`: `media-not-shown` for a theme and a child theme, not for one that names them, one that answers with code, or a site without such items; and a taxonomy or field that is named `gallery` or `attachments`
- [X] T043 [P] [US3] Extend the pages that `crates/whisper/tests/it/accessibility.rs` writes for the gate `accessibility` with an item that has a gallery and attachments

### Implementation

- [X] T044 [US3] Give `gallery` and `attachments` to the item of its own page in `crates/application/src/themes/facts.rs`, and reserve both names in `crates/domain/src/content/taxonomy.rs` (R11, T041)
- [X] T045 [US3] Show both in `crates/whisper/default-theme/{templates,assets}/`, `crates/whisper/pages/item.html`, and `crates/whisper/starters/theme/`, and report `media-not-shown` in `crates/application/src/themes/check.rs` (R12, T041, T042, T043)

**Checkpoint**: galleries and attachments are shown.

---

## Phase 7: User Story 5 - The right size for each screen (Priority: P2)

**Goal**: Browsers choose among the variants of a provider.

**Independent Test**: A provider with variants and one without, with the same theme.

### Tests

- [X] T046 [P] [US5] Extend `crates/domain/tests/it/library.rs`: variants narrower than the picture, all if its width is unknown, a picture smaller than each, SVG, GIF, and APNG; local pictures with and without `media.variants`; and `crates/adapter-markup/tests/it/conformance.rs` through the suite: `srcset`, and none where the author gave one of the three attributes (R9)
- [X] T047 [P] [US5] Write `crates/whisper/tests/it/variant_pages.rs`: the independent test in bodies, in the filter `picture` with and without `sizes`, on the default theme and built-in pages; feeds with whole addresses in `srcset`; local pictures through a service (FR-022); a service that is not granted for them
- [X] T048 [P] [US5] Extend `crates/xtask/tests/it/accessibility.rs` and the pages that `crates/whisper/tests/it/accessibility.rs` writes, so that the gate `accessibility` also looks at `currentSrc`: with the window of a telephone, a picture of 4,000 pixels leads to a variant with at most a third of the bytes (SC-006). No service is asked

### Implementation

- [X] T049 [US5] Give variants in `crates/domain/src/media/library.rs`, `crates/adapter-markup/src/finish.rs`, `crates/adapter-templates/src/`, and `crates/application/src/{index/rendered,themes/facts}.rs` (R9, T046, T047)
- [X] T050 [US5] Use the filter with fitting `sizes` in `crates/whisper/default-theme/templates/`, `crates/whisper/pages/`, and `crates/whisper/starters/theme/`, let `crates/xtask/src/accessibility.{rs,js}` report `currentSrc`, and correct what T048 finds (R12, T047, T048)

**Checkpoint**: small screens load small pictures.

---

## Phase 8: User Story 6 - Write a provider (Priority: P2)

**Goal**: A developer declares and tests a provider without a real service.

**Independent Test**: A new project of a provider in each language of the SDK, built and tested as it was created.

### Tests

- [X] T051 [P] [US6] Extend `crates/adapter-config/tests/it/test_file.rs` and `crates/application/tests/it/extension_trial.rs` for `library` in contracts/sdk.md: with it, without it, a value that is missing or not declared, in a plugin that is no provider
- [X] T052 [P] [US6] Write `crates/whisper/tests/it/media_provide.rs`: `extension new --media` in both languages, built, tested, installed, and used on a site; refused for themes; a mistake in the declaration at its place; the provider in the reports of `extension build`, `validate`, `install`, and the start, in words and in JSON, with the lines that the policy and `site.toml` need; and extend `crates/whisper/tests/it/starter.rs`
- [X] T053 [P] [US6] Extend `crates/sdk/tests/it/`, `crates/sdk-test/tests/it/`, and the tests of the npm SDK in `sdk/assemblyscript/`: `Medium` and the new values of `Item`, whole and with parts missing

### Implementation

- [X] T054 [US6] Run tests with `library` in `crates/application/src/extensions/trial/component.rs`, and read them in `crates/adapter-config/src/test_file/`, with `docs/schemas/extension-test.schema.json` (R14, T051)
- [X] T055 [US6] Add the starters in `crates/whisper/starters/` and `--media` in `crates/whisper/src/extension/new.rs`, `crates/whisper/src/cli.rs`, and `crates/application/src/extensions/starter.rs` (R14, T052)
- [X] T056 [US6] Report providers in `crates/whisper/src/extension/{report,validate,install}.rs` and `docs/schemas/extension-report.schema.json` (R14, T052)
- [X] T057 [US6] Add `Medium` to `crates/sdk/src/theme/found.rs` and `sdk/assemblyscript/` (T053)

**Checkpoint**: all stories work.

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T058 [P] Write `crates/whisper/tests/it/media_docs.rs`: the examples for authors, owners, themes, and plugins, taken from the guide's text
- [X] T059 Write `docs/guide/media.md` and its row in `docs/README.md`: references and good texts for authors; libraries for owners, with what a service sees of visitors, what no check can find, and that files in `media/` are public, those of drafts too; media for themes; providers for plugins, without signed addresses; and what differs from WordPress (FR-014, FR-018, FR-028, FR-033, T058)
- [X] T060 [P] Update `docs/guide/{content,configuration,policy,themes,templates,default-theme,components,extensions,usage}.md`, the starters' `README.md`, and `docs/changelog.md`, with every new code, command, and version, and how to correct content without texts
- [X] T061 [P] Update `docs/arc42/{03_context_and_scope,05_building_block_view,06_runtime_view,08_crosscutting_concepts,10_quality_requirements,12_glossary}.md`
- [X] T062 [P] Correct AD-032 and record AD-149 to AD-152 in `docs/arc42/09_architecture_decisions.md`, and R-45, TD-66, and TD-67 in `docs/arc42/11_risks_and_technical_debt.md`
- [X] T063 Regenerate the diagrams with `cargo make generate-diagrams` and check them with `cargo make check-diagrams`, if the model or a flow in `docs/arc42/` changed
- [X] T064 Read every public item that is new or changed for its documentation (XV.7), and every message for what a person can do next, in `crates/{domain,application,adapter-markup,adapter-git,whisper}/src/`
- [X] T065 Check each requirement and success criterion against the table below, and correct what is missing in `specs/037-media-references/tasks.md`
- [X] T066 Try the feature by hand with `whisper serve` on a new site, with `WHISPER_SETTINGS` and `HOME` in a temporary folder, by `docs/guide/media.md`: a missing text, a misspelt name, a gallery, and a library
- [X] T067 Run steps 1 to 6 of `specs/037-media-references/quickstart.md`
- [X] T068 Ask the user who can do steps 8 and 9 of `specs/037-media-references/quickstart.md` (SC-009), and record in `specs/037-media-references/progress.md` what was done and what was not
- [X] T069 When nothing in `crates/whisper/default-theme/` will change any more, ask the user to sign it with their key, and check it with `cargo xtask default-theme check`
- [X] T070 Run the timing tests and random input of step 7 of `specs/037-media-references/quickstart.md`
- [X] T071 Check that a site without a library, a gallery, and attachments has the memory of T001 at rest, in a release build, and record it in `specs/037-media-references/progress.md` (SC-008)
- [X] T072 Check that nothing in `crates/`, `sdk/`, and `docs/` speaks of `library:` as if it were for photos only, or offers to add, change, or copy media with a service (FR-002, FR-023)
- [X] T073 Run the benchmarks, compare with T001, and record the figures of T070 and of this task in `specs/037-media-references/progress.md`
- [X] T074 Run the fast local checks from a clean coverage state: `cargo llvm-cov clean --workspace`, then `cargo xtask check --except timing benchmarks`

---

## Dependencies & Execution Order

- Phase 1 → Phase 2 → US1 → US2 → US4 → US3 and US5 → US6 → Polish.
- In phase 2: T008 before T009; T010 and T011 after T008. T003 before T010.
- In US1: T018 and T019 before T021; T021 before T022; T023 last.
- **US2** needs US1 (T019). **US4** needs US2 for `unknown-library`: T024 tests it with sources that T037 reads, so that part of T024 passes only then.
- In US4: T035 before T036 and T037; T038 after both; T039 and T040 after T038; T034 is measured last, though its tests are written first.
- **US3** needs US1, and US4 for one of its tests. **US5** needs US4. **US6** needs US4, and US5 for its test of variants.
- T030 and T046 change the same file, as T027 and T034 do, and T023, T045, and T050: in the order of their numbers.
- T048 fails until T050, as T043 does until T045.
- T058 fails until T059. T063 to T074 come last, in their order. A change to the default theme after T069 needs another signature.

## Coverage of the Spec

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T005, T013, T024, T033 | T008, T009, T039 |
| FR-002 | T004, T033, T072 | T008 |
| FR-003 | T004, T033 | T008, T037 |
| FR-004 | T004, T005, T041 | T008, T009 |
| FR-005 | T004, T005 | T008, T009 |
| FR-006 | T004, T012, T017 | T008, T018 |
| FR-007 | T012, T013, T014 | T019, T020 |
| FR-008 | T012, T013 | T018, T019 |
| FR-009 | T013, T033 | T009, T039 |
| FR-010 | T012, T013 | T019 |
| FR-011 | T015, T017, T033 | T021, T022, T023 |
| FR-012 | T024, T025 | T028, T029 |
| FR-013 | T004, T024 | T008, T028 |
| FR-014 | T024, T026 | T028, T059 |
| FR-015 | T024, T032 | T028, T038 |
| FR-016 | T030, T031 | T035, T036, T037 |
| FR-017 | T030, T031, T032 | T035, T037 |
| FR-018 | T033 | T039, T059 |
| FR-019 | T033, T034 | T039 |
| FR-020 | T033, T041 | T039 |
| FR-021 | T030, T033 | T035, T037 |
| FR-022 | T046, T047 | T049 |
| FR-023 | T033, T072 | T039 |
| FR-024 | T017 | T021 |
| FR-025 | T006, T007, T015, T016 | T010, T011, T021, T022 |
| FR-026 | T041, T043 | T045 |
| FR-027 | T046, T047 | T049, T050 |
| FR-028 | T017 | T022, T059 |
| FR-029 | T007, T015 | T011, T021 |
| FR-030 | T012, T017 | T018 |
| FR-031 | T032, T033 | T038, T040 |
| FR-032 | T051, T052, T053 | T054 to T057 |
| FR-033 | T058 | T059, T060 |
| SC-001 | T017, T041 | T019, T022, T023 |
| SC-002 | T013, T024 | T019, T028 |
| SC-003 | T027, T034, T070 | T028 |
| SC-004 | T034, T070 | T039 |
| SC-005 | T033 | T039 |
| SC-006 | T048 | T049, T050 |
| SC-007 | T030, T034, T070 | T035 |
| SC-008 | T001, T034, T071, T073 | T021, T038 |
| SC-009 | T068, by hand | T055, T059 |

## Parallel Examples

- Foundation: T004 to T007 together. US1: T012 to T017. US2: T024 to T027. US4: T030 to T033.
- US3: T041 to T043. US5: T046 to T048. US6: T051 to T053. Polish: T058, T060 to T062.

## Implementation Strategy

1. **MVP**: phases 1 to 3: every picture on a site has a text.
2. **For every site**: US2. **For sites with many media**: US4. Then US3, US5, and US6.
3. Speed is measured at T034, before most is built on it.
4. The default theme is signed once, at T069, after all its changes.
5. Everything goes into one pull request, as the feature is finished in one commit and one CI run.
