# Implementation Plan: Taxonomies

**Branch**: `012-taxonomies` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/012-taxonomies/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Add WordPress-style classification. `domain` gains the taxonomy model: the built-in `categories`
(hierarchical) and `tags` (flat), up to 32 taxonomies declared in `site.toml`, terms identified by
taxonomy and path, and a `TermSet` that resolves every item's references against the definitions
and reports every conflict. Terms are defined in `content/taxonomies/<taxonomy>.toml`; items list
them in a front-matter field named after the taxonomy; a configurable default category files posts
that list none. `whisper validate` and `whisper rebuild-index` report every problem at its place.
The index (schema version 3) stores each item's resolved terms, term records with counts, and an
archive table keyed by term, kind, and visibility, so a term's archive and a filter of several terms
are range scans from the moment asked, and hidden items are never in them. `ContentIndex` gains
`terms`, `term`, `term_items`, and `filtered_posts`; `Visitors` gains the visitor queries; and
`whisper taxonomy list` shows every taxonomy and term with total and visible counts.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe
Rust only (Principle XIV), functional style (Principle XV); tooling per
`docs/contributing/engineering-standards.md`

**Primary Dependencies**: no new ones. `toml_edit` through the existing `adapter-config` parser for
term files; `redb` in `adapter-index`; `jiff`, `clap`, `serde_json`, `tracing`, `thiserror`.

**Storage**: the content index (derived) gains term records, an archive table, and terms in each
item record; schema version 3 (research R5). No new store.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: `TermPath`, `Taxonomies`, and `TermSet::check` over every conflict, with property tests
  that the result does not depend on input order and that `holding` counts each item once.
- `application`: the site schema (declarations, default category), the file check of term fields,
  the term-file check, the defect catalogue of SC-001 with every problem's place and help; the codec
  with terms; `Visitors` archives and filters over the fake; `list_terms` refusals.
- `index_store` conformance suite extended with the four queries against a reference, on
  `FakeIndexStore` and `RedbIndex`, with a broken fake per rule (SC-004).
- The equivalence gate's snapshot extended with terms, archives, and pairwise filters (SC-005).
- `whisper taxonomy list`, `validate`, and `rebuild-index` end to end; the timing test extended for
  SC-002 and SC-003.

**Target Platform**: Both. Nothing platform-specific is added; the `mobile` guardrail builds the
changed crates for Android and iOS.

**Project Type**: `domain` (taxonomy model and rules), `application` (schemas, checks, index port
methods, codec, rebuild, `Visitors`, `list_terms`), `adapter-config` (term files through the
existing TOML reader), `adapter-index` (tables, queries), `testkit` (fake, conformance, samples),
binary `whisper` (`taxonomy list`, reports).

**Performance Goals**: SC-002: the first 20 posts of an archive, or of a filter of up to 3 terms,
on 10,000 posts with 500 terms, a third hidden, in < 10 ms. SC-003: rebuild at most 20 % slower.

**Constraints**: hidden items in no visitor answer (FR-010); answers a function of commit and moment
(FR-012); a site without taxonomies checks and fingerprints as before.

**Scale/Scope**: 10,000 items, 10,000 terms a taxonomy, 32 declared taxonomies, 100 references a
field, 8 terms a filter.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | UX: WordPress classification. Safety is kept: hidden items are absent from the archive table, so no archive, filter, or term lookup reveals them (FR-010), and invalid classification is refused before indexing. Performance: archives and filters are bounded range scans (SC-002). No higher priority is traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `Visitors` stays generic over `ContentIndex`; the new types are plain values. The timing test measures SC-002 and SC-003. |
| 3 | Crates added or changed, circle of each, edges inward | I | No new crate. Changed: `domain`, `application`, `adapter-config`, `adapter-index`, `testkit`, `whisper`. No new edges. The rules are in `domain`, files and problems in `application`, tables in the adapter. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. |
| 6 | Data stores | IV | No new store. The content index (derived) changes layout: schema version 3, applied by rebuilding (IV.6); term definitions are content in Git, never stored elsewhere. |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Yes: no model code. |
| 9 | Trust boundaries and capabilities | IX | Declarations and terms are read only from verified commits through the existing checks. Item and term records are decoded and checked, so a damaged record is refused, never trusted (R5). Extensions get no access. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: declarations in `site.toml` and terms in `content/taxonomies/` change only by commits, each with its schema; `site.toml` stays at schema 1 because every new setting is optional (R1). |
| 11 | Deterministic, no global mutable state | XI | Yes: `TermSet::check` is independent of input order (property test); queries depend on commit and moment only; the equivalence gate covers the new tables. |
| 12 | Administration local-first | XII | Yes: everything works offline. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.taxonomy.list` without paths or names (R8); typed `TermConflict`, `FilterError`, `ListError::OtherTaxonomies`, new `InvalidValue` variants. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: the model and `TermSet::check` are pure functions; the queries compose port calls. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. Four `ContentIndex` methods and `IndexRebuild::put_term`, added to `FakeIndexStore` and the `index_store` conformance suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: every rule has a defect file; queries are reached through the conformance suite and `Visitors` tests; damaged records through the codec tests. |
| 18 | Platforms and how each is built and tested | XVIII | macOS, Windows, and Linux in CI; mobile builds by the `mobile` guardrail. The Linux container gate and Windows clippy run before the push. |
| 19 | Within core scope | Scope | Yes: taxonomies are part of the WordPress content model, and routing, themes, feeds, menus, widgets, and migration depend on them. |
| 20 | Quality targets affected | Targets | Request latency (SC-002), rebuild time (SC-003), deterministic delivery and index equivalence (SC-005). |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** none new. **Extended:** index rebuild equivalence covers terms, archives, and filters. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (17), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (taxonomy model in `domain::content`, the `ContentIndex` additions); 06 (ingestion: terms resolved at rebuild, archives answered from a moment); 08 (new concept: Taxonomies, terms by path, default category); 09 (new AD-053 "Terms are identified by path and expanded to ancestors in the index"); 11 (TD-25: live updates (39) must re-expand the archive entries of items under a moved or removed term); 12 (glossary: taxonomy, term, term path, assignment, archive, default category). No C4 change; `cargo make check-diagrams` confirms. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `Taxonomy`, `Taxonomies`, `TaxonomySlug`, `TermPath`, `TermId`, `TermName`, `TermDescription`, `Term`, `Details.terms` | domain | types, constructors | data-model.md, contracts/library-api.md |
| `TermSet`, `TermConflict` | domain | rule | contracts/library-api.md |
| `SiteConfiguration::taxonomies`, new `InvalidValue` variants | domain | types | data-model.md |
| `SITE_SCHEMA`, `POST_SCHEMA`, `TERMS_SCHEMA`, new problem codes | application | schemas | data-model.md; docs tests |
| `validate_site`, `validate_content_file`, `check_content`, `CheckedContent::terms` (changed) | application | fns | contracts/library-api.md |
| `INDEX_SCHEMA_VERSION` = 3, `IndexedItem::terms`, `IndexedTerm`, `IndexBuild::taxonomies`, `IndexRebuild::put_term`, `ContentIndex::{terms, term, term_items, filtered_posts}`, `encode_term`, `decode_term`, `rebuild_index`, `snapshot` | application | port, fns, types | contracts/library-api.md; `index_store` suite |
| `Visitors::{term, archive, filtered, item_terms}`, `FilterError`, `list_terms`, `TermListing`, `ListError::OtherTaxonomies` | application | view, use case | contracts/library-api.md |
| `RedbIndex` (new tables and queries) | adapter-index | adapter | the port's contract |
| `FakeIndexStore`, `conformance::index_store`, `content::{sample_indexed_items, sample_indexed_terms, sample_taxonomies}` | testkit | fake, conformance, samples | contracts/library-api.md |
| `whisper taxonomy list`; `validate` and `rebuild-index` output | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

No new dependencies.

## Data Store Register

| Store | Classification | Engine and why | Owner | Rebuild or backup |
|-------|----------------|----------------|-------|-------------------|
| Content index (changed) | **Derived** | `redb`, as in feature 10; two new tables (research R5) | `adapter-index` | Schema version 3: an older index is reported stale and rebuilt by `whisper rebuild-index` (IV.6). Never backed up. |

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/012-taxonomies/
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
│   ├── src/content/taxonomy.rs (new: Taxonomy, Taxonomies, TaxonomySlug),
│   │   src/content/term.rs (new: TermPath, TermId, TermName, TermDescription, Term, Assignments),
│   │   src/content/terms.rs (new: TermSet, TermConflict), src/content/item.rs (Details.terms),
│   │   src/configuration/{site,invalid,fingerprint}.rs (taxonomies, variants)
│   └── tests/it/{taxonomy,term_set}.rs (new); configuration and content tests (extended)
├── application/
│   ├── src/configuration/{schema,validate}.rs (declarations), src/content/{schema,validate,check}.rs
│   │   (term fields, term files, conflicts), src/content/terms.rs (new: term-file check),
│   │   src/index/{ports,codec,rebuild,snapshot}.rs, src/visibility.rs,
│   │   src/visibility/terms.rs (new: list_terms)
│   └── tests/it/{taxonomy_config,term_files,term_check,taxonomy_list}.rs (new); index and
│       visibility tests (extended)
├── adapter-config/
│   └── tests/it (term files parse through the TOML reader; front-matter lists in both formats)
├── adapter-index/
│   ├── src/{tables,rebuild,reader}.rs
│   └── tests/it/conformance.rs, files.rs (version 2 index is stale)
├── testkit/
│   ├── src/fakes/index_store.rs, src/conformance/index_store.rs, src/content.rs
│   └── tests/it/index_conformance.rs (broken fakes)
└── whisper/
    ├── src/taxonomy_list.rs (new), src/{cli,main,validate,rebuild_index}.rs
    └── tests/it/taxonomy_list.rs (new); validate_content, rebuild_index, index_equivalence,
        index_timing (extended)
docs/
├── content.md, configuration.md, usage.md, observability.md, changelog.md, README.md
└── arc42/05, 06, 08, 09, 11, 12
```

**Structure Decision**: No new crate. The model and its rules are the content model's, so
`domain`; files, problems, and the visitor rules are `application`'s; the tables that make archives
fast are the adapter's (Principle I).

## Complexity Tracking

No deviations.

**Spec wording changed by this plan** (research R2): terms are defined by their full path, so a
parent is the start of the path and loops cannot be written. Acceptance scenario 1.3, FR-003, FR-005,
and the edge cases were reworded; the spec's approval is to be given again with the plan's.
