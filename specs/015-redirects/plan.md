# Implementation Plan: Redirects

**Branch**: `015-redirects` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/015-redirects/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Send visitors from old addresses to present ones. `site.toml` gains `[[redirects]]` for those the
owner declares (research R1), checked for loops, duplicates, and hidden content (R6). Automatic
ones are worked out from Git at each rebuild: each commit on the branch is compared with the one
before it, and every address that visitors could see and that a commit changed is recorded with the
item, term archive, or listing it named (R2, R3). Items are followed by path, and through renames
when the body is unchanged (R4). Both kinds go into a new `redirects` table of the index (R7).
`Visitors::resolve` answers visible content first, then declared redirects, then automatic ones,
always with the final address (R5). `whisper redirect list` shows them all (R9).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe
Rust only (Principle XIV), functional style (Principle XV); tooling per
`docs/contributing/engineering-standards.md`

**Primary Dependencies**: no new ones. `gix` reads the history, `sha2` (already in `domain`)
compares bodies, `redb` stores the table.

**Storage**: the content index (derived) gains a `redirects` table; schema version 7 (R7). No new
store.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: every refusal of `Declared::new` and `Redirects::new`; a property test that loops are
  found exactly (R6); `destination` and `covering`.
- `application`: the schema; `former_addresses` case by case (each scenario and edge case of US1)
  and, over generated histories, against a reference that recomputes every commit (SC-004);
  `resolve` in every order of R5; `list_redirects`; a catalogue of mistakes (SC-005).
- Conformance: the repository suite (three reads) on `FakeRepository` and `GixRepository`; the
  `index_store` suite (redirects) on `FakeIndexStore` and `RedbIndex`; a broken fake per rule.
- `whisper`: the CLI contract end to end, JSON checked against both schemas; the equivalence gate's
  snapshot with redirects; timing tests for SC-002 and SC-003 (R10).

**Target Platform**: Both. Nothing platform-specific is added; the `mobile` guardrail builds the
changed crates for Android and iOS.

**Project Type**: `domain` (redirect rules), `application` (schema, checks, history, ports,
resolution), `adapter-git` (three reads), `adapter-index` (table), `adapter-config` (file limit,
starter file), `testkit`, binary `whisper`.

**Performance Goals**: SC-002: any resolution under 10 ms with 20,000 redirects. SC-003: a rebuild
of 10,000 items with 1,000 commits under 60 s.

**Constraints**: redirects are a function of commit and moment only (FR-005); no repository read
while resolving (FR-014); nothing hidden is revealed (FR-004, FR-009).

**Scale/Scope**: 10,000 declared redirects, 32 segments in a source, 10 redirects in a chain, a
`site.toml` of 4 MiB.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | UX: links keep working without anyone acting. Safety is kept: only addresses visitors could see redirect, only while they see the target now, and only where the signed configuration says. Performance is kept: resolving stays a few lookups (SC-002), and the rebuild stays within its target (SC-003). No higher priority is traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | Everything is generic over the ports; redirects are plain values. The timing tests measure SC-002 and SC-003. |
| 3 | Crates added or changed, circle of each, edges inward | I | No new crate. Changed: `domain`, `application`, `adapter-git`, `adapter-index`, `adapter-config`, `testkit`, `whisper`. No new edges. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. Rename detection is exact equality (R4), so `gix`'s similarity detection is not needed. |
| 6 | Data stores | IV | No new store. The content index (derived) changes layout: schema version 7, applied by rebuilding (IV.6). Automatic redirects are regenerated from Git at each rebuild (IV.3). |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Yes: resolution reads only the index; no model code. |
| 9 | Trust boundaries and capabilities | IX | Requests are untrusted: parsed as in feature 14 before any lookup. What a `below` redirect appends comes from the decoded request, re-encoded after a fixed `https://` host and path, so a request cannot choose the host. Redirects come only from verified commits. Extensions get no access. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: declared redirects are in `site.toml` with its schema, which stays at version 1 because every new setting is optional. Nothing is committed by the server. |
| 11 | Deterministic, no global mutable state | XI | Yes: redirects depend on the commit and its history, not on the instance (R2); the equivalence gate covers them. |
| 12 | Administration local-first | XII | Yes: everything works offline. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.redirects.derive`; new outcomes of `whisper.address.resolve`; never an address or commit (R11). Typed `RedirectError` and `ProblemCode` variants. Invalid content in an old commit is passed over, never fatal. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: redirect rules are pure functions in `domain`; the history walk is a fold over commits. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. No new port; the methods added to `SiteRepository`, `IndexRebuild`, and `ContentIndex` are in their fakes and conformance suites. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: each refusal, each reason to leave an address, and each step of R5 has a fixed case besides the generated ones. |
| 18 | Platforms and how each is built and tested | XVIII | macOS, Windows, and Linux in CI; mobile builds by the `mobile` guardrail. |
| 19 | Within core scope | Scope | Yes: redirects are part of what an address names, which the core resolves for every theme. |
| 20 | Quality targets affected | Targets | Request latency (SC-002), large rebuild (SC-003), index rebuild equivalence, deterministic delivery. |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** none new. **Extended:** index rebuild equivalence covers redirects. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, timing tests on Linux, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (17), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`domain::redirect`; the ports' new methods); 06 (deriving redirects at rebuild; the order of resolution); 08 (Permalinks and addresses); 09 (AD-058 "Automatic redirects are derived from Git history at each rebuild", AD-059 "Content wins over declared redirects, which win over automatic ones"); 10 (old links scenario); 11 (TD-29: live updates, feature 39, must add a new commit's former addresses without walking the whole line); 12 (glossary). No C4 change; `cargo make check-diagrams` confirms. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `Destination`, `Declared`, `Redirects`, `Holder`, `StoredRedirect`, `RedirectReason`, `RedirectError`; `Resolution::Redirect`; `BlobId`, `LineCommit`, `FileChange` | domain | types, pure fns | data-model.md, contracts/library-api.md |
| `SiteConfiguration::{redirects, with_redirects}` | domain | type | data-model.md |
| `REDIRECT_SCHEMA`, `SITE_SCHEMA`, four `ProblemCode`s, `SiteRules.redirects`, `check_content` | application | schema, fn | contracts/whisper-cli.md |
| `SiteRepository::{line, changed_files, read_blob}` | application | port trait | contracts/library-api.md; repository suite |
| `IndexRebuild::put_redirect`, `ContentIndex::{redirect, redirects}`, `INDEX_SCHEMA_VERSION` = 7 | application | port traits | contracts/library-api.md; `index_store` suite |
| `former_addresses`, `rebuild_index`, `Visitors::resolve`, `list_redirects` | application | use cases | contracts/library-api.md |
| `whisper redirect list`; `address resolve`, `rebuild-index`, `validate` | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

No new dependencies.

## Data Store Register

| Store | Classification | Engine and why | Owner | Rebuild or backup |
|-------|----------------|----------------|-------|-------------------|
| Content index (changed) | **Derived** | `redb`, as in feature 10; `redirects` table added (R7) | `adapter-index` | Schema version 7: an older index is reported stale and rebuilt by `whisper rebuild-index`. Never backed up. |

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/015-redirects/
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
│   ├── src/redirect.rs and src/redirect/{declared,chains,stored}.rs (new),
│   │   src/address/target.rs, src/repository*, src/configuration/{site,fingerprint,invalid}.rs
│   └── tests/it/{redirects,redirect_chains}.rs (new); configuration tests
├── application/
│   ├── src/configuration/{schema,validate}.rs and redirects.rs (new), src/content/addresses.rs,
│   │   src/repository/ports.rs, src/index/{ports,codec,rebuild,snapshot}.rs and history.rs (new),
│   │   src/visibility/{resolve,list}.rs and redirects.rs (new)
│   └── tests/it/{redirect_config,redirect_check,former_addresses,redirect_resolve,
│       redirect_report}.rs (new); index and visibility tests (extended)
├── adapter-config/src/{files,render}.rs (limit of site.toml, starter file)
├── adapter-git/src/{history,tree,lib}.rs (line, changed_files, read_blob)
├── adapter-index/src/{tables,rebuild,reader}.rs (redirects)
├── testkit/src/fakes/{repository,index_store}.rs, src/conformance/{repository,index_store}.rs,
│   src/resolution.rs (the reference)
└── whisper/
    ├── src/redirect_list.rs (new), src/{cli,main,address_resolve,rebuild_index,validate}.rs
    └── tests/it/redirect_list.rs (new); address_resolve, rebuild_index, validate,
        index_equivalence, index_timing (extended)
docs/
├── configuration.md, content.md, usage.md, observability.md, changelog.md
├── schemas/redirect-list.schema.json (new), schemas/address-resolution.schema.json
└── arc42/05, 06, 08, 09, 10, 11, 12
```

**Structure Decision**: No new crate. What a redirect is and whether a set of them loops are rules
of the site, so `domain`; following history and resolving are use cases, so `application`; reading
Git and storing the table are the adapters' (Principle I).

## Complexity Tracking

No deviations.

**Spec wording changed by this plan**: a redirect of everything below an address covers the address
itself (FR-006); a chain of more than 10 declared redirects is refused, as a loop is (FR-010); when
several items had an address, it leads to the last of them that visitors see (FR-009a); a file
deleted and later added again at the same path is the same item (FR-003); numbered pages written
with a former page base redirect too (FR-002). The spec is updated with these; its approval is to
be given again with the plan's.
