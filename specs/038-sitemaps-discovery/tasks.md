---

description: "Tasks for feature 038: Sitemaps, robots.txt, and discovery metadata"
---

# Tasks: Sitemaps, robots.txt, and Discovery Metadata

**Input**: Design documents from `/specs/038-sitemaps-discovery/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story, in order of priority. P1: US1 and US9 (together: what is written, and when), US2, US3, US4, US10, US8; P2: US5, US6, US7; P3: US11. US10 comes before US8, as filters read content.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US11)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **Waiting in tests**: a test that needs a stored sitemap waits for the line or the answer that says so, never for a fixed time.
- **CI**: no job is added, no time limit raised, and nextest's configuration stays as it is.
- **Coverage**: 100 % on every platform on its own. The deviation of plan.md, *Complexity Tracking*, is the only one.
- **Paths in tests**: compared with `/` on every platform.
- **Citing rules**: as `data-model.md` `Type` or `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new crate, dependency, `dyn`, or `unsafe`.** An index of an older schema is made anew; no code reads it.
- **Never on a request**: no code that answers a request writes a sitemap file, asks a filter, or keeps a file in memory after the answer.

---

## Phase 1: Setup

- [X] T001 Measure the benchmarks of `crates/whisper/tests/benchmarks/`, the timing tests `crates/whisper/tests/it/{serve_timing,index_timing,proposals_timing,endpoints_timing}.rs`, and the memory of an idle server in a release build on `b9c7b891`, as the base for T017, T053, T063, and T098. Record the figures in `specs/038-sitemaps-discovery/progress.md`
- [X] T002 Try what the plan has not tried, before anything is built on it, in a temporary folder with the real `crates/adapter-index/src/`: add 5 and 50 records of 235 KB as a segment of their own to the index of 10,000 and 100,000 items, and compare every list, a search, and opening the index with and without them; and the highest memory while writing (R1). Record the result in `specs/038-sitemaps-discovery/research.md`. If lists are more than 5 % slower, stop, and propose the second index of R1 to the user with the numbers

---

## Phase 2: Foundational

**Purpose**: The files as types, the store, and the settings.

### Tests

- [X] T003 [P] Write `crates/domain/tests/it/discovery_files.rs`: `DiscoveryFile::of` and `path()` as inverses for every type and section, with a property; numbers of 0, with leading zeroes, and too large; below a base address with a path; `Entry` and the writer at each limit of `data-model.md` `Entry.address` and of 2,000 addresses and 1 MiB; every character that XML escapes; the index of files; that any entries give a valid file, as a property
- [X] T004 [P] Write the suite `crates/testkit/src/conformance/sitemap_store.rs` with its fake `crates/testkit/src/fakes/sitemap_store.rs`, and run it in `crates/testkit/tests/it/`, also against broken fakes, and in `crates/adapter-index/tests/it/conformance.rs`: the former set until the commit, whole afterwards, unchanged after a drop, fewer files than before, beside open readers of the content, gone after a rebuild, `InUse` while locked
- [X] T005 [P] Write `crates/adapter-index/tests/it/sitemap.rs`: a process stopped before and after the commit; a damaged file; two servers on one folder; the digest, every list, and every search of the content the same with a sitemap in the index and without; the number of segments and files after 20 writings, on each platform
- [X] T006 [P] Extend `crates/application/tests/it/` and `crates/adapter-config/tests/it/` for `discovery.*` and `sitemap.*` of contracts/configuration.md: each default, wrong types and names with file, line, and column; `Environments::public` for each case of FR-015 in `crates/domain/tests/it/public_environment.rs`

### Implementation

- [X] T007 Implement in `crates/domain/src/discovery.rs` and `crates/domain/src/discovery/{file,entry,xml}.rs`, pure and total: `data-model.md` `DiscoveryFile`, `SitemapFile.number`, `Section`, `Entry.kind`, `Entry.address`, `Entry.changed`, `Entry.items`, `EntryKind`, `SitemapWriter`, and `sitemap_index` (R3, T003)
- [X] T008 Add the ports `SitemapStore` and `SitemapWriting` with `data-model.md` `Made.key`, `Made.at`, `Made.until`, `Made.entries`, `Made.without`, and `Sitemap.tag` in `crates/application/src/discovery/ports.rs`, and their records in `crates/application/src/index/codec.rs`; raise `INDEX_SCHEMA_VERSION` to 16 in `crates/application/src/index/ports.rs` (T004)
- [X] T009 Implement both in `crates/adapter-index/src/sitemap.rs` with new records in `crates/adapter-index/src/layout.rs` and the lock of `crates/adapter-index/src/store.rs`, in a segment that is never merged into the content's (R1, T004, T005)
- [X] T010 Implement `data-model.md` `SiteConfiguration.discovery`, `SiteConfiguration.sitemap`, `Discovery.search_engines`, `Discovery.public`, `SitemapSettings.enabled`, `SitemapSettings.without_types`, `SitemapSettings.without_taxonomies`, `SitemapSettings.authors`, and `Environments::public` in `crates/domain/src/configuration/{discovery,site}.rs`, and read them in `crates/application/src/configuration/{schema,validate,discovery}.rs` with `no-public-environment` and `unknown-environment` (T006)

**Checkpoint**: a set of files can be written, stored, and read.

---

## Phase 3: User Stories 1 and 9 - Everything that is published, written once (Priority: P1)

**Goal**: The sitemap is right, and it is written only when something changes.

**Independent Test**: A site with posts, pages, a type, terms, and authors; its files compared with a plain look at every item. Then a thousand requests, a restart, and each sort of change, with the writings counted.

### Tests

- [X] T011 [P] [US1] Write `crates/application/tests/it/sitemap_write.rs`: each kind of entry and its date (FR-002, FR-004); the front page and posts page in each state of R3; 2,000 and 2,001 addresses; each part left out by a setting; addresses that are too long, with the line of the log; the order; that a new post changes only the last file of its type; the same bytes for the moment of the last change and for a later one
- [X] T012 [P] [US9] Write `crates/application/tests/it/sitemap_due.rs` for `discovery::due`: each row of R2's table, each part of the key by itself, a clock that went back, no scheduled item; and that the pauses between tries are those of R2
- [X] T013 [P] [US1] Write `crates/adapter-http/tests/it/discovery.rs`: contracts/http.md for each address, `GET`, `HEAD`, other methods, a query, `If-None-Match`, `Content-Length`; 503 with its headers; a file number that is not there; the old addresses of WordPress, and an owner's redirect from them, which wins
- [X] T014 [P] [US9] Write `crates/whisper/tests/it/sitemap_written.rs` for SC-010, by the counter `whisper.sitemap.written`: a thousand requests, a restart, changed content, changed configuration, a changed extension, setting, and grant, a commit that changes only another file, and a scheduled post whose moment comes; that the former sitemap is never sent after a change but is after a moment; that the server is ready before the sitemap is; and that the files are the same, byte for byte, after `whisper rebuild-index` and a restart (Principle IV)
- [X] T015 [P] [US9] Write `crates/whisper/tests/it/sitemap_failures.rs`: an index that is locked by a rebuild, a folder that cannot be written, and an index that another process replaced; pages and the server's end are not held up by a writing
- [X] T016 [P] [US1] Write `crates/whisper/tests/it/sitemap.rs` for user story 1: a whole site as crawlers read it, every address opened without being led elsewhere, with the site below a path as well; `whisper address resolve` for each file in `crates/whisper/tests/it/address_resolve.rs`
- [X] T017 [P] [US1] Write `crates/whisper/tests/it/sitemap_timing.rs`: SC-002 with 50 crawlers and readers beside them, SC-003 with 100,000 items and the server's memory, and the start of a server; and the benchmark `serving/sitemap` in `crates/whisper/tests/benchmarks/`

### Implementation

- [X] T018 [US1] Implement `discovery::write` without filters in `crates/application/src/discovery/{write,entries,count}.rs`: one pass by `Visitors`, windows of 2,000, terms and authors counted on the way, files put as they fill (R3, T011)
- [X] T019 [US9] Implement `discovery::due` and the key in `crates/application/src/discovery/due.rs`, with a fingerprint of the configuration, environment, extensions, content, and version (R2, T012)
- [X] T020 [US1] Find the files in `crates/application/src/visibility/resolve.rs` and `crates/domain/src/address/{request,target}.rs` as `Resolution::File`, in the order of R15, and answer them in `crates/application/src/serving/{answer,ports}.rs` as `Answer::{Text, Waiting}` from the store (T013)
- [X] T021 [US1] Send them in `crates/adapter-http/src/{respond,text}.rs`, with the outcomes of contracts/http.md in `crates/application/src/telemetry/catalogue.rs` (T013)
- [X] T022 [US9] Run the thread in `crates/whisper/src/sitemap.rs`, started and stopped by `crates/whisper/src/serve.rs`: it sleeps until `next_change`, ends if there is none, and tries again as R2 says; with the span, the counter, and the lines of contracts/http.md (T014, T015)
- [X] T023 [US1] Show the files in `whisper address resolve` in `crates/whisper/src/` (T016)

**Checkpoint**: a site without extensions has its sitemap, written once for each change, and its speed is measured (T017).

---

## Phase 4: User Story 2 - Nothing hidden (Priority: P1)

**Goal**: What visitors may not see changes nothing.

**Independent Test**: The same site with and without drafts, private items, and scheduled ones, compared byte for byte.

### Tests

- [X] T024 [P] [US2] Write `crates/whisper/tests/it/sitemap_hidden.rs`: drafts, private and scheduled items, hidden parents, and terms and authors that only they have, compared byte for byte with the same site without them, with the tags and headers; and each file within a minute after a moment came (FR-003)
- [X] T025 [P] [US2] Write `crates/application/tests/it/random_sitemap_timing.rs` for SC-001: random sites with a plain comparison of every item, validity, and hidden items added. With a few sites in `crates/application/tests/it/random_sitemap.rs` for coverage

### Implementation

- [X] T026 [US2] Correct in `crates/application/src/discovery/` what T024 and T025 find

**Checkpoint**: the sitemap is safe to show.

---

## Phase 5: User Story 3 - A site that search engines leave alone (Priority: P1)

**Goal**: One setting, and every environment but the public one, keep the site out.

**Independent Test**: Every sort of answer, with a theme, without one, and with one that fails.

### Tests

- [X] T027 [P] [US3] Write `crates/domain/tests/it/robots.rs` for the defaults: the groups, the sitemap's line, and a kept out site (R10); and `crates/application/tests/it/crawler_files.rs`: robots.txt before the sitemap is ready, with an index that cannot be read, and only at the top of a host (FR-010, FR-012)
- [X] T028 [P] [US3] Write `crates/adapter-http/tests/it/kept_out.rs` and `crates/whisper/tests/it/kept_out.rs` for SC-005: the header on pages, media, assets, feeds, redirects, 304, 404, 405, 429, 500, 503, health, endpoints, the port that leads to HTTPS, and pages of a theme that fails or sets the header itself; for the setting, for each environment, and not for the public one; no sitemap, and none written; robots.txt lets crawlers read

### Implementation

- [X] T029 [US3] Implement `discovery::robots` with the rules of WhisperCMS in `crates/domain/src/discovery/robots.rs`; make it once at start in `crates/application/src/discovery/served.rs` as `data-model.md` `ServedDiscovery.robots` and `ServedDiscovery.kept_out`, and answer it (R10, T027)
- [X] T030 [US3] Add the header at the one place that every answer passes in `crates/adapter-http/src/` (R11), and say at start in `crates/whisper/src/serve.rs` whether search engines may list the site, as contracts/whisper-cli.md says (T028)

**Checkpoint**: test copies stay out of search engines.

---

## Phase 6: User Story 4 - One address for each page (Priority: P1)

**Goal**: Every page says its canonical address once.

**Independent Test**: Each kind of page with odd queries, and plugins that propose another address.

### Tests

- [X] T031 [P] [US4] Write `crates/application/tests/it/page_metadata.rs`: `canonical` and `robots` for each kind of page of FR-018, further pages, searches, error pages, and a theme's own addresses, with queries
- [X] T032 [P] [US4] Extend the suite `crates/testkit/src/conformance/insertion_markup.rs` and its fake `crates/testkit/src/fakes/insertion_markup.rs` for `PagePlaces::canonical` of contracts/library-api.md, and `crates/adapter-markup/tests/it/insertion.rs`: none, one, several, in the body, with other relations, in capitals, damaged pages
- [X] T033 [P] [US4] Write `crates/whisper/tests/it/canonical.rs` for FR-022 and SC-006: built-in pages, a theme's own link, an old theme, two plugins with `conflict`, and refused proposals; 1,000 random pages in the same file

### Implementation

- [X] T034 [US4] Implement `data-model.md` `PageMetadata.canonical` and `PageMetadata.robots` in `crates/domain/src/discovery/page.rs` and `crates/application/src/discovery/page.rs`, and show them in the built-in pages by `crates/application/src/themes/built_in.rs` and `crates/whisper/pages/` (R12, T031)
- [X] T035 [US4] Find canonical links in `crates/adapter-markup/src/insertion.rs`, and let an accepted proposal take their place in `crates/application/src/proposals/{apply,ports}.rs` (R13, T032, T033)

**Checkpoint**: search engines know each page by one address.

---

## Phase 7: User Story 10 - A plugin knows the content of a page (Priority: P1)

**Goal**: Plugins read published content as themes do.

**Independent Test**: A plugin that writes a description, a preview, and `noindex` from the item, in both languages, next to drafts.

### Tests

- [X] T036 [P] [US10] Write `crates/domain/tests/it/plain_text.rs` for `RenderedContent::plain_text`: every element that WhisperCMS lets through, blocks, entities, pictures, the limit within a character, any cleaned HTML as a property; and in `crates/adapter-markup/tests/it/plain_text.rs` that it has the words that the search takes from the same content
- [X] T037 [P] [US10] Extend the suite `crates/testkit/src/conformance/surroundings.rs` and run it in `crates/adapter-sandbox/tests/it/`: each lookup of contracts/host-interface.md for a plugin, `shown` in and out of a page, texts, `body` refused, `menu`, out of phase, not granted, `enough`, and texts of 8 MiB together; and the numbers of `domain`'s limits in `crates/domain/tests/it/`
- [X] T038 [P] [US10] Extend `crates/application/tests/it/` for `RequestPhases` with a `Reading`: in each phase of R6 and in the handlers that these cause, one count for each call, a site that cannot be read, and that nothing is read for a plugin that does not ask
- [X] T039 [P] [US10] Write `crates/whisper/tests/it/plugin_content.rs` for user story 10: every value of data-model.md in both languages, all lookups against those of a theme on the same site, endpoints, with and without the grant, too little time, and a plugin from before, byte for byte
- [X] T040 [P] [US10] Write `crates/whisper/tests/it/plugin_content_hidden.rs` for FR-033: hidden and missing items give the same bytes in every lookup; SC-013 with 1,000 random sites in `crates/application/tests/it/random_sitemap_timing.rs`, for pages and endpoints
- [X] T041 [P] [US10] Write `crates/whisper/tests/it/plugin_content_timing.rs` for SC-012, and the benchmark `plugins/content` in `crates/whisper/tests/benchmarks/`
- [X] T042 [P] [US10] Extend `crates/sdk/tests/`, `crates/sdk-test/tests/`, `crates/whisper/tests/it/sdk_parity.rs`, and the tests of `sdk/assemblyscript/` for the functions and test files of contracts/sdk.md: `site` and `shows` for plugins

### Implementation

- [X] T043 [US10] Implement `RenderedContent::plain_text` in `crates/domain/src/html/text.rs`, and `Lookup::Shown` and texts in `crates/domain/src/theme/lookup.rs` with the limits of R6 (T036)
- [X] T044 [US10] Move `crates/application/src/themes/lookup.rs` to `crates/application/src/content/asking.rs` for themes and plugins, with `shown`, `text`, and `text_cut`, and `data-model.md` `SiteReading`, `Finding.shown`, and `Asked`; the counter `whisper.extension.lookups` (R6, T037)
- [X] T045 [US10] Open `read-content` and its calls to plugins in `crates/domain/src/extension/{interface,capability,phase}.rs`, and host interface 0.3.15 in `crates/domain/src/extension/version.rs`; link them in `crates/adapter-sandbox/src/content.rs` (T037)
- [X] T046 [US10] Give `RequestPhases::{propose, answer, endpoint}` a `Reading` in `crates/application/src/extensions/{events,sandbox}.rs`, made by `Answers::reading` in `crates/application/src/serving/ports.rs`, and pass it in `crates/adapter-http/src/{respond,endpoint}.rs` (R7, T038, T039)
- [X] T047 [US10] Add the functions to `crates/sdk/src/` and `sdk/assemblyscript/`, sharing the types of themes, and the capability to the build in `crates/application/src/extensions/build.rs` (T042)
- [X] T048 [US10] Give plugins' tests a `site` and `shows` in `crates/application/src/extensions/trial/` and `crates/sdk-test/src/` (R9, T042)

**Checkpoint**: an SEO plugin can describe a page.

---

## Phase 8: User Story 8 - A plugin decides what the sitemap has (Priority: P1)

**Goal**: Code of extensions filters the sitemap and adds to it.

**Independent Test**: A plugin that decides by a custom field, by the text, and by the number of posts of a term; a theme that adds an address; then the same ones failing.

### Tests

- [X] T049 [P] [US8] Write `crates/domain/tests/it/sitemap_answers.rs`: the events and answers of contracts/host-interface.md at each limit of `data-model.md` `Answered.LeaveOut` and `Answered.Add`; groups of 20 and of 16 KiB; any bytes as an answer, as a property
- [X] T050 [P] [US8] Write `crates/application/tests/it/sitemap_filters.rs`: the order of extensions, the theme last, each asked only about what is left; a theme with these events and with others, one that the site does not name, and a child's parent; the front page stays; each address of R5, used or not, with its reason; a filter that fails at its first, at a later, and at the last call, and one of two that fails, each compared with the sitemap without it; no free place; quarantine; a filter that leaves everything out; that no hidden item is ever in a question
- [X] T051 [P] [US8] Extend the suite `crates/testkit/src/conformance/sandbox.rs` and run it in `crates/adapter-sandbox/tests/it/`: `whispercms:sitemap.answer` once, twice, wrong, out of phase, and not granted; the calls that the phase *sitemap* allows
- [X] T052 [P] [US8] Write `crates/whisper/tests/it/sitemap_plugins.rs` for user story 8: both languages, themes and plugins, capabilities granted and not, a plugin removed, a failure that is told at once and at the next start without being asked again; pages and endpoints with every place of theirs taken; and filters counted as in T014
- [X] T053 [P] [US8] Extend `crates/whisper/tests/it/plugin_content_timing.rs` for SC-011: 10,000 items read by a filter within the minute, the start of the server, and pages meanwhile; and `crates/application/tests/it/random_sitemap_timing.rs` for SC-013 in filters
- [X] T054 [P] [US8] Extend `crates/sdk/tests/`, `crates/sdk-test/tests/`, and the tests of `sdk/assemblyscript/` for `sitemap`, `sitemap_additions`, and the step `sitemap = true` of contracts/sdk.md

### Implementation

- [X] T055 [US8] Implement `data-model.md` `Answered.LeaveOut` and `Answered.Add`, `EventName::{SitemapEntries, SitemapAdditions}`, `HostCall::SitemapAnswer`, the phase, and `Capability::GuideCrawlers` in `crates/domain/src/discovery/answered.rs` and `crates/domain/src/extension/{events,interface,phase,capability}.rs`; let `crates/application/src/extensions/{manifest,events}.rs` take the two events from themes and still refuse the others (T049, T050)
- [X] T056 [US8] Link the call in `crates/adapter-sandbox/src/sitemap.rs` (T051)
- [X] T057 [US8] Implement `SitemapFilters` for `EventBus` with `with_sitemap` in `crates/application/src/{discovery/filters,extensions/events/filtering}.rs`, in a sandbox of its own, one call at a time (R4, T050)
- [X] T058 [US8] Ask the filters in `crates/application/src/discovery/{write,filter,added}.rs`: begin again without a failed extension, check what is added by R5, and keep `data-model.md` `Made.without` (T050)
- [X] T059 [US8] Give the thread of `crates/whisper/src/sitemap.rs` the filters, its rest on a computer with one processor, and the lines for what was left out (R4, T052)
- [X] T060 [US8] Add the functions to `crates/sdk/src/` and `sdk/assemblyscript/`, both capabilities to the build in `crates/application/src/extensions/build.rs`, and the step to `crates/application/src/extensions/trial/` and `crates/sdk-test/src/` (T054)
- [X] T061 [US8] Show in `whisper extension validate` and `install` whether an extension filters, and say in `crates/domain/src/extension/capability.rs` what each capability allows, as contracts/configuration.md says (T052)
- [X] T062 [US8] Write `crates/whisper/tests/fixtures/sdk/{rust,assemblyscript}/seo/`: the plugin of R8 in both languages, with its own tests (SC-014)
- [X] T063 [US8] Measure T017, T041, and T053, compare with T001, and record the figures in `specs/038-sitemaps-discovery/progress.md`. Make the code faster if a target is missed, before more is built on it

**Checkpoint**: all of P1 is done.

---

## Phase 9: User Story 5 - The site has an icon (Priority: P2)

**Goal**: One picture in the settings, and every page names it.

**Independent Test**: A site with an icon, with and without variants, and one with each fault.

### Tests

- [X] T064 [P] [US5] Write `crates/application/tests/it/icon.rs`: each fault of FR-024 with its place and the size that the picture has; a library's and an `https://` address; `data-model.md` `PageMetadata.icon` with and without variants, and the one for home screens (R14)
- [X] T065 [P] [US5] Write `crates/whisper/tests/it/icon.rs`: built-in pages, `/favicon.ico` with and without an icon and below a path, a wrong icon in `whisper validate` and at start

### Implementation

- [X] T066 [US5] Read `site.icon` as `data-model.md` `SiteConfiguration.icon` in `crates/domain/src/configuration/site.rs` and `crates/application/src/configuration/schema.rs`, and check it in `crates/application/src/content/check.rs` (T064)
- [X] T067 [US5] Implement `data-model.md` `PageMetadata.icon` and `ServedDiscovery.icon` in `crates/application/src/discovery/{page,served}.rs`, and answer `/favicon.ico` (T064, T065)

**Checkpoint**: the site has a face in tabs and on home screens.

---

## Phase 10: User Story 6 - A theme shows it, in one line (Priority: P2)

**Goal**: `{{ discovery.head }}` and its single values.

**Independent Test**: A theme with the line, one with single values, and one from before.

### Tests

- [X] T068 [P] [US6] Write `crates/application/tests/it/page_metadata.rs`: each value of contracts/host-interface.md on each kind of page, their escaping, none in feeds, a value of the theme's own, and the notice about hosts before 0.3.15
- [X] T069 [P] [US6] Write `crates/whisper/tests/it/discovery_themes.rs`: the default theme, both starters, a child theme, and an old theme byte for byte (FR-023); `kept_out` and `icon` in tests of themes

### Implementation

- [X] T070 [US6] Give templates `discovery` in `crates/application/src/themes/{answer,facts,check}.rs` and `crates/application/src/discovery/page.rs` (R12, T068)
- [X] T071 [US6] Use the line in `crates/whisper/default-theme/templates/` and `crates/whisper/starters/`, and add `kept_out` and `icon` to `crates/application/src/extensions/trial/` (T069)

**Checkpoint**: themes need one line.

---

## Phase 11: User Story 7 - The owner says more to crawlers (Priority: P2)

**Goal**: Typed rules for all and for named crawlers.

**Independent Test**: Settings with rules, and with each mistake.

### Tests

- [X] T072 [P] [US7] Extend `crates/domain/tests/it/robots.rs`: every rule of `data-model.md` `CrawlerRules`, `Rules`, `CrawlerName`, and `CrawlerPath` at its limits; rules for all repeated; the order; any settings give a valid file below 500 KiB, as a property (FR-011, FR-013)
- [X] T073 [P] [US7] Write `crates/adapter-config/tests/it/crawler_config.rs` for `robots.*` with places of mistakes, and write `crates/whisper/tests/it/robots.rs`: a server with them; and every problem and notice of contracts/configuration.md for redirects, routes, and a base address with a path (FR-028)

### Implementation

- [X] T074 [US7] Implement `data-model.md` `SiteConfiguration.crawlers`, `CrawlerRules.all`, `CrawlerRules.named`, `Rules.allow`, `Rules.disallow`, `CrawlerName`, and `CrawlerPath` in `crates/domain/src/configuration/crawlers.rs`, and use them in `crates/domain/src/discovery/robots.rs` (R10, T072)
- [X] T075 [US7] Read them in `crates/application/src/configuration/{schema,validate}.rs`, and report `reserved-address`, `route-taken`, and `robots-elsewhere` in `crates/application/src/configuration/redirects.rs`, `crates/application/src/content/addresses.rs`, and `crates/application/src/themes/check.rs` (R15, T073)

**Checkpoint**: owners decide what crawlers read.

---

## Phase 12: User Story 11 - Extensions add rules for crawlers (Priority: P3)

**Goal**: A manifest can forbid crawlers something.

**Independent Test**: A plugin with rules, then one with rules that take something away.

### Tests

- [X] T076 [P] [US11] Extend `crates/domain/tests/it/robots.rs` and `crates/application/tests/it/` for `data-model.md` `Manifest.crawlers`: only `disallow`, all crawlers shut out, a named one shut out, a rule against an `allow` of the owner with `*` and `$`, too much together, without the capability, and each reason in `discovery-not-used`; both languages' project files
- [X] T077 [P] [US11] Write `crates/whisper/tests/it/robots_plugins.rs`: robots.txt with a plugin, with one in quarantine, removed, and not granted; the step `robots = true` of contracts/sdk.md

### Implementation

- [X] T078 [US11] Implement `data-model.md` `Manifest.crawlers` in `crates/domain/src/extension/manifest.rs` and `crates/application/src/extensions/manifest.rs`, take it from projects in `crates/adapter-toolchain/src/`, and join it in `crates/domain/src/discovery/robots.rs` (R10, T076)
- [X] T079 [US11] Report it in `whisper validate` and `whisper extension`, and add the step to `crates/application/src/extensions/trial/` and `crates/sdk-test/src/` (T076, T077)

**Checkpoint**: all user stories are done.

---

## Phase 13: Polish & Cross-Cutting Concerns

- [X] T080 [P] Write `crates/whisper/tests/it/discovery_docs.rs`: the examples for owners, themes, and plugins, and the SEO plugin in both languages, taken from the guide's text (SC-014)
- [X] T081 Write `docs/guide/discovery.md` and its row in `docs/README.md`: for owners the sitemap and when it is written, environments, what keeping out does and that it protects nothing (FR-017), crawlers, the icon, and how to see all of it; for themes the line, and that a theme's filter is for the theme's own pages, while decisions about content belong to plugins, as they would be gone with the theme; for plugins filters, additions, what a failure means, and the whole SEO plugin (FR-016, FR-029, T080)
- [X] T082 [P] Update `docs/guide/{configuration,policy,themes,templates,default-theme,extensions,usage}.md`: lookups for plugins, the two events, the call, the phase table, the limits, test files, and capabilities; the starters' `README.md`; `docs/schemas/`; and `docs/changelog.md`
- [X] T083 [P] Update `docs/arc42/{03_context_and_scope,05_building_block_view,06_runtime_view,07_deployment_view,08_crosscutting_concepts,10_quality_requirements,12_glossary}.md`, with the entry of the content index in the register of data stores
- [X] T084 [P] Record AD-153 to AD-157 in `docs/arc42/09_architecture_decisions.md`, and R-46 to R-48 and TD-68 in `docs/arc42/11_risks_and_technical_debt.md`; note in `specs/027-plugin-endpoints/spec.md` that plugins can read content since this feature
- [X] T085 [P] Write the new settings as comments in what `whisper init` makes, in `crates/whisper/src/` and `crates/whisper/tests/it/init.rs`
- [X] T086 Regenerate the diagrams with `cargo make generate-diagrams` and check them with `cargo make check-diagrams`, if the model or a flow in `docs/arc42/` changed
- [X] T087 Read every public item that is new or changed for its documentation (XV.7), and every message for what a person can do next, in `crates/{domain,application,adapter-index,adapter-sandbox,adapter-http,sdk,whisper}/src/`
- [X] T088 Check that no code on the way of a request writes a file of the sitemap, asks a filter, or keeps a file, in `crates/{application,adapter-http,whisper}/src/` (FR-030, FR-031)
- [X] T089 Check each requirement and success criterion against the table below, and correct what is missing in `specs/038-sitemaps-discovery/tasks.md`
- [X] T090 Try the feature by hand with `whisper serve` on a new site, with `WHISPER_SETTINGS` and `HOME` in a temporary folder, by `docs/guide/discovery.md`: the sitemap, a scheduled post, a restart, the SEO plugin, one that fails, and an environment that is not public
- [X] T091 Run steps 1 to 6 of `specs/038-sitemaps-discovery/quickstart.md`
- [X] T092 Ask the user who can do steps 8 and 9 of `specs/038-sitemaps-discovery/quickstart.md` (SC-004, SC-008), and record in `specs/038-sitemaps-discovery/progress.md` what was done and what was not
- [X] T093 When nothing in `crates/whisper/default-theme/` will change any more, ask the user to sign it with their key, and check it with `cargo xtask default-theme check`
- [X] T094 Run `cargo xtask check --only accessibility` with the pages of `crates/whisper/tests/it/accessibility.rs` (SC-009)
- [X] T095 Run the timing tests and random input of step 7 of `specs/038-sitemaps-discovery/quickstart.md`
- [X] T096 Check that a server at rest has the memory of T001 and uses no processor time, with a sitemap and without, in a release build, and record it in `specs/038-sitemaps-discovery/progress.md`
- [X] T097 Measure what the new tests add to the time of CI's parts, by their time here in `target/nextest/`, and make them faster if a part would get longer than 15 minutes
- [X] T098 Run the benchmarks, compare with T001, and record the figures of T095 and of this task in `specs/038-sitemaps-discovery/progress.md`
- [X] T099 Run the fast local checks from a clean coverage state: `cargo llvm-cov clean --workspace`, then `cargo xtask check --except timing benchmarks`

---

## Dependencies & Execution Order

- Phase 1 → Phase 2 → US1 and US9 → US2, US3, US4 → US10 → US8 → US5 → US6 → US7 → US11 → Polish.
- T002 comes before T009, as its result can change where the sitemap is stored.
- In phase 2: T007 before T008; T008 before T009; T010 stands alone.
- In US1 and US9: T018 and T019 before T022; T020 before T021 and T023. T014 to T017 pass only after T022.
- **US2** needs T018. **US3** needs T010 and T021. **US4** needs T021.
- In US10: T043 before T044; T045 and T044 before T046; T047 and T048 last.
- **US8** needs US10, and T018. T055 before T056 and T057; T057 before T058; T059 to T061 after T058; T062 before T063.
- **US5** needs T034. **US6** needs US5, as `discovery.head` has the icon. **US7** needs T029. **US11** needs US7 and T055.
- These tasks change the same files, in the order of their numbers: T040 and T053 (`random_sitemap_timing.rs`); T041 and T053; T027, T072, and T076; T047 and T060; T048, T060, T071, and T079.
- T080 fails until T081. T086 to T099 come last, in their order. A change to the default theme after T093 needs another signature.

## Coverage of the Spec

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T011, T013, T016 | T018, T020, T021 |
| FR-002 | T003, T011, T025 | T007, T018 |
| FR-003 | T014, T024, T025 | T018, T026 |
| FR-004 | T011 | T018 |
| FR-005 | T003, T011 | T007, T018 |
| FR-006 | T011, T014 | T018, T019 |
| FR-007 | T013 | T020, T021 |
| FR-008 | T013 | T020 |
| FR-009 | T006, T011 | T010, T018 |
| FR-010 | T027 | T029 |
| FR-011 | T072, T073 | T074, T075 |
| FR-012 | T027 | T029 |
| FR-013 | T072 | T074 |
| FR-014 | T028 | T029, T030 |
| FR-015 | T006, T028 | T010, T030 |
| FR-016 | T062, T080 | T081 |
| FR-017 | T080 | T081 |
| FR-018 | T031 | T034 |
| FR-019 | T031, T033, T065 | T034, T067 |
| FR-020 | T068 | T070 |
| FR-021 | T069 | T071 |
| FR-022 | T032, T033 | T035 |
| FR-023 | T033, T069 | T070 |
| FR-024 | T064, T065 | T066 |
| FR-025 | T064, T065 | T067 |
| FR-026 | T064 | T067 |
| FR-027 | T049 to T052 | T055 to T059 |
| FR-028 | T016, T073 | T023, T075 |
| FR-029 | T042, T054, T077, T080 | T047, T048, T060, T062, T079, T081, T082 |
| FR-030 | T012, T014, T088 | T019, T022 |
| FR-031 | T004, T005, T014, T088 | T008, T009, T022 |
| FR-032 | T036 to T039 | T043 to T046 |
| FR-033 | T037, T040 | T044, T045 |
| FR-034 | T037, T039 | T045, T061 |
| FR-035 | T037, T038, T041 | T043, T046 |
| FR-036 | T076, T077 | T078, T079 |
| SC-001 | T025, T095 | T018 |
| SC-002 | T017, T063, T095 | T009, T021 |
| SC-003 | T017, T096 | T009, T018 |
| SC-004 | T092, by hand | T029 |
| SC-005 | T028 | T030 |
| SC-006 | T033, T095 | T035 |
| SC-007 | T001, T098 | T034, T070 |
| SC-008 | T092, by hand | T066, T081 |
| SC-009 | T094 | T071 |
| SC-010 | T014, T052 | T019, T022 |
| SC-011 | T053, T063, T095 | T057, T058, T059 |
| SC-012 | T041, T063, T095 | T044, T046 |
| SC-013 | T040, T053, T095 | T044, T058 |
| SC-014 | T062, T080 | T081 |

## Parallel Examples

- Foundation: T003 to T006 together. US1 and US9: T011 to T017. US2: T024, T025. US3: T027, T028. US4: T031 to T033.
- US10: T036 to T042. US8: T049 to T054. US5: T064, T065. US6: T068, T069. US7: T072, T073. US11: T076, T077. Polish: T080, T082 to T085.

## Implementation Strategy

1. **MVP**: phases 1 to 4: a sitemap that is right, safe, and written once for each change.
2. **For every site**: US3 and US4. **For SEO plugins**: US10, then US8. Then US5, US6, US7, and US11.
3. What is uncertain is measured first (T002), and speed again at T063, before the rest is built.
4. The default theme is signed once, at T093, after all its changes.
5. Everything goes into one pull request, as the feature is finished in one commit and one CI run. The local branch `fewer-false-timing-alarms` goes into it, as the user decided, before the push.
