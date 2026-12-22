# Implementation Plan: Content Rendering Pipeline

**Branch**: `016-content-rendering` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/016-content-rendering/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Turn an item's Markdown into safe HTML in three steps (research R4): `comrak` converts it (R1); one
pass checks limits, resolves links, and gives headings anchors (R3, R6, R7); and `ammonia`, last and
alone, removes everything the site does not permit (R2). `site.toml` gains `[html]` to permit more
(R8). Checking a site reports broken links and HTML that is not permitted, with the same rules (R5).
Rendering happens when asked for, from the body and addresses the index already holds (R9).
`whisper content render` prints an item. The three crates live in a new crate, `adapter-markup`,
behind a port (R10).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe
Rust only (Principle XIV), functional style (Principle XV); tooling per
`docs/contributing/engineering-standards.md`

**Primary Dependencies**: new: `comrak` 1.4, `ammonia` 4.2, `html5ever` 0.40, in `adapter-markup`
only. See the Dependency Register.

**Storage**: none new; the content index is read as it is (schema version 7).

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: every refusal of the names, `PermittedHtml`, `LinkTarget`, and anchors; properties.
- `application`: the `[html]` schema; a catalogue of mistakes (SC-007); `render_content` and links
  against a reference (SC-003).
- Conformance: a new `ContentMarkup` suite, on the fake and on `adapter-markup`, with a broken fake
  for each rule.
- `adapter-markup`: the CommonMark and GFM examples (SC-001), the attack catalogue and generated
  bodies and settings (SC-002), and agreement of report and removal (R5).
- `whisper`: the CLI contract end to end, JSON checked against its schema; timing tests for SC-004 to
  SC-006 (R11).

**Target Platform**: Both. Nothing platform-specific; the `mobile` guardrail builds the new crate for
Android and iOS.

**Project Type**: `domain` (rules), `application` (port, checks, use case), `adapter-markup` (new),
`adapter-config` (starter file), `testkit`, binary `whisper`.

**Performance Goals**: SC-004: 10 KB with 20 links in under 5 ms. SC-005: at most 3 times the time
for twice the size. SC-006: a full rebuild of 10,000 items under 60 s.

**Constraints**: the result depends on commit, item, and moment only (FR-013); no repository read
while rendering (FR-014); nothing after the sanitizer changes the HTML (FR-016).

**Scale/Scope**: bodies up to 16 MiB; the limits of research R3; 100 elements and 100 attributes each
added by a site.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: content is treated as hostile, and what runs script can never be permitted (R8). A site that permits more does so in its signed configuration, above that floor. Performance is bounded by limits (R3). No higher priority is traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | One port, dispatched statically. The timing tests measure SC-004 to SC-006. |
| 3 | Crates added or changed, circle of each, edges inward | I | New: `adapter-markup` (adapter) → `application`, `domain`. Changed: `domain`, `application`, `adapter-config`, `testkit`, `whisper`, `xtask` (banned list). |
| 4 | New `dyn` uses | II | None in workspace code. `ammonia` and `comrak` use it inside. |
| 5 | New dependencies | III | Three, in the Dependency Register, with approvals needed: `comrak` and `ammonia` each have one principal maintainer, and `entities` and `maplit` below them have had no release in 24 months. One licence exception: `finl_unicode`. |
| 6 | Data stores | IV | No new store and no change of layout. Nothing rendered is stored; keeping and reusing it is feature 18's (research R9). |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Yes: only the index is read; no model code. |
| 9 | Trust boundaries and capabilities | IX | Bodies are untrusted even when signed. The sanitizer is the boundary: it is last, and it works on HTML whatever made it (FR-016). Extensions get no access. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: `[html]` is in `site.toml` with its schema, version 1, as every setting is optional. Content with problems is refused before it is indexed. |
| 11 | Deterministic, no global mutable state | XI | Yes: rendering is a pure function of the body, the settings, and the index at a moment. Limits count bytes, not time. |
| 12 | Administration local-first | XII | Yes: everything works offline. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.content.render` (R12). Typed `RenderError`, `LinkError`, `Excess`. A body over a limit fails alone. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: rules are pure in `domain`; the pass over tags is a fold. Conditions on which `ammonia` would panic (overlapping lists) are ruled out by `PermittedHtml`. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. The new port has a fake and a conformance suite in `testkit`. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: each refusal, limit, and kind of link has a fixed case besides the generated ones. |
| 18 | Platforms and how each is built and tested | XVIII | macOS, Windows, and Linux in CI; `adapter-markup` joins `admin-client-crates`. It builds for Android and iOS (tried). |
| 19 | Within core scope | Scope | Yes: every theme, feed, and preview needs the same safe HTML. Other formats are left to extensions. |
| 20 | Quality targets affected | Targets | Request latency (SC-004), large rebuild (SC-006), deterministic delivery. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** none new. **Extended:** the dependency graph bans the markup crates from the core. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, timing tests on Linux, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (17), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`adapter-markup`, the port, `domain::html`); 06 (rendering an item); 08 (Content rendering and safety); 09 (AD-060 "Content is sanitized last, whatever its format", AD-061 "Links between items are written as files and resolved when rendered", AD-062 "Sites may permit more HTML above a fixed floor"); 10 (hostile content scenario); 11 (TD-30: maintenance of the markup crates; TD-31: the limits that stand in for upstream fixes); 12 (glossary). The C4 component view gains the adapter: regenerate diagrams. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `ElementName`, `AttributeName`, `PermittedHtml`, `AddressUse`, `Anchor`, `OutlineEntry`, `RenderedContent`; `LinkTarget`, `LinkError`; `Reserved::Media` | domain | types, pure fns | data-model.md, contracts/library-api.md |
| `SiteConfiguration::{html, with_html}` | domain | type | data-model.md |
| `ContentMarkup`, `MarkupReport`, `LinkAnswer`, `Excess` | application | port trait | contracts/library-api.md; new conformance suite |
| `[html]` schema, four `ProblemCode`s, `SiteRules.html`, `Formats`, `check_content`, `rebuild_index` | application | schema, fns | contracts/whisper-cli.md |
| `render_content`, `Visitors::render` | application | use cases | contracts/library-api.md |
| `Markdown` | adapter-markup | type implementing `ContentMarkup` | the conformance suite |
| `whisper content render`; `validate`, `rebuild-index` | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Version | Used by | Why this one | Maintenance and licence |
|-------|---------|---------|--------------|-------------------------|
| `comrak` | 1.4, no default features | `adapter-markup` | Full CommonMark and every GitHub extension, with positions (R1) | Released December 2026; one principal maintainer; used by GitLab: **needs approval**. BSD-2-Clause. Below it: `entities`, build time only, last released April 2023: **needs approval**; `caseless`, last released 30 December 2024, passes 24 months within days: **needs approval**; `finl_unicode`, `Unicode-DFS-2016` data: one-crate licence exception. |
| `ammonia` | 4.2 | `adapter-markup` | The standard HTML sanitizer for Rust, on a browser's parser (R2) | Released December 2026; one principal maintainer, in an organisation: **needs approval**. MIT or Apache-2.0. Below it: `maplit`, last released 2019, a few macros: **needs approval**. |
| `html5ever` | 0.40, the one `ammonia` uses | `adapter-markup` | Reads tags exactly as the sanitizer does (R3, R4) | Servo, many maintainers. MIT or Apache-2.0. |

Twenty crates join the lock file. `cargo deny` finds no banned duplicate and
no advisory among them, only the licence of `finl_unicode`. `typed-arena`, `precomputed-hash`, and
`new_debug_unreachable`, also old, are already in the lock file through `cedar-policy`.

Test data: the CommonMark and GFM examples, CC-BY-SA 4.0, used in tests only and not shipped.

## Data Store Register

No data store is added or changed.

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/016-content-rendering/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── library-api.md
│   └── whisper-cli.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── adapter-markup/ (new)
│   ├── src/lib.rs, src/{markdown,tags,finish,limits,sanitize}.rs
│   └── tests/it/{conformance,examples,attacks,agreement}.rs, tests/data/ (the examples),
│       tests/it/complexity_timing.rs
├── domain/
│   ├── src/html.rs and src/html/{names,permitted,anchor}.rs (new), src/content/link.rs (new),
│   │   src/address/*, src/configuration/{site,fingerprint,invalid}.rs
│   └── tests/it/{html,links,anchors}.rs (new)
├── application/
│   ├── src/markup.rs (new: the port), src/configuration/{schema,validate,problem}.rs and html.rs
│   │   (new), src/content/{check,addresses}.rs and links.rs (new), src/index/rebuild.rs,
│   │   src/visibility/render.rs (new)
│   └── tests/it/{html_config,link_check,content_render}.rs (new)
├── adapter-config/src/render.rs (starter file)
├── testkit/src/fakes/markup.rs, src/conformance/markup.rs (new), src/resolution.rs (links)
├── xtask/banned-core-crates.toml (`markup` category)
└── whisper/
    ├── src/content_render.rs (new), src/{cli,main,validate,rebuild_index}.rs
    └── tests/it/content_render.rs (new); validate_content, index_timing (extended)
docs/
├── configuration.md, content.md, usage.md, observability.md, engineering-standards.md, changelog.md
├── schemas/content-render.schema.json (new)
└── arc42/05, 06, 08, 09, 10, 11, 12
deny.toml, Cargo.toml
```

**Structure Decision**: One new crate. What is permitted, where a link leads, and how an anchor is
made are rules of the site, so `domain`; checking and rendering an item are use cases, so
`application`; parsing Markdown and HTML with third-party crates is an adapter's (Principle I).

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| Principle III.3: `comrak` and `ammonia` each have one principal maintainer; `entities` and `maplit` have had no release in 24 months, and `caseless` soon will not have | No Rust crate offers GitHub's Markdown, or a maintained sanitizer on a browser's parser, with several maintainers | Writing either ourselves is riskier, most of all the sanitizer. Both are behind a port and can be replaced; `cargo deny` and `cargo audit` watch them (TD-30) |

**Spec wording changed by this plan**, to be approved with it:

1. FR-009: an address on the site is written in full, base path included, as redirects are.
2. SC-003: "no result holds the address of a hidden item" applies to links written as files; an
   address the author typed is kept as typed.
3. Edge case: a link that differs from the file's name only in capitals is reported with the right
   name instead of being accepted.
4. FR-015: a body is refused not only for nesting but for any of the four limits of research R3.
5. FR-003a: the refused list also names unknown and custom elements and tracking by `ping`; a
   permitted `style` keeps only text, colour, and size properties.
