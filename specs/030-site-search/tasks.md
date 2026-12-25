---

description: "Tasks for feature 030: Site search"
---

# Tasks: Site Search

**Input**: Design documents from `/specs/030-site-search/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: The foundation comes in the order that the user approved: the new engine with everything as it is, then the stored HTML, then search. Search is grouped by user story. P1: US1 to US4; P2: US5 and US6; P3: US7.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US7)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **Coverage**: 100 % on every platform on its own; the two deviations of plan.md, Complexity Tracking, are the only code not measured.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new port, `dyn`, `unsafe`, or crate of ours.** Nothing reads an old `content.redb`.

---

## Phase 1: Setup

- [X] T001 Run `cargo nextest run -p testkit -p adapter-index -p application -p adapter-markup` on the commit where the branch starts, and measure `crates/whisper/tests/it/{index_timing,content_timing,serve_timing}.rs` and the benchmarks in a release build, as the base for T013, T026, and T079. Record the figures in `specs/030-site-search/progress.md`
- [X] T002 Swap the dependency in `Cargo.toml` and `crates/adapter-index/Cargo.toml`: `tantivy` 0.27 without default features, with `mmap` and `lz4-compression`, in place of `redb`; the two reviewed duplicate versions in `deny.toml`, each with its reason (plan.md, Dependency Register). `cargo deny check` passes

---

## Phase 2: Foundation A: the new engine

**Purpose**: `tantivy` does everything that `redb` did, and nothing else changes but contracts/whisper-cli.md, *Changed: commands that read the index*. The present tests are the specification: none of them is changed to pass, except where it names the engine or expects the refusal of a reader.

### Tests

- [X] T003 Extend `crates/testkit/src/conformance/index_store.rs` for contracts/library-api.md, *Suite `index_store`*, without searches and HTML: opening during a rebuild, a reader held through several rebuilds, an index of several segments, the longest keys. Change `crates/testkit/src/fakes/index_store.rs` accordingly, and `crates/testkit/tests/it/index_conformance.rs`
- [X] T004 [P] Rewrite `crates/adapter-index/tests/it/files.rs` for R15: what is `Missing`, an old schema version, damage to each file reported as `Damaged` and repaired by a rebuild, a folder for its owner alone on macOS and Linux (R-38), and 20 replacements under readers, then one without, after which no old file is left. Use `SiteIndex` in `crates/adapter-index/tests/it/{archives,conformance,resolve}.rs`
- [X] T005 [P] Write `crates/adapter-index/tests/it/processes.rs`: a second process reads during rebuilds and sees only whole states; a second rebuild is `InUse`; a rebuild that is killed leaves the last index, and its lock is gone
- [X] T006 [P] Change what the commands promise in `crates/whisper/tests/it/{content_list,content_render,address_resolve,taxonomy_list,type_list,redirect_list,rebuild_index,index_interrupt,index_equivalence}.rs`: they work beside a server and a rebuild, and only `rebuild-index` exits 75

### Implementation

- [X] T007 Implement `crates/adapter-index/src/layout.rs`: data-model.md, *Fields of the index*, without the six fields of words: keys, lists upwards and downwards, tags, and the limit of a key as an error and never a loss (R7) (T003)
- [X] T008 Implement `crates/adapter-index/src/{store,rebuild}.rs`: opening in the order of R15 with all checksums, the private folder, the lock, one commit, `tantivy`'s own merges off, one merge after the commit, and the removal of old files and of a damaged index (T003, T004, T005)
- [X] T009 Implement `crates/adapter-index/src/{reader,lists}.rs`: records by key, every list page by page, and several conditions through tags, with concrete types and no `dyn`, also over several segments (T003, T004)
- [X] T010 Replace `RedbIndex` by `SiteIndex` in `crates/adapter-index/src/lib.rs`, remove `tables.rs`, and raise `INDEX_SCHEMA_VERSION` to 10 in `crates/application/src/index/ports.rs`, with the changed contracts of `IndexStore::open` and `IndexStore::rebuild` in its rustdoc
- [X] T011 Use `SiteIndex` in `crates/whisper/src/{serve,content_list,rebuild_index}.rs`, `crates/whisper/src/extension/test.rs`, and `crates/whisper/tests/benchmarks/{sites,serving}.rs`. Remove the reason `in_use` of commands that only read from their output and from `docs/schemas/`, and refuse a second rebuild as before (T006)
- [X] T012 [P] Write `crates/adapter-index/tests/it/same_everywhere.rs` with a fixed checksum over the keys and lists of one built index, which is the same on every platform and for three orders of adding the items. T038 adds results and scores to it
- [X] T013 Compare with T001: every test of the four crates, `index_timing`, `content_timing`, `serve_timing`, the memory of an idle server, and the benchmarks, with their present limits; and `cargo xtask check --only mobile`, as the engine has to build there too (XVIII). Without the stored HTML, no benchmark of a rebuild may use more than its tolerance. Record the figures in `specs/030-site-search/progress.md`

**Checkpoint**: The suite passes on the new engine. `redb` is out of `Cargo.lock`.

---

## Phase 3: Foundation B: documents of earlier features

**Purpose**: Everything that describes the present system says what is true now (R16; plan.md, *Updates to earlier features*). What tells how a feature was built stays.

- [X] T014 Write `crates/xtask/tests/it/doc_engine.rs`: no file that Git tracks names `redb` but the exceptions of R16 and this test itself. It fails first, and lists what is left
- [X] T015 [P] Update AD-051, AD-053, and AD-055, add AD-118, and read AD-056, AD-058, AD-093, and AD-114, in `docs/arc42/09_architecture_decisions.md`; remove TD-23 and R-25, correct TD-24, TD-25, and TD-50, and add R-37 and TD-57 in `docs/arc42/11_risks_and_technical_debt.md`
- [X] T016 [P] Update `docs/arc42/05_building_block_view.md`, `06_runtime_view.md`, `07_deployment_view.md`, `08_crosscutting_concepts.md`, and `10_quality_requirements.md` in `docs/arc42/` for the engine, and read `workspace.dsl` and the flows for names of it
- [X] T017 [P] Update `docs/contributing/engineering-standards.md` (*Content index*, duplicate versions), `docs/guide/usage.md` (commands beside a server, exit 75), and `docs/changelog.md` (the engine, the index is built again, an old `content.redb` can be deleted)
- [X] T018 [P] Update the files of features 001 and 010 to 013 in the table *Specifications* of plan.md, under `specs/`, with a dated pointer to AD-118 where a decision no longer holds, and one dated line in the `progress.md` of each. For `specs/010-content-index/spec.md` that is spec change 4
- [X] T019 [P] The same for features 014, 015, 018, 023, and 025, under `specs/`, without what the stored HTML changes (T027)

**Checkpoint**: T014 passes, and so does `crates/xtask/tests/it/doc_links.rs`.

---

## Phase 4: Foundation C: stored HTML

**Purpose**: A request reads the HTML of an item instead of converting its Markdown (R17).

### Tests

- [X] T020 [P] Extend `crates/testkit/src/conformance/index_store.rs` and `crates/testkit/src/fakes/index_store.rs`: `put_content` and `content` of contracts/library-api.md, byte for byte with the outline and the moment; none for an unknown item; the digest changes with the HTML
- [X] T021 [P] Write `crates/application/tests/it/stored_content.rs` and extend `crates/application/tests/it/{index_rebuild,serving_rendered}.rs`: random sites with links to visible, scheduled, private, draft, and missing items and to pages below them, at random moments and right before, at, and after one appears, give the bytes of fresh rendering; a counting markup shows that no Markdown is rendered once the moment has come; two rebuilds of one commit at different times are equal; a failure of the index is an error and not a missing page; the stored HTML of an item that visitors do not see at the moment is never answered, neither from the index nor from memory
- [X] T022 [P] Write `crates/adapter-markup/tests/it/schema_version.rs`: a fixed checksum over the HTML of the published examples, with `INDEX_SCHEMA_VERSION`. Its message says to raise the version when the HTML has changed

### Implementation

- [X] T023 Implement `data-model.md` `StoredContent.content` and `StoredContent.from`, `IndexRebuild::put_content`, and `ContentIndex::content` in `crates/application/src/index/{ports,codec,digest,snapshot}.rs`, and in `crates/adapter-index/src/{layout,rebuild,reader}.rs` as a record of its own (T020)
- [X] T024 Make the final HTML in `crates/application/src/index/{rebuild,rendered (new)}.rs`, with the addresses and moments that the rebuild has already computed, and by the same rules for links as `crates/application/src/visibility/render.rs`, which both use. `data-model.md` `IndexBuild` gets the digest of the permitted HTML, and `same_site` in `crates/application/src/visibility/list.rs` compares it (T021)
- [X] T025 Read stored HTML in `SiteView::rendered` in `crates/application/src/serving/view.rs`: first whether visitors see the item, as today, then memory, else stored, else rendering. `whisper content render` goes on rendering afresh, also for hidden items. The validity of what is kept in memory stays right in each case. `whisper.content.renders` tells `made`, `stored`, and `reused` apart (T021)
- [X] T026 Add `rendering/stored-post` to `crates/whisper/tests/benchmarks/rendering.rs`, and to `crates/whisper/tests/it/index_timing.rs` (whose site of 10,000 posts is there already) 1,000 different posts, each asked for once. Measure the rebuild benchmarks again. They will rise by over 5 %: **stop and give the user the numbers** before an entry in `benchmark-explanations.toml` is made. Record them in `specs/030-site-search/progress.md`
- [X] T027 [P] Update for AD-123: AD-066 and the new AD-123 in `docs/arc42/09_architecture_decisions.md`; `docs/arc42/06_runtime_view.md` and `docs/arc42/08_crosscutting_concepts.md` (*Reuse of Rendered Content*); R-38 in `docs/arc42/11_risks_and_technical_debt.md`; P-10 in `docs/arc42/10_quality_requirements.md`; FR-001 of `specs/010-content-index/spec.md` (spec change 6); and the files of features 016, 018, and 025 in the table of plan.md, with their `progress.md`

**Checkpoint**: Quickstart 1 and 2 pass. A site behaves as before, on the new engine and with stored HTML.

---

## Phase 5: Foundation D: what every story needs of search

**Purpose**: Words without the rules of a language, settings, and the port. No address answers yet.

### Tests

- [X] T028 [P] Write `crates/domain/tests/it/search_words.rs` for R4 and R6 without own letters of a language: cases for each step, scripts without spaces, Tamil, and texts that stay apart; the properties that a word always finds itself, and that case, encoding, and accents change nothing
- [X] T029 [P] Write `crates/domain/tests/it/search_terms.rs` for data-model.md, *Reading a search*, and the edge cases of spec.md: quotes, a missing end, `-`, only `-`, repeated words, 200 characters and 10 words from both sides; any text gives a search within the limits; `Typed` never shows its text
- [X] T030 [P] Write `crates/domain/tests/it/search_rank.rs` for R8: each weight, length, rare words, two stems counted once, ties by date and address, items without a date, whole numbers at their largest
- [X] T031 [P] Write `crates/application/tests/it/search_config.rs` for every row of contracts/configuration.md, and extend `crates/domain/tests/it/fields.rs` for `searchable`
- [X] T032 [P] Extend `crates/testkit/src/conformance/markup.rs` for `ContentMarkup::inspect`: its words are those of what `render` shows, descriptions of images included. Write the property test in `crates/adapter-markup/tests/it/text.rs` — replaced: the words come from the stored HTML (`RenderedContent::text()`, research R6), so the port and its suite do not change
- [X] T033 [P] Extend `crates/testkit/src/conformance/index_store.rs` for `ContentIndex::search` against a plain comparison of every item: words, stems, phrases, beginnings, words left out, kinds, each selection, both orders, pages, moments, several segments, and an index without words

### Implementation

- [X] T034 Implement `crates/domain/src/search.rs` and `crates/domain/src/search/{word,terms,items}.rs`: `data-model.md` `Word`, `Stem`, `SearchTerms`, `Typed`, `Sought`, `Place`, and `ItemWords`, with a `compile_fail` doctest that a `Word` cannot be made by hand (T028, T029)
- [X] T035 Implement `crates/domain/src/search/rank.rs`: `data-model.md` `Score`, by R8 (T030)
- [X] T036 Implement the settings: `data-model.md` `Language` in `crates/domain/src/search/language.rs` on `icu_locale_core` (in `Cargo.toml` and `crates/domain/Cargo.toml`); `data-model.md` `SiteConfiguration.language`, `SiteConfiguration.search` with `SearchSettings.base`, `SearchSettings.enabled`, and `SearchSettings.left_out`, and `FieldDeclaration.searchable`, in `crates/domain/src/{configuration,content}/` and `crates/application/src/configuration/{document,fields,problem,schema,search (new)}.rs` (T031)
- [X] T037 Give the text in `MarkupReport` of `crates/application/src/markup.rs`, `crates/adapter-markup/src/markdown.rs`, and `crates/testkit/src/fakes/markup.rs` (T032) — replaced with T032
- [X] T038 Collect words at a rebuild: `data-model.md` `IndexedItem.words` in `crates/application/src/index/{ports,rebuild,codec,digest,snapshot}.rs`, from the texts of FR-002 with the terms above an item's own; the language and whether there is search in `data-model.md` `IndexBuild`, compared by `same_site`; the six fields of words in `crates/adapter-index/src/{layout,rebuild}.rs`, empty when search is off (T033)
- [X] T039 Implement `ContentIndex::search` in `crates/adapter-index/src/search.rs` and `crates/testkit/src/fakes/index_store.rs`: visible items first (R9), matches, `rank`, the page. Extend `crates/adapter-index/tests/it/same_everywhere.rs` by one checksum over results and scores of 2,000 searches (FR-014) (T033)

**Checkpoint**: Quickstart 4 passes: both suites, against fakes and adapters.

---

## Phase 6: User Story 1 - A visitor finds what they look for (Priority: P1) 🎯 MVP

**Goal**: `/search/?q=…` answers on the built-in pages, best match first.

**Independent Test**: Serve a few posts without a theme. The search address lists exactly the items that have the words, in the expected order.

### Tests for User Story 1

- [X] T040 [P] [US1] Extend `crates/domain/tests/it/addresses.rs` and `crates/application/tests/it/{resolve,permalink_config}.rs`: `Target::Search`, its pages, `Reserved::SearchBase`, none when search is off
- [X] T041 [P] [US1] Write `crates/application/tests/it/search_question.rs` for `search::search` of contracts/library-api.md: pages, totals, no words, kinds left out, each error, and `SearchPlaces` by R10 without real time: the limit of running and waiting searches, a waiter that gets a place, and one that does not
- [X] T042 [P] [US1] Write `crates/whisper/tests/it/search_page.rs`: every row of contracts/http.md but `/?s=`; scenarios 1 to 7 of US1; characters of HTML in a search; the box on the front page and on the search page, with a label and without scripts; `noindex`; telemetry; a server that is asked while the index is replaced gives a page of one state (FR-028)

### Implementation for User Story 1

- [X] T043 [US1] Implement `data-model.md` `Permalinks.search`, `Target::Search`, and `Reserved::SearchBase` in `crates/domain/src/address.rs`, `crates/domain/src/address/{target,structure}.rs`, and `crates/application/src/visibility/resolve.rs` (T040)
- [X] T044 [US1] Implement `data-model.md` `SearchQuestion`, `SearchPage`, `SearchPlaces`, and `SearchError`, and `search`, in `crates/application/src/search.rs`, with the span and metrics of contracts/http.md (T041)
- [X] T045 [US1] Give the query to `Answers::find` in `crates/application/src/serving/{answer,view}.rs` and answer the search address there; 503 with `Retry-After` and `noindex` in `crates/adapter-http/src/respond.rs` (T042)
- [X] T046 [US1] Add the search page and the box to the built-in pages: `crates/whisper/pages/search.html` and the `layout.html` and `listing.html` beside it, `crates/application/src/themes/built_in.rs`, and `crates/whisper/src/serve.rs`, which owns the `SearchPlaces` (T042)

**Checkpoint**: A site without a theme and without a language can be searched.

---

## Phase 7: User Story 2 - A search knows the site's language (Priority: P1)

**Goal**: Forms, own letters, and common words of 18 languages.

**Independent Test**: The same words in sites of different languages and of none: each finds its own forms, the last only the words themselves.

### Tests for User Story 2

- [X] T047 [P] [US2] Write `crates/domain/tests/it/search_languages.rs`: at least 20 published pairs and 5 unrelated ones for each language of FR-009 (SC-009), the own letters of R4, common words in and out of quotes, both stems of R3, codes of regions, `nb`, `nn`, and `no`, a language without rules, and the checksum of R2 over the rules
- [X] T048 [P] [US2] Write `crates/whisper/tests/it/search_languages.rs`: scenarios 1 to 6 of US2, an index of another language that is not used, and the notice of `whisper validate`
- [X] T049 [P] [US2] Write `crates/whisper/tests/it/search_collection.rs` with its texts in `crates/whisper/tests/fixtures/search/`: at least 30 searches with known best answers in English and two other languages (SC-006). The answers are written down before the first run

### Implementation for User Story 2

- [X] T050 [US2] Implement `data-model.md` `Rules` in `crates/domain/src/search/{rules,stems}.rs` on `frostem` (`Cargo.toml`, `crates/domain/Cargo.toml`, exact version, 18 features; its exception to III.3 in `docs/contributing/engineering-standards.md`), private to the module (T047)
- [X] T051 [US2] Add the lists of common words of R5 in `crates/domain/src/search/common/*.txt` with the licence of the Snowball lists beside them, and use rules, own letters, and lists in `crates/domain/src/search/{word,terms}.rs` (T047)
- [X] T052 [US2] Give the notice for a missing language and one without rules in `crates/application/src/configuration/validate.rs` and `crates/whisper/src/validate.rs` (T048)
- [X] T053 [US2] Reach the targets of SC-006 with T049. If weights change, change them in `crates/domain/src/search/rank.rs` and R8, never the collection or its targets

---

## Phase 8: User Story 3 - A search never tells what visitors may not see (Priority: P1)

**Goal**: Hidden items change nothing, and searches are recorded nowhere.

**Independent Test**: Search for a word of hidden items only, before and after a scheduled one appears, and compare with a site without them.

- [X] T054 [P] [US3] Write `crates/application/tests/it/random_searches.rs` and its generator `crates/testkit/src/random_searches.rs`: random sites and searches against a plain comparison, and equal bytes when hidden items of every kind of hiding are added (SC-007); a small number in the normal run
- [X] T055 [P] [US3] Write `crates/application/tests/it/random_searches_timing.rs`: the 10,000 of SC-007 in a release build (T054)
- [X] T056 [P] [US3] Write `crates/whisper/tests/it/search_hidden.rs`: scenarios 1 to 3 of US3, on the page and in its number of pages, at the exact moment of a scheduled post
- [X] T057 [P] [US3] Write `crates/whisper/tests/it/search_private.rs`: a marked word is searched for with good, bad, and too many searches, and is in no log, trace, metric, or error (FR-016)
- [X] T058 [US3] Make T054 to T057 pass, each with 0 differences, by correcting `crates/{domain,application,adapter-index}/src/search*`; a case that a random site found is kept as a test of its own

---

## Phase 9: User Story 4 - A theme shows the search its own way (Priority: P1)

**Goal**: Page kind `search`, and two facts about the site in every template.

**Independent Test**: A theme with a route for searches shows them in its template; one without answers with its handler for everything else.

### Tests for User Story 4

- [X] T059 [P] [US4] Extend `crates/domain/tests/it/{theme_routes,extension_manifest}.rs` and `crates/application/tests/it/{theme_answer,theme_facts,theme_failures,theme_check}.rs` for contracts/host-interface.md: the kind, what was found, `site.language`, `site.search`, a theme made for 0.3.6, one that fails, and a theme's own route in the way
- [X] T060 [P] [US4] Write `crates/whisper/tests/it/search_theme.rs`: scenarios 1 to 5 of US4, with fixtures in both languages in `crates/whisper/tests/fixtures/sdk/`; a theme that sets `X-Robots-Tag` itself; the starter theme in both languages
- [X] T061 [P] [US4] Extend `crates/sdk/tests/it/{dispatch,theme_found}.rs` and `crates/sdk-test/tests/it/run.rs` for contracts/sdk.md: the route, `Found`, the site's facts, and the search page in a test file

### Implementation for User Story 4

- [X] T062 [US4] Add `PageKind::Search` in `crates/domain/src/theme/kind.rs` and version 0.3.7 in `crates/domain/src/extension/version.rs`, and what a page tells in `crates/application/src/themes/{facts,answer}.rs` (T059)
- [X] T063 [US4] Add the route and the facts to `crates/sdk/src/theme/{site,found,section}.rs`, `crates/sdk/src/{dispatch,host}.rs`, and `sdk/assemblyscript/assembly/{theme,site,host}.ts`, and the site's language and `[search]` to `crates/adapter-config/src/test_file.rs` and `crates/sdk-test/src/toml.rs` (T061)
- [X] T064 [US4] Add the search page, its route, a box in the layout, and a test to the starter theme in both languages, in `crates/whisper/starters/{theme,rust-theme,assemblyscript-theme}/` (T060)

**Checkpoint**: All P1 stories work.

---

## Phase 10: User Story 5 - A theme searches for itself (Priority: P2)

**Goal**: Lookups with `words`.

**Independent Test**: A handler asks for items of one type with some words and a category, and gets those, best first.

- [X] T065 [P] [US5] Extend `crates/domain/tests/it/theme_lookup.rs`, `crates/application/tests/it/{theme_lookups,theme_hidden}.rs`, and `crates/testkit/src/random_calls.rs` for contracts/host-interface.md, *Lookups*: every field with words, both orders, each refusal, all kinds, places that are taken, and that such a lookup counts as one
- [X] T066 [P] [US5] Extend `crates/whisper/tests/it/search_theme.rs` and `crates/sdk/tests/it/theme.rs`: scenarios 1 to 4 of US5 in both languages, without the capability too; both SDKs send the same lookup, in `crates/whisper/tests/it/theme_parity.rs`
- [X] T067 [US5] Implement `data-model.md` `LookupItems.kind`, `LookupItems.words`, and `LookupItems.by_date`, with their `LookupProblem`, in `crates/domain/src/theme/lookup.rs`, and answer them with `search::search` in `crates/application/src/themes/lookup.rs` (T065)
- [X] T068 [US5] Add `words`, `all`, and `newest` to `crates/sdk/src/theme/` and `sdk/assemblyscript/assembly/theme.ts` (T066)

---

## Phase 11: User Story 6 - The owner decides what is searched (Priority: P2)

**Goal**: Searchable fields, kinds left out, another address, no search at all, and old links from WordPress.

**Independent Test**: Leave a type out, and turn searching off, each on its own, and look for what remains.

- [X] T069 [P] [US6] Write `crates/whisper/tests/it/search_settings.rs`: scenarios 1 to 5 of US6, `/?s=` with every row of contracts/http.md, and a site that turns search off: 404 at the address, no field of words in the index, and `site.search` missing
- [X] T070 [P] [US6] Extend `crates/application/tests/it/{address_report,redirect_check,theme_check}.rs` and `crates/whisper/tests/it/validate.rs` for FR-026: content, a listing, an archive, a redirect, and a theme's own address in the way, each named with `search.base`
- [X] T071 [US6] Lead `/?s=` to the search page in `crates/application/src/serving/answer.rs`, and report what is in the way in `crates/application/src/content/addresses.rs` and `crates/application/src/themes/check.rs` (T069, T070)

---

## Phase 12: User Story 7 - The administrator sees what visitors find (Priority: P3)

**Goal**: `whisper search`.

**Independent Test**: The command prints the results that the search page has, for a moment.

- [X] T072 [P] [US7] Write `crates/whisper/tests/it/search_command.rs` for contracts/whisper-cli.md: text, JSON against `docs/schemas/search.schema.json`, each option and exit, words after `--`, what was ignored, the order of the page, another moment, and beside a running server
- [X] T073 [US7] Implement `crates/whisper/src/{search (new),cli,main}.rs` and `docs/schemas/search.schema.json` (T072)

---

## Phase 13: Polish

- [X] T074 [P] Write `crates/whisper/tests/it/search_timing.rs` for SC-001 to SC-004: 50 visitors, the costliest search, readers beside 10 costly searchers, and a rebuild with search and stored HTML in under 60 seconds
- [X] T075 [P] Add the benchmark `search/words` in `crates/whisper/tests/benchmarks/search.rs` and its list in `crates/whisper/tests/benchmarks/main.rs`
- [X] T076 [P] Write the guides (FR-029): searching for owners in `docs/guide/configuration.md`, for authors of themes in `docs/guide/themes.md` and `docs/guide/extensions.md`, the command in `docs/guide/usage.md`, and `docs/changelog.md`; the examples are checked by `crates/whisper/tests/it/search_docs.rs`
- [X] T077 [P] Update arc42 for search: AD-119 to AD-122 in `docs/arc42/09_architecture_decisions.md`, R-36, TD-55, and TD-56 in `11_risks_and_technical_debt.md`, §6 of `03_context_and_scope.md`, the concept of search and §8.13 in `08_crosscutting_concepts.md`, `05`, `06`, `10`, and `12`, all in `docs/arc42/`. Regenerate the diagrams only if the model changed
- [X] T078 [P] Check that `search_timing` and `random_searches_timing` are selected by the `timing` guardrail through their names (`cargo xtask check --only timing` lists them), and give the new functions of the AssemblyScript SDK their fixtures, so that `cargo xtask check --only source-rules allowlist` passes
- [X] T079 Run the new and the changed timing tests by name and alone in a release build, and compare all benchmarks with T001. Where search is off, only the entry of T026 may explain a rise (SC-005). If something is over its limit, make the code faster
- [X] T080 Walk through quickstart.md with a `WHISPER_SETTINGS` of its own, and time the box of SC-008 with the guide alone. Say in `specs/030-site-search/progress.md` who did it: an agent's time is no proof of SC-008
- [X] T081 Run the fast local checks from a clean coverage state (`cargo llvm-cov clean --workspace`, `cargo xtask check --except timing benchmarks`), and correct what they find

---

## Dependencies

```text
Setup → A engine → B documents ─┐
                 → C stored HTML → D foundation of search → US1 → US2, US3, US4 → US5
                                                                → US6, US7
                                                                all → Polish
```

- A is finished, with T013, before C or D begins. B can go beside C; T027 follows T015, T016, and T018, as it changes the same files.
- US2, US3, US4, US6, and US7 need only US1. US5 needs the handlers and SDK files of US4.
- Tasks on the same file run one after the other, also across phases: `conformance/index_store.rs` (T003, T020, T033), `index/ports.rs` (T010, T023, T038), `serving/answer.rs` (T045, T071).

## Parallel Examples

- **A**: T004, T005, and T006 after T003.
- **D**: T028 to T033 together; then T034 and T037, then T035 and T036.
- **US1**: T040, T041, and T042. **US2**: T047, T048, and T049. **US3**: T054, T056, and T057.
- **US4**: T059, T060, and T061. **US5**: T065 and T066. **US6**: T069 and T070.
- **After US1**: US2, US3, US6, and US7 beside each other.

## Implementation Strategy

1. **The foundation is useful alone.** After Phase 4 the site works as before, faster for pages that are not in memory, and with commands beside a server. If T013 fails, the work stops there, before anything depends on the engine.
2. **MVP**: Phases 1 to 6: searching by the words themselves, on the built-in pages.
3. **Then** the other P1 stories, P2, P3, and polish.

## Coverage of the Specification

| Requirement | Tasks |
|---|---|
| FR-001 | T033, T039, T041, T042, T044 |
| FR-002 | T031, T032, T036, T037, T038, T069 |
| FR-003 | T028, T034, T047, T051 |
| FR-004 | T028, T047, T050 |
| FR-005 | T029, T033, T034, T039 |
| FR-006 | T028, T033, T034, T039 |
| FR-007 | T029, T034, T041, T044, T074 |
| FR-008 | T031, T036 |
| FR-009 | T047, T048, T050, T052 |
| FR-010 | T047, T051 |
| FR-011 | T059, T062, T063 |
| FR-012 | T030, T035, T049, T053 |
| FR-013 | T030, T035 |
| FR-014 | T012, T039 |
| FR-015 | T033, T039, T054, T055, T056 |
| FR-016 | T029, T034, T042, T044, T057 |
| FR-017 | T040, T042, T043, T045 |
| FR-018 | T042, T046, T059 |
| FR-019 | T042, T045, T060 |
| FR-020 | T069, T071 |
| FR-021 | T059, T060, T062, T063 |
| FR-022 | T059, T060, T062 |
| FR-023 | T065, T066, T067 |
| FR-024 | T060, T061, T063, T064, T066, T068 |
| FR-025 | T031, T036, T041, T069 |
| FR-026 | T070, T071 |
| FR-027 | T072, T073 |
| FR-028 | T003, T005, T008, T038, T042 |
| FR-029 | T076 |
| SC-001, SC-002, SC-003, SC-004 | T074, T079 |
| SC-005 | T001, T013, T069, T079 |
| SC-006 | T049, T053 |
| SC-007 | T054, T055 |
| SC-008 | T080 |
| SC-009 | T047 |
| Replacing `redb` (AD-118, spec change 4) | T002 to T019 |
| Stored HTML (AD-123, spec changes 5 and 6) | T020 to T027 |
