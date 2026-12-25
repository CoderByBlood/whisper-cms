---

description: "Tasks for feature 031: Feeds"
---

# Tasks: Feeds

**Input**: Design documents from `/specs/031-feeds/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story, in their order. P1: US1 to US4; P2: US5 to US9. The cost under load (US5) is measured before themes and plugins are added.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US9)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **Coverage**: 100 % on every platform on its own; the two deviations of plan.md, Complexity Tracking, are the only code not measured.
- **Rustdoc**: every public item states its behavior, errors, and effects (XV.7).
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new crate of ours, `dyn`, or `unsafe`.** The only new dependency is `roxmltree`.

---

## Phase 1: Setup

- [X] T001 Measure the benchmarks and `crates/whisper/tests/it/{serve_timing,index_timing,search_timing}.rs` in a release build on the commit where the branch starts, as the base for T044 and T085. Record the figures in `specs/031-feeds/progress.md`
- [X] T002 [P] Add `roxmltree` 0.21 to `Cargo.toml` and `crates/adapter-markup/Cargo.toml` (plan.md, Dependency Register). `cargo deny check` passes

---

## Phase 2: Foundational

**Purpose**: Rules, settings, addresses, XML templates, and the port. No address answers yet.

### Tests

- [X] T003 [P] Write `crates/domain/tests/it/feed_identity.rs` for R4: fixed values, version and variant of the UUID, equal for `http` and `https`, different for another host, port, base path, kind, and file, and the property that no two items of a random site share one
- [X] T004 [P] Write `crates/domain/tests/it/feed_path.rs` for R1: each ending, canonical or not, another word, no ending, only a word that begins like it, and encoded segments
- [X] T005 [P] Write `crates/domain/tests/it/html_whole.rs` for R8: each attribute that holds an address, `srcset`, `/…`, `#…`, absolute addresses, a site below a path, and text that only looks like an attribute; the property test against `html5ever` over random cleaned HTML in `crates/adapter-markup/tests/it/whole.rs`
- [X] T006 [P] Write `crates/application/tests/it/feeds_config.rs` for the first four rows and the last one of contracts/configuration.md, and extend `crates/application/tests/it/{permalink_config,index_codec}.rs` for the feed's word in the build record and `same_site`
- [X] T007 [P] Extend `crates/testkit/src/conformance/template_engine.rs`, `crates/testkit/src/fakes/templates.rs`, `crates/testkit/tests/it/{templates_conformance,random_templates}.rs`, and `crates/adapter-templates/tests/it/escaping.rs` for R6: a value in text and in both sorts of quotes, characters that XML cannot hold, each refused place with its position, mixing XML and HTML, the filters `rss_date` and `atom_date`, and no filter that leaves out escaping; random values never change the elements of a document
- [X] T008 Declare the port `FeedMarkup` in `crates/application/src/feeds/ports.rs` with its rustdoc, and with it the types that it takes and gives, `data-model.md` `Given`, `FeedFault`, and `CheckedFeed` (needs T010). Write its suite `crates/testkit/src/conformance/feed_markup.rs` for `check`: a correct feed of each format, one broken feed for each rule of contracts/host-interface.md, *What is checked*, a document type with entities, a declared encoding other than UTF-8 (R11), 100,000 elements inside each other, texts that WhisperCMS gave, and random texts that never panic. `insert` follows in T069
- [X] T009 [P] Write `crates/application/tests/it/costly_places.rs`: searches and feeds share places, a feed that waits longer than R15 allows is `Busy`, and a holder of a place can search without a second one

### Implementation

- [X] T010 Implement `crates/domain/src/feed.rs` and `crates/domain/src/feed/{format,identity,limits}.rs`: `data-model.md` `FeedFormat`, `FeedOf`, `Feed`, `Identity`, and `FeedLimits`, with `compile_fail` doctests that a feed of a page and an identity by hand cannot be made (T003)
- [X] T011 Implement `RequestPath::split_feed` in `crates/domain/src/address/request.rs` (T004)
- [X] T012 Implement `html::whole` in `crates/domain/src/html/whole.rs` (T005)
- [X] T013 Implement the settings: `data-model.md` `Permalinks.feeds` in `crates/domain/src/address/structure.rs` with its part in the check of equal bases; `data-model.md` `FeedSettings.entries` and `FeedSettings.text` in `crates/domain/src/configuration/`; reading and problems in `crates/application/src/configuration/{feeds (new),permalinks,schema,init,validate}.rs`; the build record in `crates/application/src/index/codec.rs`, and `INDEX_SCHEMA_VERSION` 11 in `crates/application/src/index/ports.rs` (T006)
- [X] T014 Implement XML templates: `data-model.md` `TemplateName` in `crates/domain/src/template/name.rs`; whether a template is XML by `data-model.md` `Template` in `crates/application/src/templates.rs`; the reader of places in `crates/adapter-templates/src/xml.rs`, used by `analyse.rs`, `escape.rs`, `graph.rs`, and `rewrite.rs` there; the filters in `crates/domain/src/template/filters.rs` and `crates/adapter-templates/src/filters.rs`; the fake (T007)
- [X] T015 Implement `FeedMarkup::check` in `crates/adapter-markup/src/feed.rs` and `crates/adapter-markup/src/feed/check.rs` on `roxmltree`, and in `crates/testkit/src/fakes/feed_markup.rs` with a small reader of its own, so that tests elsewhere have a second, independent one. Run the suite in `crates/testkit/tests/it/feed_markup_conformance.rs` and `crates/adapter-markup/tests/it/conformance.rs` (T008)
- [X] T016 Rename `SearchPlaces` to `data-model.md` `CostlyPlaces`, in `crates/application/src/places.rs`, and lend a held place to lookups (T009)

**Checkpoint**: `cargo nextest run -p domain -p application -p testkit -p adapter-markup -p adapter-templates` passes. A site behaves as before.

---

## Phase 3: User Story 1 - A visitor follows the site (Priority: P1) 🎯 MVP

**Goal**: `/feed/` and `/feed/atom/` answer with the built-in feed, and built-in pages name them.

**Independent Test**: Serve a site without a theme; a reader finds the feed from the front page and shows the posts.

### Contract tests

- [X] T017 [P] [US1] Write `crates/application/tests/it/feed_entries.rs` for R2: newest first, equal dates as in listings, sticky posts, an item without a date, at most the asked number, no posts
- [X] T018 [P] [US1] Write `crates/application/tests/it/feed_built_in.rs` for the facts by R5, R7, R8, and R10, with fakes: FR-006 (the text is the one of the page, with whole addresses), a feed without entries, a post without an excerpt, texts over the limit, and hundreds of terms. Write `crates/adapter-templates/tests/it/feed_built_in.rs`, which makes feeds with the real engine and the templates in `crates/whisper/pages/` and reads them with the reader of T015: every part of both formats, control characters, titles with `<` and `&`, a site without a description or a language, and the worst case of R10
- [X] T019 [P] [US1] Write `crates/whisper/tests/it/feeds_page.rs` for contracts/http.md: both addresses of the site's feed, types, headers, policy, `HEAD`, other methods, the address without `/`, 404 below pages, items, dates, searches, and numbered pages, and the two `link` elements on every built-in page
- [X] T020 [P] [US1] Write random sites and the plain comparison of every item in `crates/testkit/src/random_feeds.rs`, with a test in `crates/testkit/tests/it/random_feeds.rs`; use them in `crates/adapter-templates/tests/it/random_feeds.rs`, and in `random_feeds_timing.rs` beside it for 10,000 sites (SC-004): the entries are those of the comparison, each feed is valid by the reader of T015, and hidden items change no byte. A small number runs in the normal run. `crates/adapter-markup/tests/it/conformance.rs` shows for the same feeds that both readers agree

### Implementation

- [X] T021 [US1] Add `Target::Feed` and `Addresses::feed` in `crates/domain/src/address/{target,site}.rs`, and resolve `feed/` and `feed/atom/` of the home address in `crates/application/src/visibility/resolve.rs` (R1)
- [X] T022 [US1] Implement `Visitors::entries` in `crates/application/src/visibility.rs` and `crates/application/src/visibility/list.rs` for posts (T017)
- [X] T023 [US1] Implement `data-model.md` `Entry` and `FeedFacts` in `crates/application/src/feeds/facts.rs` with the budgets of `data-model.md` `FeedLimits`, sharing `item()` and the excerpt with `crates/application/src/themes/facts.rs` (T018)
- [X] T024 [US1] Write `crates/whisper/pages/feed.rss.xml` and `crates/whisper/pages/feed.atom.xml`, compile them in `crates/application/src/themes/built_in.rs`, and implement `feeds::make` for the built-in feed in `crates/application/src/feeds/make.rs`, holding one of `CostlyPlaces` (T018)
- [X] T025 [US1] Answer feeds in `crates/application/src/serving/answer.rs` and `crates/adapter-http/src/{respond,page}.rs` by R14, with 503 as contracts/http.md says, and wire `FeedMarkup` in `crates/whisper/src/serve.rs` (T019)
- [X] T026 [US1] Name the feeds in `crates/whisper/pages/layout.html`, through `site.feeds` of the facts in `crates/application/src/themes/facts.rs` (T019)
- [X] T027 [US1] Extend `crates/application/tests/serving_telemetry.rs` and the spans in `crates/application/src/feeds/make.rs` for contracts/http.md, *Telemetry*

**Checkpoint**: A site has a feed.

---

## Phase 4: User Story 2 - A feed never tells what visitors may not see (Priority: P1)

**Goal**: Hidden items change nothing.

**Independent Test**: Two sites, one with hidden items added, answer with the same bytes.

### Contract tests

- [X] T028 [P] [US2] Write `crates/whisper/tests/it/feeds_hidden.rs`: with drafts, private, and scheduled posts, and pages below hidden ones, both feeds, their headers, and `ETag` are byte for byte those of the site without them; a scheduled post is there from its moment on; a withdrawn one is gone; the text of a post does not link to a hidden item
- [X] T029 [P] [US2] Extend `crates/testkit/src/random_feeds.rs` and `crates/adapter-templates/tests/it/random_feeds.rs`: the moments right before, at, and after an item appears, and the same feed for the same content and moment, whatever the order of adding items (FR-009). A fixed checksum over a sample feed in each format holds on every platform

### Implementation

- [X] T030 [US2] Correct in `crates/application/src/{feeds,visibility}/` whatever T028 and T029 find, and state in the rustdoc of `Visitors::entries` that nothing hidden is counted

**Checkpoint**: Safe to show to visitors.

---

## Phase 5: User Story 3 - A visitor follows one subject or one author (Priority: P1)

**Goal**: Feeds of terms, authors, and declared types.

**Independent Test**: The feed of a term has the items of its archive, and the page of the archive names it.

### Contract tests

- [X] T031 [P] [US3] Extend `crates/application/tests/it/feed_entries.rs` and `crates/testkit/src/random_feeds.rs`: terms with several kinds, terms below, authors, dated and hierarchical declared types, a type without a listing, and items without a date in each
- [X] T032 [P] [US3] Write `crates/whisper/tests/it/feeds_archives.rs`: titles, descriptions, and addresses of what is listed, 404 for unknown and empty ones as at the archive, recipes not in the site's feed, and both feeds named on the page of an archive
- [X] T033 [P] [US3] Extend `crates/whisper/tests/it/address_resolve.rs` for contracts/whisper-cli.md, and `docs/schemas/address-resolution.schema.json`

### Implementation

- [X] T034 [US3] Resolve feeds of `data-model.md` `FeedOf` in `crates/application/src/visibility/resolve.rs`, and list them in `crates/application/src/visibility.rs`, hierarchical kinds by reading and sorting as R2 says (T031, T032)
- [X] T035 [US3] Give `found.feeds` in `crates/application/src/themes/facts.rs`, name them in `crates/whisper/pages/listing.html`, and give the facts about terms, authors, and types in `crates/application/src/feeds/facts.rs` (T032)
- [X] T036 [US3] Print feeds in `crates/whisper/src/address_resolve.rs` (T033)

**Checkpoint**: Every archive has a feed exactly when it exists.

---

## Phase 6: User Story 4 - Readers keep what they know (Priority: P1)

**Goal**: Stable identities, and the other addresses of WordPress.

**Independent Test**: After changes of a post and of the structure of addresses, each identity is the same.

### Contract tests

- [X] T037 [P] [US4] Write `crates/whisper/tests/it/feeds_identity.rs`: the identities in all feeds and both formats after changes of title, text, slug, date, terms, `permalinks.posts`, and `http` to `https` (FR-010); `updated` in Atom and the place of the entry after an update
- [X] T038 [P] [US4] Write `crates/application/tests/it/feed_redirects.rs` for R1: other spellings at every sort of page, `/?feed=` with each value, an unknown one, and others beside it, declared and automatic redirects of archives, a declared one to another site, a chain, and stored addresses that win

### Implementation

- [X] T039 [US4] Implement the other spellings and the redirects of archives in `crates/application/src/visibility/resolve.rs`, and `/?feed=` in `crates/application/src/serving/answer.rs` (T038)
- [X] T040 [US4] Correct in `crates/application/src/feeds/facts.rs` whatever T037 finds

**Checkpoint**: A site from WordPress keeps its readers.

---

## Phase 7: User Story 5 - Many readers cost little (Priority: P2)

**Goal**: SC-001 to SC-003 for the built-in feed.

**Independent Test**: Pages keep their speed while 50 readers ask for the largest feed.

### Contract tests

- [X] T041 [P] [US5] Extend `crates/whisper/tests/it/feeds_page.rs`: 304 with the present version, under 1 KB (SC-003), and 200 after a change of content, of a setting, and at the moment of a scheduled post
- [X] T042 [P] [US5] Write `crates/whisper/tests/it/feeds_timing.rs`: SC-001 for the site's feed and a term, SC-002 with 100 entries and full texts, and the feed of a hierarchical type with 10,000 items (R2)
- [X] T043 [P] [US5] Extend `crates/adapter-http/tests/it/pages.rs` for a feed that waits for memory, and `crates/whisper/tests/it/feeds_page.rs` for 503 when all places are taken

### Implementation

- [X] T044 [US5] Add the benchmark `serving/feed` to `crates/whisper/tests/benchmarks/serving.rs`, measure against T001, and make the code in `crates/application/src/feeds/` and `crates/domain/src/html/whole.rs` faster until T042 passes. If a target cannot be met by code within the plan, such as R2's list by date, stop and give the user the numbers. Record the figures in `specs/031-feeds/progress.md`

**Checkpoint**: The base is fast enough for what follows.

---

## Phase 8: User Story 6 - The owner decides what a feed gives (Priority: P2)

**Goal**: `[feeds]`, off, and what is in the way.

**Independent Test**: Each setting changes the feed as documented, and validation names conflicts.

### Contract tests

- [X] T045 [P] [US6] Write `crates/whisper/tests/it/feeds_settings.rs`: defaults, summaries with the full text nowhere in the answer, 1 and 100 entries, another word, and off: 404, `/?feed=` left alone, no page names a feed
- [X] T046 [P] [US6] Extend `crates/application/tests/it/{address_report,feeds_config}.rs` for FR-018 and R3: a page, a post, an archive, a listing, a redirect, and a theme's own address in the way of each sort of feed and spelling, and none when feeds are off

### Implementation

- [X] T047 [US6] Use the settings in `crates/application/src/feeds/{facts,make}.rs` (T045)
- [X] T048 [US6] Add `Reserved::Feed` to `crates/domain/src/address/{target,site}.rs` and report conflicts in `crates/application/src/content/addresses.rs`, `crates/application/src/configuration/validate.rs`, and `crates/application/src/themes/check.rs` (T046)
- [X] T049 [US6] Add `[feeds]` to the starter file in `crates/application/src/configuration/init.rs` and to `docs/guide/configuration.md`, which `crates/application/tests/it/configuration_docs.rs` compares

**Checkpoint**: Feeds work completely without extensions.

---

## Phase 9: User Story 7 - A theme links the feeds (Priority: P2)

**Goal**: Templates and handlers know the addresses.

**Independent Test**: The starter theme names the feeds of the site and of an archive, and none when feeds are off.

### Contract tests

- [X] T050 [P] [US7] Extend `crates/sdk/tests/it/{theme,theme_found}.rs`, `crates/whisper/tests/it/sdk_parity.rs`, and `crates/application/tests/it/theme_facts.rs` for `site.feeds` and `found.feeds`, there and missing, in both languages
- [X] T051 [P] [US7] Extend the tests of the starter theme in `crates/whisper/starters/theme/tests/`, and `crates/whisper/tests/it/theme_starter.rs`, for the links and for feeds that are off

### Implementation

- [X] T052 [US7] Add `Feeds`, `site.feeds`, and `found.feeds` to `crates/sdk/src/theme/{request,found}.rs` and `sdk/assemblyscript/assembly/theme.ts` (T050)
- [X] T053 [US7] Name the feeds in `crates/whisper/starters/theme/templates/layout.html` (T051)

**Checkpoint**: Every theme can link feeds.

---

## Phase 10: User Story 8 - A theme makes the feeds its own way (Priority: P2)

**Goal**: Routes for feeds, with the built-in feed whenever a theme gives no good one.

**Independent Test**: A theme with a custom field in its feed; each way of failing gives the built-in feed with the same identities.

### Contract tests

- [X] T054 [P] [US8] Extend `crates/domain/tests/it/theme_routes.rs` and `crates/application/tests/it/extension_check.rs` for R9: each route, which one wins, never `fallback`, two that match the same address, a feed route or an XML template with an older host interface
- [X] T055 [P] [US8] Write `crates/application/tests/it/feed_theme.rs`: what a handler gets by contracts/host-interface.md, whole addresses in items, terms, images, fields, `site`, and lookups, identities of lookups, no `body` with summaries in items and lookups; a page template for a feed and the reverse; status and headers; entries left out and added; an identity that was not given or is there twice; the size; each way of failing, counted and logged with rule, line, and column; and the identities given to other requests do not count
- [X] T056 [P] [US8] Write `crates/whisper/tests/it/feeds_theme.rs`, with fixtures in both languages in `crates/whisper/tests/fixtures/sdk/`: a feed of its own for one and both formats, an address of its own and its failure (500, no feed), a trap, too slow, nonsense, quarantine, another theme, and none, each time a whole feed with the same identities (SC-010)
- [X] T057 [P] [US8] Extend `crates/application/tests/it/extension_trial.rs`, `crates/domain/tests/it/extension_trial.rs`, `crates/adapter-config/tests/it/test_file.rs`, and `crates/sdk-test/tests/it/run.rs` for contracts/test-file.md, themes; and `crates/whisper/tests/it/theme_render.rs` for contracts/whisper-cli.md
- [X] T058 [P] [US8] Extend `crates/whisper/tests/it/feeds_timing.rs` with SC-001 and SC-002 for a theme's feed, with 100 entries for the latter

### Implementation

- [X] T059 [US8] Add the routes to `crates/domain/src/theme/{kind,route}.rs`, host interface 0.3.8 to `crates/domain/src/extension/version.rs`, and their checks to `crates/application/src/extensions/{routes,check,templates}.rs`, where a feed's route needs an XML template; set 0.3.8 at the places that name the present version in `crates/`, `sdk/`, and `docs/guide/` (T054)
- [X] T060 [US8] Give the facts of a feed with whole addresses and `data-model.md` `Given` in `crates/application/src/feeds/facts.rs` and `crates/application/src/themes/{facts,lookup}.rs` (T055)
- [X] T061 [US8] Ask the theme in `crates/application/src/feeds/make.rs`: route, handler, template, check, and the built-in feed on any failure, through the counting of `crates/application/src/themes/answer.rs` (T055)
- [X] T062 [US8] Answer feeds at a theme's own addresses in `crates/application/src/serving/answer.rs` and `crates/application/src/themes/active.rs` (T056)
- [X] T063 [US8] Add feeds to `crates/sdk/src/theme.rs`, `crates/sdk/src/theme/{found,answer}.rs`, `crates/sdk/src/{wasm,host}.rs`, `sdk/assemblyscript/assembly/{theme,answer,entry,host,index}.ts`, and the build in `crates/application/src/extensions/build.rs`, by contracts/sdk.md, with doctests (T056)
- [X] T064 [US8] Add feeds to trials in `crates/application/src/extensions/trial.rs` and `crates/domain/src/extension/trial.rs`, to `crates/sdk-test/src/`, to `crates/whisper/src/theme_render.rs`, and to `docs/schemas/{extension-test,theme-render,extension-report}.schema.json` (T057)
- [X] T065 [US8] Make the code of T060 and T061 faster until T058 passes; record the figures in `specs/031-feeds/progress.md`

**Checkpoint**: Themes have for feeds what they have for pages.

---

## Phase 11: User Story 9 - A plugin adds to the feeds (Priority: P2)

**Goal**: Events, proposals, and insertions for feeds.

**Independent Test**: A plugin adds an element and a line to each entry; without it, the feed is there without them.

### Contract tests

- [X] T066 [P] [US9] Write `crates/domain/tests/it/feed_elements.rs`: every row of contracts/host-interface.md, *Elements*: its places, format, attributes, values, and what is refused; and extend `crates/domain/tests/it/proposal_insertion.rs` for the places, conditions, and limits, and `extension_events.rs` for `feed`
- [X] T067 [P] [US9] Extend `crates/domain/tests/it/proposal_rules.rs` and `crates/application/tests/it/extension_manifest.rs` for `[accepts.feeds]`: what is not named follows `[accepts]`
- [X] T068 [P] [US9] Write `crates/application/tests/it/feed_proposals.rs` for R12 and R13: every decision, order and conflicts, conditions of entries and of the feed, limits over all copies, summaries, a status and a redirect that are accepted, an insertion for pages at a feed and the reverse, a theme without a route, a theme that fails, in quarantine, and none; and that no request gets another's
- [X] T069 [P] [US9] Extend `crates/testkit/src/conformance/feed_markup.rs` for `insert`: each element in each format, an element that is there already, a prefix that the feed uses for something else or has not declared, texts escaped once more or in CDATA, an entry without a text, the greatest feed with all insertions (R10), and the same bytes for the same input
- [X] T070 [P] [US9] Write `crates/whisper/tests/it/feeds_plugin.rs`, with fixtures in both languages in `crates/whisper/tests/fixtures/sdk/`: events with `feed`, insertions into the theme's and the built-in feed, a refusal with its reason, a plugin that fails, is in quarantine, or is removed, the headers of development mode, and that no feed gets anything from the plugins of features 26 to 29
- [X] T071 [P] [US9] Write `crates/adapter-markup/tests/it/random_feed_answers.rs`, and 10,000 of them in `random_feeds_timing.rs` beside it (SC-009): random and damaged feeds of themes, and random proposals of plugins, through the two operations of the real `FeedMarkup` in the order in which `application` uses them, which T068 tests. What is sent is valid by the independent reader of T015, has no script, and only given identities
- [X] T072 [P] [US9] Extend the tests of T057 for contracts/test-file.md, plugins, and `crates/sdk/tests/it/{proposal,events}.rs` for contracts/sdk.md

### Implementation

- [X] T073 [US9] Implement `data-model.md` `Element` and `FeedPlace` in `crates/domain/src/feed/element.rs`, their proposals in `crates/domain/src/proposal/{insertion,kind,refusal}.rs`, and the field `feed` in `crates/domain/src/extension/events.rs` (T066)
- [X] T074 [US9] Implement `data-model.md` `AcceptanceRules` for feeds in `crates/domain/src/proposal/rules.rs`, `crates/application/src/extensions/{accepts,manifest}.rs`, and the build (T067)
- [X] T075 [US9] Implement `FeedMarkup::insert` in `crates/adapter-markup/src/feed/insert.rs` and `crates/testkit/src/fakes/feed_markup.rs` (T069)
- [X] T076 [US9] Apply proposals to feeds in `crates/application/src/proposals/{apply,collect,trace}.rs` and `crates/application/src/feeds/make.rs`, with the check afterwards and the feed without insertions if it fails, and read a theme's quarantine without running it (R13) (T068)
- [X] T077 [US9] Pass feeds through the phases in `crates/application/src/extensions/events.rs` and `crates/adapter-http/src/respond.rs` (T070)
- [X] T078 [US9] Add elements, places, and conditions to `crates/sdk/src/{proposal,events}.rs`, `sdk/assemblyscript/assembly/{propose,events}.ts`, trials, `crates/sdk-test/src/`, and `docs/schemas/extension-test.schema.json` (T070, T072)
- [X] T079 [US9] Extend `crates/whisper/tests/it/feeds_timing.rs` with SC-001 and SC-002 for a theme's feed with insertions into each entry, and make the code faster until it passes; record the figures in `specs/031-feeds/progress.md`

**Checkpoint**: Every requirement has its code.

---

## Phase 12: Polish

- [X] T080 [P] Write the guides: feeds for owners in `docs/guide/configuration.md` (redirects after another word, a renamed file, another host), links, the route, and the podcast example in `docs/guide/themes.md`, XML in `docs/guide/templates.md`, events and insertions in `docs/guide/extensions.md`, commands in `docs/guide/usage.md`, and `docs/changelog.md`
- [X] T081 Write `crates/whisper/tests/it/feeds_docs.rs`, which runs the examples of the guides as they are written, the podcast theme in both languages among them, and compares the table of elements with `feed::ELEMENTS`
- [X] T082 [P] Update `docs/arc42/`: 03, 05, 06 (a flow for feeds, with its source for the diagrams), 08 (§8.2, §8.3, §8.7, and the concept of feeds), 09 (AD-124 to AD-129, and AD-122), 10, 11 (R-39, TD-58, TD-59; TD-59 only if T044 added no list), and 12; then `cargo make generate-diagrams` and `cargo make check-diagrams`
- [X] T083 [P] Read all new text for what readers of the project need: rustdoc, problems, and log lines in `crates/`, against `docs/contributing/engineering-standards.md`
- [X] T084 Remove code that no contract reaches (XVII.2), and reach 100 % of lines, regions, and functions in `crates/`, also in code that only other platforms run
- [X] T085 Compare the benchmarks and timing tests with T001 (SC-007) with feeds off and on, and run `cargo xtask check --only mobile`; record the figures in `specs/031-feeds/progress.md`
- [X] T086 Go through `specs/031-feeds/quickstart.md`. Steps 6 to 8 need readers, a public address, and a person: write down in `specs/031-feeds/progress.md` what was done, by whom, and what is left to the user
- [X] T087 Run the fast local checks: `cargo llvm-cov clean --workspace`, `cargo xtask check --except timing benchmarks`, and `feeds_timing` and `random_feeds_timing` in a release build; correct what they find in `crates/`

---

## Dependencies & Execution Order

- **Phases 1 and 2** come before everything else.
- **US1** needs only the foundation. **US2, US3, US4** need US1 and can be done in any order; **US5** needs US1, and US3 for the hierarchical type. **US6** and **US7** need US3.
- **US8** needs US5 (the base is fast enough) and US7. **US9** needs US8.
- **Polish** comes last, T080 before T081.
- T010 comes before T008, whose port uses its types.
- Within a phase: tests first, seen to fail, then the implementation in its order. T008 comes before T015, and T069 before T075.
- **Dependency rules**: tests of `application` use only `testkit`, and no adapter uses another (Principle I). What needs a real engine is tested in `adapter-templates`, what needs the real check in `adapter-markup`, and both together in `whisper`.

## Requirement Coverage

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T019, T032 | T021, T024, T034 |
| FR-002 | T004, T031, T032 | T021, T034 |
| FR-003 | T017, T031 | T022 |
| FR-004 | T018 | T023, T024 |
| FR-005 | T018, T032 | T024, T035 |
| FR-006 | T005, T018 | T012, T023 |
| FR-007 | T007, T008, T020, T071 | T014, T015, T061, T076 |
| FR-008 | T020, T028, T029 | T022, T030 |
| FR-009 | T029 | T030 |
| FR-010 | T003, T037 | T010, T040 |
| FR-011 | T019, T038 | T021, T039 |
| FR-012 | T038 | T039 |
| FR-013 | T041 | T025 |
| FR-014 | T019, T032 | T026, T035 |
| FR-015 | T018 | T023 |
| FR-016 | T006, T045 | T013, T047 |
| FR-017 | T006, T045 | T013, T047 |
| FR-018 | T046 | T048 |
| FR-019 | T050 | T052 |
| FR-020 | T054, T055 | T059, T060, T061 |
| FR-021 | T051 | T053 |
| FR-022 | T081 | T080 |
| FR-023 | T007, T055 | T014, T061 |
| FR-024 | T008, T055 | T015, T061 |
| FR-025 | T055, T056 | T061 |
| FR-026 | T056 | T062 |
| FR-027 | T050, T057, T072 | T052, T063, T064, T078 |
| FR-028 | T066, T070 | T073, T077 |
| FR-029 | T066, T068 | T073, T076 |
| FR-030 | T066, T069 | T073, T075 |
| FR-031 | T067, T068 | T074, T076 |
| FR-032 | T068, T070 | T076 |
| FR-033 | T068, T070 | T076 |
| SC-001 | T042, T058, T079 | T044, T065 |
| SC-002 | T042, T058, T079 | T016, T044, T065 |
| SC-003 | T041 | T025 |
| SC-004 | T020, T029, T031 | — |
| SC-005 | T086 (by hand) | — |
| SC-006 | T037, T086 (by hand) | — |
| SC-007 | T085 | — |
| SC-008 | T086 (by hand) | T080 |
| SC-009 | T071 | T061, T076 |
| SC-010 | T056, T068, T070 | T061, T076 |
| SC-011 | T081, T086 (by hand) | T080 |

## Parallel Examples

- Foundation: T003 to T007 and T009 together; then T010 to T012 and T014.
- US1: T017 to T020. US3: T031 to T033. US8: T054 to T058. US9: T066 to T072.
- Polish: T080, T082, and T083.

## Implementation Strategy

1. **MVP**: phases 1 to 4: the site has a feed that shows nothing hidden.
2. **Complete for owners**: US3 to US6. The measurements of US5 decide here whether the design holds.
3. **Extensions**: US7 to US9.
4. Everything goes into one pull request, as the feature is finished in one commit and one CI run.
