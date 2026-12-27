# Implementation Plan: Sitemaps, robots.txt, and Discovery Metadata

**Branch**: `038-sitemaps-discovery` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/038-sitemaps-discovery/spec.md`

## Summary

A thread of the server writes the sitemap when something changes that it depends on, and stores the finished files in the content index. Requests only read them. Code of extensions filters what goes into them, and plugins can read published content.

- **Stored once**: a set of files and what it was made from are one commit of the index. The same key after a restart: nothing is done (research R1, R2).
- **Written in one pass**, in groups of 20 entries, with memory that does not grow with the site (R3).
- **Filters**: two typed events and one call, in a sandbox of their own. An extension that fails is left out as a whole (R4, R5).
- **Content for plugins**: the lookups of themes, with the item of the page and texts without markup (R6, R7).
- **robots.txt**: written once at start, from settings and declarations (R10).
- **Kept out**: one header, at the one place that every answer passes. Every environment but the public one gets it (R11).
- **Pages**: the value `discovery`, with `{{ discovery.head }}` (R12). A plugin's canonical address takes the place of ours (R13).
- **Icon**: a reference as in feature 37, checked with its parts (R14).

The host interface becomes 0.3.15, and the index schema 16.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its SDK and starter.

**Primary Dependencies**: none new.

**Storage**: none new. The content index, which is derived, gets records for the sitemap.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the known deviation of features 24 to 37 (Complexity Tracking).

| What | How |
| ---- | --- |
| Public environment, rules for crawlers, robots.txt, XML, plain text (FR-010 to FR-015, FR-036) | `domain`: every rule and edge case; properties: always valid, never too large, nothing of the owner's taken away |
| Storing (FR-031) | New suite `sitemap_store`: whole or not at all, beside readers, after a rebuild, while locked; on each platform |
| When it is written (FR-030, SC-010) | `application`: each row of R2's table; `whisper`: files written and filters asked are counted, over a thousand requests, a restart, and each sort of change |
| Files (FR-001 to FR-009, SC-001) | `application`: each limit, front and posts page; release build: 10,000 random sites with and without hidden items |
| Filters (FR-027, user story 8) | `application` and `whisper`: both SDKs; wrong answers, out of work, out of time, no free place, two extensions, hidden and foreign addresses |
| Content for plugins (FR-032 to FR-035, SC-013) | The suite of `Surroundings`, for themes and plugins; every phase; not granted; 1,000 random sites with hidden items added |
| Kept out (FR-014, SC-005) | `whisper`: each sort of answer, also of endpoints, health, errors, and the port that leads to HTTPS |
| Canonical address (FR-018, FR-022, SC-006) | `application` and `adapter-markup`: each kind of page; 1,000 random pages with random proposals |
| Icon (FR-024 to FR-026) | `application`: every fault with its place; `whisper`: with and without variants |
| Old themes and plugins (FR-023, user story 10) | `whisper`: their pages from before, byte for byte |
| Accessibility (SC-009) | Gate `accessibility` |
| Speed and memory (SC-002, SC-003, SC-007, SC-011, SC-012) | Timing tests `sitemap_timing` and `plugin_content_timing`; new benchmarks `serving/sitemap` and `plugins/content`; the present ones with their present limits |
| Guide (FR-029, SC-014) | `whisper`: the examples and the SEO plugin from the guides' text, in both languages |
| People and foreign checkers (SC-004, SC-008) | By hand, [quickstart](quickstart.md) 8 and 9 |

**Target Platform**: server on macOS, Windows, and Linux. `domain`, `application`, and `adapter-config` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-http`, `adapter-index`, `adapter-sandbox`, `adapter-markup`, `adapter-config`, `adapter-policy`, `adapter-toolchain`, `testkit`, `whisper`, `sdk`, `sdk-test`, the AssemblyScript SDK, the default theme, and the starters.

**Performance Goals**: SC-002, SC-003, SC-007, SC-011, SC-012; a large rebuild stays under 60 s; a server starts within its present limits.

**Constraints**: model-free request path; no limit of a present test changes; CI keeps its jobs and stays at about 15 minutes; an idle server keeps nothing of the sitemap in memory and takes no processor time.

**Scale/Scope**: 100,000 items, 50 files; 100 named crawlers; 10,000 added addresses for each extension.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: what is published is found, and pages can have good descriptions. **Safety**: everything passes `Visitors`, so nobody learns of a hidden item; after a change the former sitemap is never sent. **Performance**: requests only read; filters have a thread and places of their own; a plugin that does not read costs nothing more. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Generic ports, no `dyn`. The present benchmarks, two new ones, and two timing tests. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules and texts in `domain`, use cases and ports in `application`, storage in `adapter-index`, calls in `adapter-sandbox`, answers in `adapter-http`, finding links in `adapter-markup`, the thread and commands in `whisper`. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | `rustix` in `adapter-sandbox`, for macOS and Linux: the processor time of a thread has no safe function in the standard library. It is there already, under `tempfile` and others, and is used with the C library, as its own way of asking crashes under `valgrind`, which the benchmarks need. For Windows `winsafe`, which counts the cycles of a thread without `unsafe` in our code; it has no dependencies and one owner, and the user approved it on 2026-12-27. Decided with AD-158, after the plan was approved. |
| 6 | Data stores | IV | None new. The sitemap is a derived part of the content index, owned by `adapter-index`: never backed up, and made again from Git by a server after any rebuild. |
| 7 | Extension write paths | V | Extensions write nothing. What a filter says is a proposal that the host checks and uses for a derived file. |
| 8 | No model on the request path | VI | Yes: no model is involved, and no request waits for a filter. |
| 9 | Trust boundaries and capabilities | IX | Yes. New capability `guide-crawlers`; `read-content` now also for plugins; both granted by the owner. Typed events and one typed call, in the sandbox, under the present limits. Hidden and missing items look the same. Every answer is checked. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: all settings are in `site.toml`, and rules of extensions in their manifests. |
| 11 | Deterministic, no global mutable state | XI | Yes: key and moment give the files, whether a server was restarted or not (R2). What depends on time or places is that a filter can fail; the log then says so. |
| 12 | Administration local-first | XII | Yes: every command works without a network, and no search engine is told. |
| 13 | Tracing, typed errors, containment | XIII | Yes: a span and a counter for each writing, a line for each extension left out. A failure costs only that extension's part. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `domain::discovery` and `discovery::due` are pure and total. |
| 16 | Contracts and their tests | XVI | Below. New ports `SitemapStore` and `SitemapWriting`, with a fake and a suite. `Surroundings`, `Sandbox`, and `InsertionMarkup` are extended, with theirs. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. One known deviation covers the SDK and the starters (Complexity Tracking). |
| 18 | Platforms | XVIII | As above. Replacing files that a reader has open is tested on Windows by the suite. |
| 19 | Within core scope | Scope | Yes: primitives that SEO plugins need and only the core can give. Descriptions, previews, structured data, and reports to search engines stay with extensions. |
| 20 | Quality targets | Targets | Request latency, startup, large rebuild, accessibility, determinism, error transparency, extension API: tests above. |
| 21 | Merge gates | Gates | All present gates apply. New in `timing`: `sitemap_timing`, `plugin_content_timing`, `random_sitemap_timing`; in `benchmarks`: `serving/sitemap`, `plugins/content`. Accessibility of admin clients stays not applicable. |
| 22 | arc42 | Docs | 03, 05, 06, 07, 08, 09, 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [http](contracts/http.md), [host-interface](contracts/host-interface.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `discovery`, `RenderedContent::plain_text`, `Environments::public` | domain | public types and functions | Files, entries, robots.txt, XML, plain text; pure |
| `Capability::GuideCrawlers`, `EventName::{SitemapEntries, SitemapAdditions}`, `HostCall::SitemapAnswer`, `Manifest::crawlers` | domain | public types | [host-interface](contracts/host-interface.md) |
| `Resolution::File` | domain | public type, extended | For `address resolve` |
| `SitemapStore`, `SitemapWriting` | application | port traits, new | A set is stored whole or not at all |
| `discovery::{write, due}` | application | use cases, new | R2 and R3 |
| `SitemapFilters`, `Reading` | application | traits, new | How extensions are asked, and what they can read |
| `Surroundings` | application | port trait, extended | `shown`, texts, and `sitemap.answer`; also for plugins |
| `RequestPhases` | application | trait, changed | Gets a `Reading` |
| `InsertionMarkup::places` | application | port trait, extended | Canonical links of a page |
| `Answers`: `Place::Discovery`, `Answer::{Text, Waiting}`, `reading` | application | port trait, extended | [http](contracts/http.md) |
| `check_content` | application | use case, changed | Checks the icon |
| `[discovery]`, `[sitemap]`, `[robots]`, `site.icon`; `[discovery]` of a manifest | application | configuration, manifest | [configuration](contracts/configuration.md) |
| Host interface 0.3.15 | adapter-sandbox | host interface | [host-interface](contracts/host-interface.md) |
| Both SDKs, test files | sdk, sdk-test, AssemblyScript | public API, file format | [sdk](contracts/sdk.md) |
| `sitemap.xml` and its files, `robots.txt`, `favicon.ico`, `X-Robots-Tag` | adapter-http | HTTP | [http](contracts/http.md) |
| `address resolve`, `serve`, `validate`, `extension` | whisper | CLI | [whisper-cli](contracts/whisper-cli.md) |

## Dependency Register

None.

## Data Store Register

None new. The entry of the content index gets: *also the finished sitemap, written by the server, taken away by every rebuild*.

## Dispatch Register

None.

## New decisions, risks, and debt (arc42 09 and 11)

- **AD-153**: The sitemap is written when something changes, and stored finished in the content index. Requests only read it.
- **AD-154**: One environment is public, and every other answers with `X-Robots-Tag`, without a setting.
- **AD-155**: Extensions filter the sitemap through typed events in groups, and the host writes the files. A failed filter is left out as a whole.
- **AD-156**: Rules for all crawlers are repeated for each named one.
- **AD-157**: Plugins read published content through the same lookups as themes, for the moment of the request.
- **R-46**: *A site is kept out by mistake.* An owner serves the wrong environment, or forgets the setting, and the site disappears from search results. The server says at start which it is, and the guide tells how to see it.
- **R-47**: *A failed filter shows what it would have left out.* Search engines then find a page that its author wanted unlisted. It is published, and its `noindex` comes from the same plugin, which may have failed there too. The log says it, and quarantine is reported as today.
- **R-48**: *A plugin gives content away.* One that reads content and calls services can send all that is published elsewhere. The owner grants both, and nothing hidden is in it.
- **TD-68**: *One new post asks every filter about every entry again.* It keeps the result the same after a restart. If it is too slow for a large site, answers can be kept by item.

## Project Structure

### Documentation (this feature)

```text
specs/038-sitemaps-discovery/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, http, host-interface, library-api, sdk, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/  discovery.rs, discovery/ (new), configuration/{site,discovery}.rs,
│                address/{request,target}.rs, theme/lookup.rs,
│                extension/{capability,event,interface,manifest,phase,version}.rs
├── application/src/  discovery.rs, discovery/ (new), content/asking.rs (from themes/lookup.rs),
│                configuration/{discovery,schema,validate,redirects}.rs, content/{addresses,check}.rs,
│                extensions/{events,sandbox,sitemap}.rs, visibility/resolve.rs,
│                serving/{answer,ports,start}.rs, themes/{answer,built_in,check,facts}.rs, proposals/{apply,ports}.rs
├── adapter-http/src/       respond.rs, endpoint.rs, text.rs (new)
├── adapter-index/src/      sitemap.rs (new), layout.rs, store.rs
├── adapter-sandbox/src/    theme.rs, content.rs (new), sitemap.rs (new)
├── adapter-markup/src/     insertion.rs
├── adapter-config/, adapter-policy/, adapter-toolchain/
├── sdk/src/                site for plugins, sitemap; sdk-test/src/
├── testkit/src/{fakes,conformance}/
└── whisper/  default-theme/, pages/, starters/, src/{serve,sitemap (new)}.rs,
              tests/it/{sitemap,plugin_content,robots,kept_out,icon}*.rs (new), tests/benchmarks/
sdk/assemblyscript/
docs/  features.md (38), README.md, guide/{discovery (new),configuration,themes,extensions,usage}.md,
       changelog.md, schemas/, arc42/
```

**Structure Decision**: No new crate. All rules and both formats are in `domain`, as they need no parser. The thread is in `whisper`, beside the one that calls services.

## Spec Changes (approved on 2026-12-27, in the spec)

1. **A failed filter** (FR-027) is left out with all of its decisions, also those from before it failed, and is asked again only when something changes, not after a restart (R4).
2. **What can be added** (FR-027): only what visitors find and what is not the sitemap's own business, such as a page of the theme, a plugin's endpoint, or an archive of a date (R5).
3. **Rules of extensions** (FR-036) can shut a named crawler out of the whole site, but not all crawlers (R10).
4. **Rules for all crawlers** (FR-011) hold for named ones too, against the standard's habit, where a named crawler ignores them (R10).
5. **`favicon.ico`** (FR-025) is there only if the site is at the top of its host, as robots.txt is.
6. **Very long addresses** (FR-002): one of 2,048 characters or more is left out, as the protocol forbids it. The log says so.

## Complexity Tracking

| Departure | Why it is needed | Simpler alternative, and why not |
|-----------|------------------|----------------------------------|
| XVII.4: platform-specific code covered on its own platform | The starters' and the SDK's code runs inside WebAssembly, which `llvm-cov` cannot measure (TD-51, as in features 24 to 37) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |

## After Phase 1 Design

Checked again on 2026-12-26: every row is answered. VII and IX have no departure.

**Measured**, in a scratch project with the same engine: writing, reading, and checking stored files, and finding records beside them (R1). **Not yet measured**, and among the first tasks: lists of the content with a sitemap in the index; a filter that reads 10,000 items, against the minute of SC-011; what a lookup costs a page (SC-012); memory while writing in the real server.

If the lists turn out slower, the sitemap moves to a second index in a folder of its own below the first (R1). If a filter is too slow, the size of the groups changes. Neither changes a contract.
