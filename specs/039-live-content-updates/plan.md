# Implementation Plan: Live Content Updates

**Branch**: `039-live-content-updates` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/039-live-content-updates/spec.md`

## Summary

A running server looks at its own repository each minute, and fetches when the Git host sends it a notice. Of a new verified commit that changes only content, the changed files and what depends on them are checked, together with the rules between all items; it is then written into the index as the records that differ, and then served by one exchange of a pointer.

- **Index**: an update shares every function with a rebuild and gives the same records and the same digest. What an item asked for while its HTML was made says what depends on what (research R1 to R4).
- **Requests**: each keeps the state that it began with. None waits (R7).
- **Three threads** beside the server's: the *follower* looks and takes up, the *fetcher* talks to the remote, the *teller* tells plugins. A slow remote or plugin holds up nobody (R9, R10, R13).
- **Notices**: one address, off by default, with the proofs of GitHub, GitLab, and Forgejo (R12).
- **Plugins**: the event `content.changed`, and a small note of up to where they were told (R13, R14).
- **Start**: no pull any more; it asks once whether the remote has something new (R11).
- **Beside it**: the `chrono` warning (R15) and smaller CI caches (R16), as the user asked.

The host interface becomes 0.3.16, and the index schema 17.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK.

**Primary Dependencies**: none new.

**Storage**: the content index (derived) gets states and former addresses; the sitemap gets a folder of its own in it. New: the first part of the operational store (authoritative), one small file.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the known deviation of features 24 to 38 (Complexity Tracking).

| What | How |
| ---- | --- |
| Update equals rebuild (FR-014 to FR-016, SC-001) | `application`, with the real index: each kind of change once; a few random histories. Release build: 10,000 random histories, 1,000 of them with every answer |
| Work follows the change (FR-016, FR-017) | `application`: which records are written and which items are made again, counted, for one post, a pattern, a term, a parent page |
| Writing (FR-010, FR-022, FR-023) | Suite `index_update`: whole or not at all, beside open readers, after a drop, tidying, on each platform; a full disk by a store that fails |
| One request, one commit (FR-020, FR-021, SC-004) | `whisper`, release build: 100,000 requests during updates of posts that name their commit everywhere |
| Looking (FR-001, FR-009 to FR-013, SC-005) | `application`: every row of the diagram; `whisper`: commits by hand, `git pull`, refused, invalid, each part of the configuration, a rewritten history |
| Fetching (FR-002, FR-007, FR-008) | `application`: `follow::next` as a table and as properties. `adapter-git`: a remote that is silent, slow, or endless meets the limits |
| Asking at a start (FR-034) | Suite of `SiteRepository`; `whisper`: remote ahead, equal, away; the start does not wait |
| Notices (FR-003 to FR-006, SC-011) | `domain`: the published examples of each host, a body in random pieces. `adapter-http`: each answer. Release build: 10,000 forged or large ones, and none leads to a fetch |
| Sitemap (FR-018) | The present suite and tests in the new folder; a change while a slow filter works |
| Event and note (FR-024 to FR-029, SC-010) | `application`: comparing against a plain model; suite `told_store`; `whisper`: both SDKs, scheduled items, restarts, ends between telling and noting. Release build: 1,000 random histories |
| Reports (FR-030, FR-031) | `whisper`: each line and metric; the second time not before a day; no secret, address, or text |
| Ends at any moment (FR-022, SC-006) | `whisper`: 100 points, on macOS and Linux with `kill`, on Windows with `TerminateProcess` |
| Speed and memory (SC-002, SC-003, SC-007, SC-008) | Timing test `live_timing` |
| Cost of a page (SC-009) | The present benchmarks, with their present limits; a new one, `ingestion/update` |
| Guide (FR-033) | `whisper`: settings and the example plugin from the guide's text, in both languages |
| Real hosts, people (SC-012) | By hand, [quickstart](quickstart.md) 8 and 9 |

**Target Platform**: server on macOS, Windows, and Linux. `domain`, `application`, `adapter-config`, and `adapter-index` still build for mobile.

**Project Type**: one new crate, `adapter-ops`. Changed: `domain`, `application`, `adapter-cache`, `adapter-git`, `adapter-http`, `adapter-index`, `adapter-sandbox`, `adapter-config`, `adapter-toolchain`, `testkit`, `whisper`, `sdk`, `sdk-test`, `xtask`, the AssemblyScript SDK, and the starters.

**Performance Goals**: SC-002, SC-003, SC-007 to SC-009; a rebuild stays under 60 s and a start within its present limits, although states are written too.

**Constraints**: model-free request path; no limit of a present test changes; CI keeps its jobs and parts and stays at about 15 minutes; an idle server keeps nothing of the site's text in memory for this.

**Scale/Scope**: 10,000 posts for the targets; 100,000 work, with more time for the rules between all items.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: a push is enough to publish. **Safety**: the same check of signers and content as at a start, the whole commit or nothing, and a notice can only say "fetch". **Performance**: requests take a pointer once; everything else is on threads of its own. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Generic ports, no `dyn`. `Current` and `Live` are resolved when compiling. The benchmarks of serving keep their limits. |
| 3 | Crates added or changed, circle of each, edges inward | I | New: `adapter-ops`, outer circle, depends on `application` and `domain`. Rules and texts in `domain`; use cases and ports in `application`; storage, Git, HTTP, and memory in their adapters; threads in `whisper`. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None in the project. `adapter-ops` uses `toml`, which `adapter-config` has. |
| 6 | Data stores | IV | See the register: one new, authoritative; the index stays derived. |
| 7 | Extension write paths | V | None. The event only tells. |
| 8 | No model on the request path | VI | Yes: no model is involved, and no request waits for a plugin's event, a fetch, or an update. |
| 9 | Trust boundaries and capabilities | IX | Yes. Notices are checked before anything happens, in constant time, bounded, and never parsed. The secret is only read by a trusted reader of its own. New capability `follow-content`; content needs `read-content` as before. The sandbox and its limits are the present ones. Nothing hidden is told. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: X.7 by the check that a start and `whisper pull` use. The new setting is of the machine, like the remote. |
| 11 | Deterministic, no global mutable state | XI | Yes: XI.2 allows exactly this, content only. The commit and the configuration give the index and the fingerprint, by whatever way they came. |
| 12 | Administration local-first | XII | Yes: a notice carries no command but "fetch from your own remote". Everything works without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: spans, metrics, and lines for each step. XIII.3: tries that end and pauses for fetches, a time limit for the question at a start. A stop ends the threads between two steps, and a killed one leaves a whole state. |
| 14 | New `unsafe` | XIV | One module, `memory` of `whisper`, with two functions of glibc, approved by the user on 2026-12-28 after the first runs of CI (research R20). They are reachable only through FFI, take no pointer, and are called on Linux with glibc only. Miri cannot run them, which their entry in the allowlist says, by a field approved on the same day. |
| 15 | Pure logic, no panics, documented | XV | Yes: `follow::next`, `changes`, and what an update must write are functions of values. What threads share is behind `Shared`, in adapters. |
| 16 | Contracts and their tests | XVI | Below. New ports `IndexUpdate` and `ToldStore`, with fakes and suites; five are extended, with theirs. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. The known deviation covers the SDK and the starters (Complexity Tracking). |
| 18 | Platforms | XVIII | All. On Windows, files that a reader has open stay until a later tidying; the suite tests it. |
| 19 | Within core scope | Scope | Yes: serving a verified commit is a primitive. Reports to search engines and emptying other caches are for plugins. |
| 20 | Quality targets | Targets | Request latency, idle footprint, startup, index equivalence, determinism, extension API: tests above. |
| 21 | Merge gates | Gates | All present gates apply. The gate for index equivalence, until now a rebuild against a rebuild, gets what IV asks for: an updated index against a rebuilt one. New in `timing`: `live_timing`, `random_updates_timing`, `random_told_timing`; in `benchmarks`: `ingestion/update`. Accessibility: `docs` change only. |
| 22 | arc42 | Docs | 03, 04, 05, 06, 07, 08, 09, 10, 11, 12, and the model `workspace.dsl`. |

## Contracts

Details: [configuration](contracts/configuration.md), [http](contracts/http.md), [host-interface](contracts/host-interface.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `NoticeSender`, `NoticeSecret`, `Form::Forgejo`, `ContentChange` | domain | public types | Pure; what is a good secret; what plugins are told |
| `Capability::FollowContent`, `EventName::ContentChanged` | domain | public types | [host-interface](contracts/host-interface.md) |
| `IndexStore`, `ContentIndex` | application | port traits, extended | Updating, tidying, states |
| `IndexUpdate` | application | port trait, new | All at once or nothing |
| `index::update` | application | use case, new | Same as a rebuild |
| `repository::{fetch, adopt}` | application | use cases, from `pull` | Network and local halves |
| `SiteRepository` | application | port trait, extended | `remote_heads`, `objects`, a limit for `fetch` |
| `live::{look, changes}`, `live::follow::next`, `Live`, `Current` | application | use cases and types, new | [library-api](contracts/library-api.md) |
| `RenderedItems::without` | application | port trait, extended | What stays prepared |
| `ToldStore` | application | port trait, new | The former or the new note |
| `serving::start` | application | use case, changed | Never pulls |
| `Server::run` | adapter-http | public function, changed | Takes a `Current` |
| `POST /_whisper/repository/notice` | adapter-http | HTTP | [http](contracts/http.md) |
| Host interface 0.3.16 | adapter-sandbox | host interface | [host-interface](contracts/host-interface.md) |
| Both SDKs, test files | sdk, sdk-test, AssemblyScript | public API, file format | [sdk](contracts/sdk.md) |
| `[server.notices]`, `serve`, `secret set` | whisper | settings, CLI | [configuration](contracts/configuration.md), [whisper-cli](contracts/whisper-cli.md) |

## Dependency Register

None.

## Data Store Register

| Store | Class | Engine, and why | Owner | Backup or rebuild |
| ----- | ----- | --------------- | ----- | ----------------- |
| Content index (changed) | Derived | `tantivy`, as before; the sitemap in a second index in the same folder, so that two writers do not wait for each other | `adapter-index` | `whisper rebuild-index`, or the next start |
| Operational store, first part (new): up to where plugins were told | Authoritative: not in Git | One TOML file with a schema version, put in place at once and waited for on the disk. An engine for one record would only cost | `adapter-ops` | Copy `ops/`; restoring is tested. Lost, only announcements are missed. One for each server, which is its only writer; feature 65 decides who tells when a site has several (IV.8). Migrations go forward only. Feature 57 will most likely bring SQLite or something like it, and takes the note over; the port names no engine |

## Dispatch Register

None.

## New decisions, risks, and debt (arc42 09 and 11)

- **AD-160**: An update reads and checks the changed files and what depends on them, takes every other item from the index, checks the rules between all items, writes the records that differ, and shares its functions with a rebuild. What an item asked for says what depends on it.
- **AD-161**: A request keeps the state that it began with; states are exchanged as a whole.
- **AD-162**: A running server never asks its remote by itself. Notices make it fetch, and a start only asks.
- **AD-163**: The sitemap has an index of its own. Replaces that part of AD-153.
- **AD-164**: Plugins are told of the difference between two states, not of commits; only the last told commit and moment are kept.
- **AD-165**: Libraries are built without line tables in the `dev` profile, for smaller caches of CI.
- **R-49**: *A notice does not arrive.* The site stays old until the next one. A pull on the machine helps, and a start says that there is something new.
- **R-50**: *A wrong commit is public within seconds.* There is no step between a push and the visitors. Signers and the check are as before; a revert is just as fast.
- **R-51**: *A plugin is told twice* if the server ends at the wrong moment. The guide says how to live with it.
- **TD-29** is paid. **TD-37** goes to feature 40, with its reason.
- **TD-69**: *Each commit compares all items.* No file of an unchanged item is read, but the rules between items, such as two with one address, look at every item. That grows with the site (research R1).
- **TD-70**: *A start after a change builds the former state again* to tell plugins what is different. It takes about as long as a rebuild, in the background.

## Project Structure

### Documentation (this feature)

```text
specs/039-live-content-updates/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, http, host-interface, library-api, sdk, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/  notice.rs (new), content/change.rs (new), proof/{check,form,sign}.rs,
│                address/servers.rs, configuration/settings.rs,
│                extension/{capability,events,interface,phase,version}.rs
├── application/src/  live.rs, live/{look,follow,changes,told}.rs (new),
│                index/{update (new),states (new),ports,rebuild,digest,redirects,rendered,codec}.rs,
│                index/history/, repository/{pull,ports}.rs, serving/{start,ports,answer}.rs,
│                discovery/keep.rs, extensions/events.rs, configuration/{serving,validate,schema}.rs,
│                secrets/use_cases.rs, telemetry/catalogue.rs
├── adapter-ops/  (new) src/lib.rs, tests/it/
├── adapter-index/src/      update.rs (new), {rebuild,store,layout,lists,reader,sitemap}.rs
├── adapter-git/src/        {remote,files,tree}.rs
├── adapter-http/src/       notice.rs (new), {server,respond,endpoint,ingress}.rs
├── adapter-cache/, adapter-config/, adapter-sandbox/, adapter-toolchain/
├── sdk/, sdk-test/
├── testkit/src/{fakes,conformance}/, git.rs
└── whisper/  src/{follow,tell (new),serve,sitemap,outbound}.rs,
              tests/it/{live,notice,content_changed}*.rs (new), tests/benchmarks/ingestion.rs
sdk/assemblyscript/
Cargo.toml, .cargo/audit.toml
docs/  features.md (39), guide/{live-content (new),usage,configuration,secrets,extensions}.md,
       changelog.md, schemas/serve.schema.json, contributing/engineering-standards.md, arc42/
specs/018-server-runtime/spec.md  # FR-002 and FR-003, "(changed by feature 39)"
```

**Structure Decision**: `adapter-ops` is new, as an authoritative store needs an owner (IV.4) and feature 57 already gives it this name. The threads are in `whisper`, beside those for services and the sitemap; what they do is in `application`.

**Order of the work**: the index and its equality first, as everything rests on it; then the exchange of states, looking, the start, notices and fetching, the event, reports, and the guide.

## Spec Changes (approved on 2026-12-27)

1. **What a plugin can do at a start** (FR-027): the spec assumes that a plugin can read content in the event of a server's start. Today it cannot. This feature allows it in all events outside of requests: start, stop, and changed content.
2. **Work that follows the size of the site** (FR-016): beside the rules between all items, the index is merged into one piece, 10 seconds after the last change or after 20 changes. That took 0.12 s for 10,000 short posts. Nobody waits for it.
3. **What the server does with a refused commit that was pulled by hand** (FR-009): it moves the branch back to the last verified commit, as each start does today, but now within a minute.
4. **What "changed" means for plugins** (FR-024): what visitors see at the item is different, so also when a link in it begins to lead somewhere. Several commits in short order may be told as one, and what appeared and disappeared in between is not told (FR-029).
5. **Bounds that the spec left open** (FR-004, FR-006, FR-008): a secret has at least 32 characters, 10 of them different; a notice at most 25 MB; a fetch at most 10 minutes. A notice during a pause brings the next try forward, but not to less than a minute after a failure.

## Complexity Tracking

| Departure | Why it is needed | Simpler alternative, and why not |
|-----------|------------------|----------------------------------|
| XVII.4: platform-specific code covered on its own platform | The starters' and the SDK's code runs inside WebAssembly, which `llvm-cov` cannot measure (TD-51, as in features 24 to 38) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |

## After Phase 1 Design

Checked again on 2026-12-27: every row is answered. VII and IX have no departure.

**Measured**, on the developer's Mac: the whole check, a whole rebuild, small commits, opening, reading with many segments and deleted records, merging (research, first table), and the size of build files (R16).

**Not yet measured**, and among the first tasks: a whole update in the real code; what states add to a rebuild; memory during an update and after 1,000 (SC-007, SC-008); the same on CI's computers, where FR-016 allows a second.

**Changed on 2026-12-27, approved by the user**: the check of all content for each commit took 3.3 s for 10,000 posts of 10 KB, against the second of FR-016. Only the changed files and what depends on them are checked now (research R1). No requirement of the spec changes.

If a fetch does not end in time, its thread is left behind, and at worst objects stay to which nothing refers.

### Results of the quickstart, 2026-12-28

Steps 1 to 5: 25, 188, 111, and 48 tests pass (the last has those of the guide). Step 6, all 9 tests, on the developer's Mac:

| What | Goal | Found |
| ---- | ---- | ----- |
| SC-001: 10,000 random histories, each step compared with a rebuild | the same | the same, 6.7 s |
| SC-002: a changed post or page of 10,000 posts is visible after the commit is on the disk | 5 s | 0.52 to 0.63 s |
| SC-003: 95 % of the answers to 50 visitors while commits are taken up | 50 ms | 2.2 ms |
| SC-004: 100,000 answers while 53 commits are taken up | none from two commits | none |
| SC-006: ended at 100 points of taking up a commit | a whole commit is served afterwards | always; 72 times the new one, 28 times the former |
| SC-007: memory and space after 1,000 commits | at most a tenth more | from 39,116 to 34,406 KB; from 327,987 to 337,014 bytes |
| SC-008: idle, on Linux, 1,000 posts | 51,200 KB | 42,420 to 42,584 KB, and 41,592 to 41,828 KB before |
| SC-008: processor time without news | under 0.5 % | 10 ms in 10 s with ten looks, which is 0.1 % |
| SC-010: 1,000 random histories with restarts, told and compared | exactly what a visitor finds | the same, 2.0 s |
| SC-011: 10,000 notices without a right proof | nothing is fetched | nothing; 1.3 MB more memory |

Step 7 (SC-009), instructions against `bc99ea5e` on Linux: no benchmark costs more than 5 % more. The most are `resolution/redirect` (+3.3 %), `rendering/stored-post` (+2.5 %), `ingestion/rebuild-index-full` (+2.4 %), and `serving/request` and `serving/answer` (+2.2 % each). The new `ingestion/update` takes 113 million, and a rebuild of the same kind of site 4,852 million.

A server of 1,000 posts starts in 26 ms on Linux, as before.
