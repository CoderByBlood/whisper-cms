# Implementation Plan: Media References and Media Providers

**Branch**: `037-media-references` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/037-media-references/spec.md`

## Summary

Content names a medium as a file in `media/`, as `library:photos/2026/soup.jpg`, or by an `https://` address. Every picture has a text or is said to be decorative. `site.toml` says which plugin a library is. The plugin declares how names become addresses; no code of it runs.

- **Rules**: pure, in `domain::media`: references, texts, forms of addresses, and which address and variants a medium has (research R1 to R3, R6).
- **Checks**: one listing of `media/`, no file opened, no network (R4). A missing text or medium makes content invalid; a library that cannot be used is a notice (R8).
- **Items**: `featured_image` as a table with a text, `gallery`, and `attachments` (R2).
- **Bodies**: the step that answers addresses also adds `srcset`, `width`, and `height` to pictures that have none of them (R9).
- **Local pictures**: width and height come from the first 64 KiB of the file in the commit, when the index is built (R5, measured).
- **Themes**: media with all that is known, and the filter `picture` for the whole `<img>` (R11). The default theme and the built-in pages show galleries and attachments (R12).
- **Tools**: `whisper library list`, tests of providers, and `extension new --media` (R14).

The host interface becomes 0.3.14, and the index schema 15.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`. AssemblyScript 0.28 for its starter.

**Primary Dependencies**: one new, `imagesize`, in `adapter-markup` (Dependency Register).

**Storage**: none new. The content index, which can be made again at any time, gets the facts of local media.

**Testing**: contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged, with the known deviation of features 24 to 36 (Complexity Tracking).

| What | How |
| ---- | --- |
| References, texts, sorts (FR-002 to FR-009, FR-013) | `domain`: every rule and edge case of the spec |
| Forms of addresses and hosts (FR-016, FR-017) | `domain`: every rule, properties, hostile names and values |
| Checks (FR-007 to FR-015, SC-002) | `application`: every code with its place and its help |
| Bodies (FR-006, FR-027, FR-030) | Suite `content_markup`; the CommonMark and GitHub suites, byte for byte |
| Beginnings of files, sizes of pictures (FR-025) | Suites `site_repository`, `content_files`, `picture_reader`; turned photos |
| Index (FR-011, FR-029) | Suite `index_store`; a changed provider makes the index anew; the same digest on each platform and for each way Git keeps a file |
| Providers taken away, refused, several (FR-018 to FR-022, SC-005) | `whisper`: 200 items; the server makes no connection |
| Themes, built-in pages, feeds (FR-011, FR-025, FR-026, SC-001) | `application`, `whisper`: each kind of page; the gate `accessibility` with a gallery and attachments |
| Hidden items (FR-028) | `whisper`: byte for byte against a site without them |
| SDKs and tools (FR-031, FR-032) | `whisper`: both starters with `--media`; `library list` |
| Bytes on a telephone (SC-006) | The accessibility tests' Chromium with the window of a telephone: which file it asks for |
| Random input (SC-007) | Release build: a million references and declarations; fewer in the normal run |
| Speed (SC-003, SC-004, SC-008) | Timing test `media_timing`; new benchmark `rendering/pictures`; the present ones with their present limits |
| Guide (FR-033) | `whisper`: the examples from the guide's text |
| People (SC-009) | By hand, [quickstart](quickstart.md) 8 and 9 |

**Target Platform**: server and authoring on macOS, Windows, and Linux. `domain`, `application`, and `adapter-config` still build for mobile.

**Project Type**: no new crate. Changed: `domain`, `application`, `adapter-markup`, `adapter-index`, `adapter-git`, `adapter-config`, `adapter-templates`, `adapter-policy`, `adapter-toolchain`, `sdk`, `testkit`, `whisper`, `xtask`, the npm SDK, and the starters.

**Performance Goals**: SC-003, SC-004, SC-006, SC-008; a large rebuild stays under 60 s.

**Constraints**: model-free request path; a server never calls a media service; no limit of a present test changes; CI keeps its jobs and stays at about 15 minutes; the memory of an idle server on macOS is close to its limit, so nothing about local media is kept in memory, and a site without a library keeps nothing new.

**Scale/Scope**: 10,000 posts, 50,000 local media, 32 libraries, 200 pictures in a gallery, 50 attachments.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | **UX**: pictures that everybody understands and that load quickly. **Safety**: addresses are made by the host, only for granted hosts, and the sanitizer still has the last word. **Performance**: no page waits for a service; sizes are read when content is indexed. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Generic ports, no `dyn`. The present benchmarks, `rendering/pictures`, and `media_timing`. |
| 3 | Crates added or changed, circle of each, edges inward | I | None new. Rules in `domain`, use cases and ports in `application`, reading in `adapter-markup`, `adapter-git`, and `adapter-config`, storage in `adapter-index`, the filter in `adapter-templates`, commands in `whisper`. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | `imagesize`. It has one owner, so the check of III.3 fails: Dependency Register and Complexity Tracking. |
| 6 | Data stores | IV | N/A: none new. The index has more in it and can still be made again from Git. |
| 7 | Extension write paths | V | N/A: a provider is a declaration and writes nothing. |
| 8 | No model on the request path | VI | Yes: no model is involved. |
| 9 | Trust boundaries and capabilities | IX | Yes. New capability `serve-media`, granted with hosts. Only signed, trusted packages provide media. Their declarations are read by strict rules and run no code. The host of an address cannot depend on what content says. Beginnings of pictures are untrusted input: read by safe code, bounded, and tested with random damage. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: references, texts, and libraries are in Git and checked against schemas. |
| 11 | Deterministic, no global mutable state | XI | Yes: commit, extensions, and moment give the HTML. How a clone is packed has no influence. |
| 12 | Administration local-first | XII | Yes: every command works without a network. |
| 13 | Tracing, typed errors, containment | XIII | Yes: typed problems with places; a library that fails costs only its media; a warning for each at start; a field of the span `whisper.content.render`. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: `domain::media` is pure and total. |
| 16 | Contracts and their tests | XVI | Below. One new port, `PictureReader`, with a fake and a suite. `ContentFiles`, `SiteRepository`, `ContentMarkup`, `ContentIndex`, and `IndexRebuild` are changed, with their fakes and suites. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes for native Rust. One known deviation covers the starters (Complexity Tracking). |
| 18 | Platforms | XVIII | As above. |
| 19 | Within core scope | Scope | Yes: references, checks, and the place for providers. The core stores nothing with a service, makes no variant, and converts nothing: digital asset management stays outside. |
| 20 | Quality targets | Targets | Request latency, startup time, large rebuild, accessibility, determinism, error transparency, extension API: tests above. |
| 21 | Merge gates | Gates | All present gates apply. New in `timing`: `media_timing`, `random_media_timing`; in `benchmarks`: `rendering/pictures`; in `accessibility`: pages with a gallery and attachments. Accessibility of admin clients stays not applicable. |
| 22 | arc42 | Docs | 03, 05, 06, 08, 09 (AD-032 corrected), 10, 11, 12. |

## Contracts

Details: [configuration](contracts/configuration.md), [host-interface](contracts/host-interface.md), [library-api](contracts/library-api.md), [sdk](contracts/sdk.md), [whisper-cli](contracts/whisper-cli.md).

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `media` | domain | public types and functions | References, texts, providers, addresses; pure |
| `Capability::ServeMedia`, `Manifest::media` | domain | public types | [data model](data-model.md) |
| `media::{site_library, list}` | application | use cases, new | Libraries of a site, and whether each can be used |
| `check_content` | application | use case, changed | Checks all references |
| `PictureReader` | application | port trait, new | Width and height from the first bytes |
| `SiteRepository`, `ContentFiles` | application | port traits, extended | `beginning` of a file |
| `ContentMarkup`, `Source` | application | port traits, extended | Pictures found, and what each gets |
| `ContentIndex`, `IndexRebuild` | application | port traits, extended | Facts of local media |
| `featured_image`, `gallery`, `attachments`, `library:` | application | content format | [configuration](contracts/configuration.md) |
| `[library.<name>]`, `media.variants`, grants with `media`, `[media]` | application | configuration, policy, manifest | [configuration](contracts/configuration.md) |
| Media in templates, filter `picture` | application, adapter-templates | host interface 0.3.14 | [host-interface](contracts/host-interface.md) |
| `whisper library list`, `extension new --media`, `library` in test files | whisper | CLI, file format | [whisper-cli](contracts/whisper-cli.md), [sdk](contracts/sdk.md) |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `imagesize` 0.15, only the features of the formats in R5 | adapter-markup | Width and height from the first bytes of a picture | MIT; no dependencies; no `unsafe`; no advisory; 70 million downloads; release of July 2026. One owner on crates.io; approved by the user on 2026-12-26 (III.3, III.4) |

## New decisions, risk, and debt (arc42 09 and 11)

- **AD-032**, corrected: files in `media/` are served by the core and need no provider. Storing with a service is done by its own tools. A provider needs no outbound network.
- **AD-149**: Content names media at a service by a name that the site chooses, `library:<name>/…`.
- **AD-150**: A media provider is data: how names become addresses. Visitors load from the service; the server never does.
- **AD-151**: A picture without a text makes content invalid, unless it is said to be decorative.
- **AD-152**: Sizes of local pictures are read from the beginning of the file in the commit and kept in the index.
- **R-45**: *A service loses or renames a medium.* Pages then have a broken picture with its text. No check without a network can find it; the guide says so.
- **TD-66**: *No signed addresses.* Services that want a signature in each address cannot be used, as a declaration cannot compute one.
- **TD-67**: *Browsers take the window's width for pictures in bodies*, so a large screen may load more than a narrow column needs, though never more than the largest variant or the original.

## Project Structure

### Documentation (this feature)

```text
specs/037-media-references/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, progress.md
├── checklists/requirements.md
├── contracts/  configuration, host-interface, library-api, sdk, whisper-cli
└── tasks.md    # later, by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/src/  media.rs, media/ (new), content/{image,link,value}.rs, component/form/check.rs,
│                configuration/{site,fingerprint}.rs, policy/grants.rs,
│                extension/{access,capability,manifest,project,version}.rs, template/filters.rs
├── application/src/  media.rs, media/ (new), markup.rs, repository/ports.rs,
│                content/{check,links,validate,fields,ports}.rs, configuration/, policy/,
│                index/{ports,codec,commit_content,rebuild,rendered,words}.rs,
│                themes/{facts,built_in}.rs, serving/start.rs, feeds/facts.rs, extensions/
├── adapter-markup/src/     finish.rs, markdown.rs, pictures.rs (new)
├── adapter-git/src/        tree.rs, beginning.rs (new)
├── adapter-index/, adapter-config/, adapter-policy/, adapter-templates/, adapter-toolchain/
├── sdk/, testkit/src/{fakes,conformance}/, xtask/
└── whisper/  default-theme/, pages/, starters/, src/library_list.rs (new), src/extension/,
              tests/it/media*.rs, tests/it/library*.rs (new), tests/benchmarks/rendering.rs
sdk/assemblyscript/
docs/  features.md (37), README.md, guide/{media (new),content,themes,extensions,usage}.md,
       changelog.md, schemas/, arc42/
```

**Structure Decision**: No new crate. All rules that need no parser are in `domain`. `imagesize` is in `adapter-markup`, which reads the foreign formats that authors use.

## Spec Changes (approved by the user on 2026-12-26)

1. **Values of a source** (FR-016, FR-021): what differs between sites, such as an account, is written with the source in `site.toml`, not in the plugin's settings. Two sources of one provider need two accounts, which settings of a plugin cannot say (R7).
2. **Quarantine** (FR-015, FR-020, user story 4): a provider goes on working when its plugin is in quarantine. Quarantine stops code that fails, and a provider has none that runs (R8).
3. **Unknown width** (FR-027): a picture at a service whose width the author did not write is offered in all variants, also those wider than it is (R9).
4. **Components** (FR-007): a form that shows a picture must give it a text, written in the form or from a value that cannot be left out. So plugins with a picture without `alt` in a form have to be corrected (R2).
5. **Unknown sort** (FR-013): the sort of a medium is told by the ending of its name. Without one it counts as a picture in a gallery or as featured image, and in a field the author says what it is by giving `alt`, `decorative`, or `name` (R3).

## Complexity Tracking

| Departure | Why it is needed | Simpler alternative, and why not |
|-----------|------------------|----------------------------------|
| III.3: `imagesize` has one owner | Width and height keep a page from jumping while it loads, for eight formats | `image` has many maintainers, but brings 20 crates, a version that `deny.toml` refuses, and no AVIF. Our own code would be about 400 lines that exist already (III.1). The crate is small, has no dependencies, and is behind a port, so it can be replaced |
| XVII.4: platform-specific code covered on its own platform | The starters' and the SDK's code runs inside WebAssembly, which `llvm-cov` cannot measure (TD-51, as in features 24 to 36) | Coverage inside WebAssembly needs nightly Rust and a runtime in the module |

## After Phase 1 Design

Checked again on 2026-12-26: every row is answered. VII and IX have no departure. The user approved the departure from III.3 on 2026-12-26.

**Tried**: `imagesize` with real and damaged pictures; `image` as the alternative; reading beginnings out of packs and loose files (R5). **Measured**: listing 50,000 files (R4), beginnings against whole files (R5). **Not yet measured**: whole pages, the check and the index of the site of SC-003, random references. These are among the first tasks.
