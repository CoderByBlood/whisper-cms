---

description: "Tasks for feature 039: Live content updates"
---

# Tasks: Live Content Updates

**Input**: Design documents from `/specs/039-live-content-updates/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Tests are written before the implementation they cover, and seen to fail.

**Organization**: Grouped by user story. P1: US1, US3, US4, US2; P2: US5, US6; P3: US7, US8. US3 and US4 come before US2, as they decide what is taken up at all.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on open tasks)
- **[Story]**: Which user story this task belongs to (US1–US8)

## Path Conventions

- **Where tests live**: each crate's `tests/it/` module, registered in its `main.rs`, or doctests; no `#[cfg(test)]` in `src/`.
- **Test helpers**: helpers that are not `#[test]` functions return `Result` or `Option`, or carry an `expect` with a reason.
- **Time in tests**: real time is measured only in modules `*_timing`. If a timing test or a benchmark fails, the code is made faster; a limit, tolerance, or load is changed only after asking the user, with the numbers.
- **Waiting in tests**: a test waits for the line, the metric, or the answer that says so, never for a fixed time. The minute between two looks, the pauses, and the limits of a fetch are values that a test gives.
- **Ended servers**: tests that kill a program near its end use `process::to_be_killed`. What runs only in a server also has a contract test without one, as killed servers count for no coverage on Windows.
- **CI**: no job is added, no time limit raised, and nextest's configuration stays as it is.
- **Coverage**: 100 % on every platform on its own. The deviation of plan.md, *Complexity Tracking*, is the only one.
- **Citing rules**: as `data-model.md` `Type.field`, as a research R-number, or as a contract file. The rule lives there and is not repeated here.
- **No new dependency or `dyn`**, and no `unsafe` but the module `memory` of `whisper` (plan.md, *Constitution Check* 14). An index of an older schema is made anew; no code reads it.
- **Never on a request**: no code that answers a request checks, writes, fetches, or waits for a thread that does.

---

## Phase 1: Setup

- [X] T001 Measure the benchmarks of `crates/whisper/tests/benchmarks/`, the timing tests `crates/whisper/tests/it/{serve_timing,index_timing,sitemap_timing}.rs`, and the memory of an idle server in a release build on `bc99ea5e`, as the base for T013, T041, and T080. Record the figures in `specs/039-live-content-updates/progress.md`
- [X] T002 Try what the plan has not tried, in a temporary folder, before anything is built on it: the check of 10,000 items of 10 KB read from Git with `crates/application/src/content/check.rs`, on macOS and on Linux; what 40,000 states add to a rebuild and how long reading them takes with `crates/adapter-index/src/`; and how soon a fetch of `crates/adapter-git/src/remote.rs` ends after its interrupt flag is set, while the remote is silent, slow, and endless. Record the results in `specs/039-live-content-updates/research.md` (R1, R3, R10). If the check takes more than the second of FR-016, stop and tell the user. *It did, 3.3 s; the user approved checking only the changed files and what depends on them. Measure that on both systems before T014*
- [X] T003 [P] Build libraries without line tables: `debug = false` for `package."*"` in `Cargo.toml`, with the reason and the figures; check that a panic in our own crates still names its line and that coverage is unchanged (R16)
- [X] T004 [P] Record the exception for RUSTSEC-2026-0543 in `.cargo/audit.toml` with its reason, ending with its expiry date 2027-06-30, and extend *Advisory ignores* in `docs/contributing/engineering-standards.md` to that file; `cargo audit` gives no warning (R15)

---

## Phase 2: Foundational

**Purpose**: An index that can be changed and is the same as one built anew. Everything else rests on it.

### Tests

- [X] T005 [P] Write the suite `crates/testkit/src/conformance/index_update.rs` with its fake in `crates/testkit/src/fakes/index_store.rs`, and run it in `crates/testkit/tests/it/`, also against broken fakes, and in `crates/adapter-index/tests/it/conformance.rs`: every `put…` and `remove`, all at once or nothing after a drop, `Missing` and `InUse`, readers that were open before, `tidy` with and without open readers, `states`, `asked_for`, and `former`
- [X] T006 [P] Write `crates/adapter-index/tests/it/update.rs`: a process ended before and after the commit; the number of segments and files after 100 updates with tidying; every list and search equal before and after `tidy`; on each platform
- [X] T007 [P] Extend `crates/testkit/src/conformance/sitemap_store.rs`, `crates/adapter-index/tests/it/sitemap.rs`, and `crates/adapter-index/tests/it/processes.rs` for the sitemap's own index: written while content is written, kept over a rebuild and an update, gone with the folder `index/`
- [X] T008 [P] Write `crates/application/tests/it/index_states.rs`: the digest is the same for any order of writing, differs for each changed, added, or missing record and page base, and `asked` has each link, pattern, and medium that a text asks for, found or not, also through patterns within patterns (R2, R3)
- [X] T009 [P] Write `crates/application/tests/it/index_update.rs`, against a rebuild of the same commit: each kind of change of content once, among them a hidden parent, a renamed term with terms below, a pattern, a medium that others show, an address taken over, an item removed and brought back, a target of a link that appears and disappears, a README, nothing at all; an index that another process rebuilt for another commit meanwhile; more than half of the items; invalid content, with nothing written; and by counters, that only what depends on the change is made and written (FR-015 to FR-017)
- [X] T010 [P] Extend `crates/application/tests/it/former_addresses.rs`: former addresses added from new commits equal those of the whole line, for one commit, many, merges, and a served commit that is not on the line; the commits that are read are only the new ones (R4)
- [X] T011 [P] Write `crates/application/tests/it/random_updates.rs` with a few random histories, and `crates/application/tests/it/random_updates_timing.rs` for SC-001 with 10,000: records and digest after each step equal those of a rebuild
- [X] T083 [P] Write `crates/application/tests/it/check_changed.rs`: for each kind of change, valid and invalid, the problems, items, terms, and patterns equal those of `check_content` on the new commit, among them a link, a medium, and a pattern whose target goes away, two items with one address of which neither or one changed, a parent that is gone, and a term that is gone; and by counting reads, that only the files of research R1 are read. Extend T011's histories by invalid commits (R1, FR-012, FR-016)
- [X] T012 [P] Extend `crates/whisper/tests/it/index_equivalence.rs`: the gate compares an updated index with a rebuilt one (IV, enforcement)
- [X] T013 [P] Write the benchmark `ingestion/update` in `crates/whisper/tests/benchmarks/ingestion.rs`: one changed post among many

### Implementation

- [X] T014 Extend the ports `IndexStore` and `ContentIndex`, and add `IndexUpdate`, in `crates/application/src/index/ports.rs`, as contracts/library-api.md says; raise `INDEX_SCHEMA_VERSION` to 17 (T005)
- [X] T015 Make record states and the digest from them in `crates/application/src/index/{states,digest}.rs`, with the records in `crates/application/src/index/codec.rs` (R3, T008)
- [X] T016 Write down what an item asks for while its HTML is made, in `crates/application/src/index/rendered.rs`, as `asked` and `mistakes` of its content record (`data-model.md`, *The index*, content of an item) (R2, T008)
- [X] T084 Implement `content::check_changed` in `crates/application/src/content/check.rs`, with every rule between items shared with `check_content`, as contracts/library-api.md says (R1, T083)
- [X] T017 Move the sitemap into `index/sitemap/` in `crates/adapter-index/src/{sitemap,store,layout,folder}.rs`, and take the carrying over out of `crates/adapter-index/src/rebuild.rs` (R6, T007)
- [X] T018 Implement `update` and `tidy` in `crates/adapter-index/src/{update,store,lists,reader}.rs`: delete by key and add in one commit, one segment and no old files after tidying (R5, T005, T006)
- [X] T019 Keep the former addresses and add to them, in `crates/application/src/index/{history,redirects}.rs` and `crates/application/src/index/history/{past,former}.rs`, with the length of the line in the build record (`data-model.md`, *The index*, former addresses and build record) (R4, T010)
- [X] T020 Implement `index::update` in `crates/application/src/index/update.rs`, with every function that makes a record shared with `crates/application/src/index/rebuild.rs`; it gives `data-model.md` `Updated.build`, `Updated.changed`, `Updated.written`, and `Updated.rebuilt`, where `Updated.changed` is relative to what the caller served, not to what the index had (R1, T009, T011)

**Checkpoint**: T011 passes with 10,000 histories, T013 is recorded, and a rebuild is within its present limit (T001).

---

## Phase 3: User Story 1 - New content appears without a restart (Priority: P1) 🎯 MVP

**Goal**: A verified commit on the machine is served within a minute.

**Independent Test**: Commits that add, change, move, and remove everything; each answer is compared with that of a server started on the same commit.

### Tests

- [X] T021 [P] [US1] Write `crates/application/tests/it/live_look.rs` with the fakes: every arrow of the diagram *A look* in data-model.md; nothing read but the branches' heads when nothing moved; a commit without content; several commits at once; never two looks together; a repository without a source; and that every path that a start reads from the commit is in `content/`, `media/`, or what R8 compares, so that no configuration can change unseen
- [X] T022 [P] [US1] Extend `crates/testkit/src/conformance/repository.rs` for `objects`, and `crates/testkit/src/conformance/rendered_items.rs` for `without`: what is left out, what stays, and that the former store is untouched and cannot reach the new one; with their fakes
- [X] T023 [P] [US1] Extend `crates/adapter-git/tests/it/files.rs` for `CommitFiles::at`: files of both commits side by side, the cache used on, and its size bounded after 100 commits that each change a medium (FR-023)
- [X] T024 [P] [US1] Write `crates/whisper/tests/it/live.rs`: the five scenarios with content of user story 1, by `git commit`, `git pull`, and `whisper pull` in the server's repository; pages, listings, archives, menus, widgets, search, feeds, sitemap, media, redirects, and what a theme and a plugin read, compared with a second server started on the commit, and the fingerprint too (FR-014); a kept `ETag` for each sort of answer (FR-019); a commit while the repository is locked by another command

### Implementation

- [X] T025 [US1] Divide `pull` into `fetch` and `adopt` in `crates/application/src/repository/pull.rs`, with the same outcome for `whisper pull` (R10; the present tests stay as they are)
- [X] T026 [US1] Add `objects` to `SiteRepository` in `crates/application/src/repository/ports.rs` and `crates/adapter-git/src/tree.rs`, `without` to `RenderedItems` in `crates/application/src/index/ports.rs` and `crates/adapter-cache/src/`, and `CommitFiles::at` in `crates/adapter-git/src/files.rs`, which removes files of the cache that no served commit has (T022, T023)
- [X] T027 [US1] Implement `Live` and `Current` in `crates/application/src/live.rs` and `crates/application/src/serving/ports.rs`, with `data-model.md` `ServedSite.commit`, `ServedSite.fingerprint`, and `ServedSite.since`; the event bus of `crates/application/src/extensions/events.rs` tells the commit of the state in use (R7)
- [X] T028 [US1] Implement `live::look` in `crates/application/src/live/look.rs`, with `Look` and the comparison of configuration by the ids of Git (R8, R9, T021)
- [X] T029 [US1] Take the state once for each request in `crates/adapter-http/src/{server,respond}.rs`; everything of that request uses it (R7)
- [X] T030 [US1] Run the follower in `crates/whisper/src/follow.rs`, started and stopped by `crates/whisper/src/serve.rs`: a look each minute, a new `ServedSite` with what stays in use, the exchange, and tidying after 10 s of quiet or 20 changes (R5, R7, T024)
- [X] T031 [US1] Let `KeptSitemap` follow the state in use and give up between two groups, in `crates/application/src/discovery/keep.rs` and `crates/whisper/src/sitemap.rs`; extend `crates/application/tests/it/sitemap_keep.rs` and `crates/whisper/tests/it/sitemap_written.rs` for a change while a slow filter works, and for exactly one new sitemap for each change (FR-018)

**Checkpoint**: MVP. A commit on the machine is served, and SC-002 is measured for the first time.

---

## Phase 4: User Story 3 - Nothing unverified and nothing broken (Priority: P1)

**Goal**: What is refused or invalid is never served, and the operator learns why.

**Independent Test**: Each kind of refusal and mistake is brought to a running server.

### Tests

- [X] T032 [P] [US3] Write `crates/whisper/tests/it/live_refused.rs`: unsigned, wrongly signed, not allowed, a rewritten history, a refused commit between verified ones, one that `git pull` brought, a branch that is moved back to before the served commit, a branch that disappears, a problem in another environment's branch, files changed by hand; what is served, what the log names, and where the branch is afterwards (FR-009, FR-012, SC-005)
- [X] T033 [P] [US3] Write `crates/whisper/tests/it/live_invalid.rs`: a mistake of each sort that `whisper validate` reports, one between a changed and an unchanged file, the last of several commits invalid, and the repair of each without a restart; the problems as that command shows them, at most 20

### Implementation

- [X] T034 [US3] Give `data-model.md` `Waiting.commit`, `Waiting.since`, and `Waiting.why` with `Why::{Invalid, Refused, Behind}` from `crates/application/src/live/look.rs`, and never serve an earlier commit (T032, T033)
- [X] T035 [US3] Report once, and again after a day, in `crates/application/src/live/look.rs` as a pure function of what was reported, with a table in `crates/application/tests/it/live_reports.rs`; the lines in `crates/whisper/src/follow.rs` as contracts/whisper-cli.md says (FR-030)

**Checkpoint**: SC-005 holds for refused and invalid commits.

---

## Phase 5: User Story 4 - A change of configuration waits (Priority: P1)

**Goal**: Nothing of it is applied, and the log says that a restart is needed.

**Independent Test**: Each sort of configuration, with content before it, in it, and after it.

### Tests

- [X] T036 [P] [US4] Write `crates/whisper/tests/it/live_configuration.rs`: `site.toml`, a grant, a signer, an author's name, an extension, a setting, one for another environment only; content before, in, and after it; taken back by a later commit; a restart, which serves the newest; a commit of only content, which never asks for one (FR-010, FR-011, FR-013)

### Implementation

- [X] T037 [US4] Give `Why::Configuration` with the names of what changed from `crates/application/src/live/look.rs`, against the commit of the server's start, and report it in `crates/whisper/src/follow.rs` (R8, T036)
- [X] T038 [US4] Let a start update the index of the same configuration, and build it anew otherwise, in `crates/application/src/serving/start.rs`; extend `crates/application/tests/it/serving_start.rs`

**Checkpoint**: SC-005 holds for every kind.

---

## Phase 6: User Story 2 - Visitors notice nothing (Priority: P1)

**Goal**: No request waits, fails, or sees two commits.

**Independent Test**: Requests without a pause while many commits are taken up.

### Tests

- [X] T039 [P] [US2] Write `crates/adapter-http/tests/it/current.rs`: a state exchanged between finding and sending, during a download, and during a page of a theme that reads the site; the former state is gone after its last request
- [X] T040 [P] [US2] Write `crates/whisper/tests/it/live_interrupt.rs` for SC-006: a server ended at 100 points of an update, chosen over its whole length, starts and serves a whole commit; and a full disk, by a store that fails, in `crates/application/tests/it/live_look.rs`, with another try at the next look (FR-022)
- [X] T041 [P] [US2] Write `crates/whisper/tests/it/live_timing.rs`: SC-002; SC-003 with a commit each second; SC-004 with 100,000 requests for posts that name their commit in text, title, listing, and feed; SC-007 with 1,000 commits and the size of the site's folder; SC-008

### Implementation

- [X] T042 [US2] Correct in `crates/application/src/live/`, `crates/adapter-http/src/`, and `crates/whisper/src/follow.rs` what T039 to T041 find

**Checkpoint**: SC-002 to SC-004 and SC-006 to SC-008 hold on the developer's machine and on Linux. The user sees the figures.

---

## Phase 7: User Story 5 - A push is enough (Priority: P2)

**Goal**: A signed notice makes the server fetch at once.

**Independent Test**: A push and a notice of each host; then forged, large, and many ones.

### Tests

- [X] T043 [P] [US5] Write `crates/domain/tests/it/notice.rs`: the examples that GitHub, GitLab, and Forgejo publish, for both proofs of GitLab; a body in random pieces; each header missing, twice, and malformed; `NoticeSecret` at each limit and printed; and extend `crates/domain/tests/it/{proof,random_proofs}.rs` for `Form::Forgejo`
- [X] T044 [P] [US5] Extend `crates/application/tests/it/{server_settings,secrets,secrets_settings}.rs` for contracts/configuration.md: each problem, with file, line, and the closest value
- [X] T045 [P] [US5] Write `crates/adapter-http/tests/it/notices.rs`: each row of contracts/http.md; 25 MB and one byte more, stated and unstated; slow senders; five at once; the plain port of a server with a certificate; the limits for each visitor; answers that are the same whatever the repository is; the memory while 25 MB arrive
- [X] T046 [P] [US5] Write `crates/application/tests/it/live_follow.rs` for `live::follow::next`: each arrow of the diagram *The fetcher*, as a table and as properties: never two fetches, never two within 5 s, at most one waiting, never more than six further tries, always an end
- [X] T047 [P] [US5] Write `crates/whisper/tests/it/live_notice.rs`: a push to a remote, a notice signed as each host does it, and the changed post; notices not set up; a hundred at once lead to at most two fetches; a notice that names another remote and branch; no notice and no contact with the remote (FR-002, FR-005 to FR-007)
- [X] T048 [P] [US5] Write `crates/whisper/tests/it/random_notices_timing.rs` for SC-011 with 10,000 notices, and a few in `crates/whisper/tests/it/live_notice.rs`

### Implementation

- [X] T049 [US5] Implement `NoticeSender`, `data-model.md` `NoticeSecret`, `Form::Forgejo`, and `ServersOwn::Notice` in `crates/domain/src/notice.rs`, `crates/domain/src/proof/{form,check,sign}.rs`, and `crates/domain/src/address/servers.rs` (R12, T043)
- [X] T050 [US5] Read `data-model.md` `ServerSettings.notices` in `crates/domain/src/configuration/settings.rs` and `crates/application/src/configuration/{schema,validate,serving}.rs`, with a `TrustedReader` of its own for `repository.notice` in `crates/application/src/secrets/`, and check the value in `whisper secret set` (T044)
- [X] T051 [US5] Receive notices in `crates/adapter-http/src/notice.rs`, after the checks of `crates/adapter-http/src/ingress.rs`, digested piece by piece and kept nowhere (R12, T045)
- [X] T052 [US5] Implement `live::follow::next` with `data-model.md` `Following.tries`, `Following.last_ended`, `Following.asked`, and `Following.next` in `crates/application/src/live/follow.rs` (R10, T046)
- [X] T053 [US5] Run the fetcher in `crates/whisper/src/follow.rs`: a notice wakes it, and it wakes the follower (FR-035, T047); `crates/whisper/src/serve.rs` says whether notices are accepted, and `docs/schemas/serve.schema.json` has `notices`

**Checkpoint**: a push is visible within seconds, and strangers can do nothing.

---

## Phase 8: User Story 6 - Plugins learn what was published (Priority: P2)

**Goal**: Each published change is told once, after it can be seen.

**Independent Test**: A plugin that writes down what it is told, over changes, moments, and restarts.

### Tests

- [X] T054 [P] [US6] Write `crates/domain/tests/it/content_change.rs` and extend `crates/domain/tests/it/extension_events.rs`: the event in parts at 50 changes and 16 KiB with the longest addresses, `former` only where it differs, the capability, and the version that a manifest needs
- [X] T055 [P] [US6] Write `crates/application/tests/it/live_changes.rs` for `live::changes`: published, changed, moved, hidden, removed; by a commit, a moment, a term, a parent page, a link that begins to lead somewhere, and a setting; nothing for hidden items; the order
- [X] T056 [P] [US6] Create the empty crate `crates/adapter-ops/` in the workspace, and write the suite `crates/testkit/src/conformance/told_store.rs` with its fake `crates/testkit/src/fakes/told_store.rs`, run in `crates/testkit/tests/it/`, also against broken fakes, and in `crates/adapter-ops/tests/it/conformance.rs`: nothing yet, the last note, the former or the new one after any end. It names no file, so that it holds for the engine of feature 57 too. In `crates/adapter-ops/tests/it/file.rs`: a damaged file, a newer schema, a full disk, who may read it, and a copy that is put back (IV.1)
- [X] T057 [P] [US6] Extend `crates/testkit/src/conformance/{surroundings,sandbox}.rs` and `crates/application/tests/it/plugin_content.rs`: `content.find` and `content.read` in `system.started`, `system.stopping`, and `content.changed`, with and without `read-content`; nothing hidden; a new address is there already when told
- [X] T058 [P] [US6] Write `crates/whisper/tests/it/content_changed.rs`: the eight scenarios of user story 6; a scheduled item within a minute; several commits while a slow plugin works; a plugin that fails or is in quarantine; restarts with changed content and changed configuration; no note, a note of a commit that is gone; a server ended between telling and noting; what a plugin that only follows learns about hidden items
- [X] T059 [P] [US6] Write `crates/whisper/tests/it/content_changed_sdk.rs` with one plugin in each language, and extend `crates/whisper/tests/it/sdk_parity.rs`, `crates/sdk/tests/it/`, and `crates/sdk-test/tests/it/` for contracts/sdk.md
- [X] T060 [P] [US6] Write `crates/application/tests/it/random_told.rs` with a few, and `crates/application/tests/it/random_told_timing.rs` for SC-010 with 1,000 random histories, moments, and restarts, against a plain comparison of whole sites; the same with hidden items added

### Implementation

- [X] T061 [US6] Implement `data-model.md` `ContentChange` with `ContentChange.former`, `EventName::ContentChanged`, and `Capability::FollowContent` in `crates/domain/src/content/change.rs` and `crates/domain/src/extension/{events,capability,phase,interface,version}.rs`; the interface becomes 0.3.16 (T054)
- [X] T062 [US6] Implement `live::changes` in `crates/application/src/live/changes.rs`, from the candidates of R13 (T055, T060)
- [X] T063 [US6] Implement `FileTold` in `crates/adapter-ops/src/lib.rs`, and the port `ToldStore` with `data-model.md` `Told.schema`, `Told.environment`, `Told.commit`, and `Told.moment` in `crates/application/src/live/told.rs`. The port says nothing of files or engines. (R14, T056)
- [X] T064 [US6] Allow reading in the phase `system`, and add `EventBus::changed`, in `crates/application/src/extensions/{events,reading}.rs` and `crates/adapter-sandbox/src/` (T057)
- [X] T065 [US6] Run the teller in `crates/whisper/src/tell.rs`, started and stopped by `crates/whisper/src/serve.rs`: after an exchange, at the next moment, and after a start with the noted state in `index/told/`; the note after telling (R13, R14, T058)
- [X] T066 [US6] Add the event to both SDKs in `crates/sdk/src/`, `crates/sdk-test/src/`, and `sdk/assemblyscript/assembly/`, to the test files in `crates/adapter-toolchain/src/`, and to `whisper extension` where it lists capabilities (T059)

**Checkpoint**: SC-010 holds. TD-70 is measured: how long a start after a change compares.

---

## Phase 9: User Story 7 - The remote is away (Priority: P3)

**Goal**: The site is served as ever, tries end, and a start says what is new.

**Independent Test**: A remote that is taken away, refuses, is silent, sends without end, and comes back.

### Tests

- [X] T067 [P] [US7] Extend `crates/testkit/src/conformance/repository.rs` and its fake for `remote_heads` and `GitError::TooSlow`, and write `crates/adapter-git/tests/it/time_limits.rs`: a remote that is silent, slow, and endless, over HTTPS (the only remote protocol here with a connection of its own), for `fetch` and `remote_heads`; nothing in the repository afterwards that a reference leads to
- [X] T068 [P] [US7] Write `crates/whisper/tests/it/live_remote.rs`: a notice while the remote is away, its return within the tries, the end after six, a notice during a pause, new credentials, a stop during a fetch; and a start with a remote that is ahead, equal, away, and silent, which takes no longer and fetches nothing (FR-008, FR-034); extend `crates/whisper/tests/it/{serve,pull}.rs` for a start that no longer pulls, and one without a repository

### Implementation

- [X] T069 [US7] Implement `remote_heads` and the limits in `crates/application/src/repository/ports.rs` and `crates/adapter-git/src/remote.rs`, in a thread that is left behind when a limit is over (R10, R11, T067)
- [X] T070 [US7] Clone or verify, and never pull, in `crates/application/src/serving/start.rs`; ask the remote once from the fetcher in `crates/whisper/src/fetch.rs`; a stop does not wait for it (R11, T068)

**Checkpoint**: a fault of the remote is only seen in the log.

---

## Phase 10: User Story 8 - An operator sees where a server stands (Priority: P3)

**Goal**: The log alone, and the metrics alone, say why a commit is not there.

**Independent Test**: Each way in which a commit fails to appear, found from each of the two.

### Tests

- [X] T071 [P] [US8] Write `crates/whisper/tests/it/live_reports.rs`: each line and metric of contracts/whisper-cli.md; the health address meanwhile (FR-032); no secret, address of a sender, or text of an item in any of them (FR-031); a notice refused a thousand times is one line in a minute

### Implementation

- [X] T072 [US8] Add the metrics and spans to `crates/application/src/telemetry/catalogue.rs`, and record them in `crates/whisper/src/{follow,tell}.rs` and `crates/adapter-http/src/notice.rs` (T071)

**Checkpoint**: every story works by itself.

---

## Phase 11: Polish & Cross-Cutting Concerns

- [X] T073 [P] Write `crates/whisper/tests/it/live_docs.rs`: the settings, the commands, and the example plugin of the guide, taken from its text, in both languages; each reason of FR-030 is in the guide with what to do
- [X] T074 Write `docs/guide/live-content.md`: what is taken up and what needs a restart, authors' data among it; webhooks at GitHub, GitLab, and Forgejo, only encrypted, also behind a proxy; what to do for each report; that a commit is public within seconds; copying `ops/`. Change `docs/guide/{usage,configuration,secrets,extensions}.md`: a start does not pull; the event, that it can come twice, and that each server tells for itself (T073)
- [X] T075 [P] Update `docs/arc42/`: 03 (notices), 04, 05 (`adapter-ops`, the threads), 06 (start, look, notice, telling), 07, 08 (index, trust, telemetry), 09 (AD-160 to AD-165, and what AD-055 to AD-059 and AD-153 left open), 10, 11 (R-49 to R-51, TD-69, TD-70, TD-29 paid, TD-37 to feature 40), 12, and `docs/arc42/workspace.dsl`; regenerate and check the diagrams
- [X] T076 Note in the AD-164 of `docs/arc42/09_architecture_decisions.md` that the engine of feature 57, most likely SQLite or something like it, takes over the note of `ops/told.toml` and then deletes the file, and that only `adapter-ops` changes for it; `docs/features.md` keeps the text of feature 57 (R14)
- [X] T077 [P] Change FR-002 and FR-003 of `specs/018-server-runtime/spec.md` and FR-031 of `specs/038-sitemaps-discovery/spec.md` (the sitemap is beside the content index, R6), "(changed by feature 39)", and write `docs/changelog.md`
- [X] T078 [P] Update the test names, benchmark, timing tests, and the profile in `docs/contributing/engineering-standards.md`, and check that `cargo xtask check --only dependency-graph` knows `adapter-ops`
- [X] T079 Build `domain`, `application`, `adapter-config`, and `adapter-index` for mobile with `cargo xtask`, and look through all new code for closures and branches without a test on each platform
- [X] T080 Compare the benchmarks with `bc99ea5e` on Linux, and idle memory and the start of a server with T001 (SC-008, SC-009)
- [X] T081 Run `specs/039-live-content-updates/quickstart.md` 1 to 7, and write the results into `specs/039-live-content-updates/plan.md`, *After Phase 1 Design*
- [X] T082 Ask the user for quickstart 8 and 9, which need accounts and people, above all a delivery of a real Forgejo; record in `specs/039-live-content-updates/progress.md` what was done and what was not (SC-012)

---

## Dependencies & Execution Order

- **Setup** first; T002 decides whether the plan stands. T003 and T004 depend on nothing.
- **Foundational** blocks all stories. T014 before T015 to T020; T015 and T016 before T020; T018 and T019 before T020.
- **US1** needs Foundational. **US3**, **US4**, and **US2** need US1. **US5** needs US1 (T025, T030). **US6** needs US1 and T038. **US7** needs US5 (T052, T053). **US8** needs all that it reports.
- In each story: tests, then implementation. Tasks that name the same file run one after the other: `live/look.rs` (T028, T034, T035, T037), `follow.rs` (T030, T035, T037, T053, T070, T072), `serve.rs` (T030, T053, T065), `start.rs` (T038, T070), `conformance/repository.rs` (T022, T067).

## Coverage of the requirements

| Requirement | Tests | Implementation |
| ----------- | ----- | -------------- |
| FR-001 | T021, T024 | T028, T030 |
| FR-002 | T047 | T053 |
| FR-003 | T043, T044, T045 | T049, T050, T051 |
| FR-004 | T043, T044, T045 | T049, T050, T051, T074 |
| FR-005 | T047, T048 | T051, T053 |
| FR-006 | T045, T071 | T051 |
| FR-007 | T046, T047 | T052, T053 |
| FR-008 | T046, T067, T068 | T052, T069 |
| FR-009 | T032 | T025, T028 |
| FR-010 | T021, T036 | T028, T034, T037 |
| FR-011 | T036 | T037 |
| FR-012 | T032, T033 | T020, T034 |
| FR-013 | T036 | T028, T037 |
| FR-014 | T011, T024 | T020, T030 |
| FR-015 | T009 to T012 | T014 to T020 |
| FR-016 | T009, T010, T013, T041 | T018, T019, T020 |
| FR-017 | T009, T022 | T020, T026, T030 |
| FR-018 | T031 | T017, T031 |
| FR-019 | T024 | T029 |
| FR-020 | T039, T041 | T027, T029 |
| FR-021 | T039, T041 | T029, T030 |
| FR-022 | T005, T006, T040 | T018, T030 |
| FR-023 | T006, T023, T041 | T018, T026, T030 |
| FR-024 | T054, T055, T058, T059 | T061, T062, T066 |
| FR-025 | T054, T058 | T061, T065 |
| FR-026 | T055, T058, T060 | T062 |
| FR-027 | T057, T058 | T064, T065 |
| FR-028 | T056, T058, T060 | T063, T065 |
| FR-029 | T058, T060 | T065, T074 |
| FR-030 | T035, T071 | T035, T037, T072 |
| FR-031 | T071 | T072 |
| FR-032 | T071 | T030 |
| FR-033 | T073 | T074 |
| FR-034 | T067, T068 | T069, T070 |
| FR-035 | T047 | T053 |
| SC-001 | T011, T024 | T020 |
| SC-002 | T041 | T030 |
| SC-003 | T041 | T018, T029 |
| SC-004 | T041 | T029 |
| SC-005 | T032, T033, T036 | T034, T037 |
| SC-006 | T040 | T018, T030 |
| SC-007 | T041 | T026, T030 |
| SC-008 | T041, T080 | T028, T053 |
| SC-009 | T080 | T029 |
| SC-010 | T060 | T062, T065 |
| SC-011 | T048 | T049, T051 |
| SC-012 | T073, T082, by hand | T035, T074 |

## Parallel Examples

- Setup: T003 and T004. Foundation: T005 to T013. US1: T021 to T024. US3: T032, T033. US2: T039 to T041.
- US5: T043 to T048. US6: T054 to T060. US7: T067, T068. Polish: T075 to T078.

## Implementation Strategy

1. **MVP**: phases 1 to 3: a commit on the machine is served without a restart. It is not released before phases 4 to 6, which make it safe.
2. **Then**: US5 for webhooks, US6 for plugins, US7 and US8 for operators.
3. What is uncertain is measured first (T002), and speed at T013 and T041, before more is built on it.
4. Everything goes into one pull request, as the feature is finished in one commit and one CI run.
