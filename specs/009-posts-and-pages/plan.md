# Implementation Plan: Posts and Pages

**Branch**: `009-posts-and-pages` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/009-posts-and-pages/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Define posts and pages in `domain::content` as types that cannot hold an invalid value, with the
rules about the whole site (slugs, authors, page hierarchy) in a pure `ContentSet`. A content file is
split in `application`, its TOML or YAML front matter becomes the same `Node` tree configuration
uses, and one schema check serves both formats, with the existing `Problem` type and reports. Two new
ports, `FrontMatter` and `ContentFiles`, are implemented in `adapter-config`; YAML is read with
`saphyr-parser`, limited to a strict part of YAML 1.2. `whisper validate` checks every file under
`content/` after the configuration and the policy.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**:
- `saphyr-parser` 0.4 in `adapter-config`, for YAML (research R1); brings in `arraydeque`.
- `unicode-normalization` 0.1 in `domain`, for slugs and paths (research R6); already in the tree.
- Existing: `toml`, `jiff`, `strsim`, `url`.

**Storage**: Git only: Markdown files under `content/`. No data store is added.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage merged across platforms.
- A defect catalogue: one file per rejection rule, in both formats (SC-002).
- Property tests: write then read gives an equal item; both formats give equal values; arbitrary
  bytes never crash the check (SC-004, SC-005).
- Conformance suites for both new ports, against the fakes and the real adapters.
- A timing test for SC-003, with ten times the bound in debug builds, as in features 05 to 08.

**Target Platform**: Both. `domain`, `application`, and `adapter-config` already build for every
mobile target.

**Project Type**: domain (content types and rules), application (ports, schemas, use cases), adapter
`adapter-config` (extended), testkit (fakes, conformance), binary `whisper`.

**Performance Goals**: SC-003: 10,000 files of 10 KB checked in under 5 s. Bodies are not kept while
checking, so memory depends on front matter only.

**Constraints**: files at most 16 MiB and front matter at most 64 KiB, refused before parsing; YAML
nesting at most 16 levels; links are never followed; body text never appears in a problem or a log.

**Scale/Scope**: 10,000 items.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: invalid content is rejected whole; input sizes, nesting, and paths are bounded; YAML expansion is refused. UX: every problem at once, with a place and a fix. Accepting YAML adds one parser of untrusted text; R1 and R2 contain it, so Safety is not traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Both ports are generic parameters. Timing test for SC-003. |
| 3 | Crates added or changed, circle of each, edges inward | I | No new crate. Changed: `domain`; `application` (→ domain); `adapter-config` (→ application, domain); `testkit` (→ application, domain); `whisper` (binary). No new edge. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | Dependency Register: `saphyr-parser` (with `arraydeque`, approved by the user on 2026-12-17) and `unicode-normalization` (already in the tree). |
| 6 | Data stores | IV | N/A: no store. |
| 7 | Extension write paths | V | None. Feature 58 will check change proposals with these rules. |
| 8 | No model on the request path | VI | Yes: no model code and no request path. |
| 9 | Trust boundaries and capabilities | IX | Content files are untrusted input: bounded before parsing, never executed, links never followed, and quoted text shortened and escaped. Extensions get no new access. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: X.3 (human-readable Markdown, TOML, YAML) and X.4 (schema-checked front matter). The content schema is version 1. |
| 11 | Deterministic, no global mutable state | XI | Yes: items and problems are a pure function of the files, the time zone, and the policy, in path order; the time zone database is bundled. |
| 12 | Administration local-first | XII | Yes: offline, and built for admin clients. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.content.check`, counter `whisper.content.items` (research R12); typed `SplitError`, `ReadError`, `Problem`. |
| 14 | New `unsafe` | XIV | None in workspace code. `arraydeque`, under the YAML parser, uses `unsafe`. |
| 15 | Pure logic, no panics, documented | XV | Yes: splitting, checking, and site rules are pure; a published post without a date cannot be built. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. New ports `FrontMatter` and `ContentFiles`, each with a fake and a conformance suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: every rule is reached through files the tests write. |
| 18 | Platforms and how each is built and tested | XVIII | macOS, Windows, and Linux in CI; mobile builds by the `mobile` guardrail. The Linux container gate and Windows clippy run before the push. |
| 19 | Within core scope | Scope | Yes: modeling structured content is the core's purpose. |
| 20 | Quality targets affected | Targets | Startup time (SC-003), determinism (SC-004). |
| 21 | Merge gates switched on / not applicable | Gates | **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **Switched on:** none. **N/A:** Miri (no `unsafe`). **Not yet applicable:** index rebuild equivalence (10), benchmarks (17), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`adapter-config` also reads content; the new ports); 06 (startup step 4: how a content file is checked); 08 (8.5 content files, formats, and limits); 09 (new AD-050 "Content is Markdown with TOML or strict YAML front matter, checked by one schema"); 11 (TD-22 `arraydeque` is unmaintained); 12 (glossary: content item, content identity, front matter, content set). No diagram changes; `cargo make check-diagrams` confirms. |

## Spec amendments

Proposed by research, approved by the user with the plan on 2026-12-17, and applied to spec.md:

- **FR-001** (research R9): "Files and folders whose name starts with `.` are ignored." Otherwise
  macOS's `.DS_Store` would make a valid site fail on one machine.
- **FR-006** (research R6): also, "Two files whose paths differ only in case or in Unicode composed
  form are rejected", because they cannot both exist on macOS and Windows.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `ContentKind`, `ContentPath`, `ContentId`, `ContentTitle`, `Slug`, `ContentStatus`, `Excerpt`, `FeaturedImage`, `WrittenDate`, `ContentDate`, `Dates`, `Details`, `Post`, `Page`, `ContentItem`; `InvalidValue` additions | domain | public types | data-model.md |
| `ContentSet`, `ContentConflict` | domain | public types | data-model.md, research R7 |
| `FrontMatter`, `ContentFiles` | application | port traits | contracts/library-api.md; conformance suites in `testkit` |
| `split`, `validate_content_file`, `write_content_file`, `check_content`; `ContentFile`, `CheckedContent`, `ContentEntry`, `FrontMatterFormat`, `SplitError` | application | public fns and types | contracts/library-api.md |
| `POST_SCHEMA`, `PAGE_SCHEMA`, `CONTENT_SCHEMA_VERSION`, `CONTENT_ITEMS`; `Value::Nothing`, `FieldKind::DateTime`, `ProblemCode` additions | application | public data | data-model.md |
| `DocumentFrontMatter`, `ContentDirectory` | adapter-config | adapters | contracts/library-api.md |
| `FakeFrontMatter`, `FakeContentFiles`, `conformance::{front_matter, content_files}` | testkit | fakes / conformance | port behavior |
| `whisper validate` | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `saphyr-parser` 0.4 | adapter-config | Parse YAML into events with positions | Two maintainers, released November 2026, `MIT OR Apache-2.0`, no advisories, no `unsafe` of its own. Alternatives in research R1. |
| `arraydeque` 0.5 (transitive) | saphyr-parser | The parser's look-ahead buffer | **Approved by the user on 2026-12-17 (III.4)**: single-purpose, last released February 2023, contains `unsafe`. `MIT/Apache-2.0`, no advisories, widely used. Recorded as TD-22; `audit` and `deny` fail if it is ever flagged. |
| `unicode-normalization` 0.1 | domain | Composed form of slugs and paths | Maintained by the unicode-rs organization, `(MIT OR Apache-2.0) AND Unicode-3.0`, no advisories; already in the tree through `gix`. |

No `deny.toml` change is expected.

## Data Store Register

None: no data store is added (Constitution Check row 6).

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/009-posts-and-pages/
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
├── domain/
│   ├── src/content.rs; src/content/{id,slug,text,image,date,item,set}.rs
│   ├── src/configuration/invalid.rs (changed)
│   └── tests/content_values.rs, content_dates.rs, content_set.rs, content_properties.rs
├── application/
│   ├── src/content.rs; src/content/{ports,split,schema,validate,check,write}.rs
│   ├── src/configuration/walk.rs (moved from validate.rs); {document,schema,problem}.rs (changed)
│   ├── src/telemetry/catalogue.rs (CONTENT_ITEMS)
│   └── tests/content_split.rs, content_validate.rs, content_check.rs, content_telemetry.rs,
│         content_docs.rs
├── adapter-config/
│   ├── src/yaml.rs, content.rs, front_matter.rs; parse.rs, render.rs (changed)
│   └── tests/yaml.rs, content.rs, content_items.rs, content_defects.rs,
│         front_matter_properties.rs
├── testkit/
│   ├── src/fakes/{front_matter,content_files}.rs, src/conformance/{front_matter,content_files}.rs
│   └── tests/content_conformance.rs
└── whisper/
    ├── src/validate.rs (changed)
    └── tests/validate_content.rs, content_timing.rs
docs/
├── content.md (new: fields, formats, examples), usage.md, observability.md, changelog.md,
│   engineering-standards.md (dependency note), README.md
└── arc42/05, 06, 08, 09, 11, 12
Cargo.toml (saphyr-parser, unicode-normalization)
```

**Structure Decision**: No new crate. `adapter-config` becomes the adapter for human-readable
documents on disk, because adapters may not share code and a separate one would copy its TOML reading
(research R3). Every rule about what is valid lives in `domain` and `application`.

## Complexity Tracking

No deviations.
