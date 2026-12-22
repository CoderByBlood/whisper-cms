# Implementation Plan: Custom Content Types and Fields

**Branch**: `013-custom-content-types` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/013-custom-content-types/spec.md`

**Note**: This plan follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Add WordPress-style custom post types and meta fields. `site.toml` gains `[types.<slug>]`
(name, `hierarchical`) and `[fields.<kind>.<name>]` (type, list, required, default, rules,
queryable) for posts, pages, and declared types (research R1). `domain` gains `TypeSlug`,
`ContentTypes`, `ContentType`, `FieldDeclaration`, `FieldValue`, and `Fields`; `ContentKind`
becomes `Post | Page | Custom(TypeSlug)` and stays `Copy` (R2); `Post` and `Page` become the dated
and hierarchical shapes, carrying their kind, so every rule of posts and pages applies to custom
items unchanged (R4). Items keep custom fields under a `fields` table in front matter
(clarification 1). `whisper validate` and `rebuild-index` check every kind's folder and every field.
The index (schema version 4) keys everything by kind name, so the post- and page-only port methods
become kind-generic (R9), and a `field_values` table answers filters and sorts on queryable fields
with one range scan (R8); `Visitors::query` checks queries against the declarations first (R10).
`whisper content list` gains `--type`, and `whisper type list` prints kinds and field schemas, in
JSON against a published schema (R13).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe
Rust only (Principle XIV), functional style (Principle XV); tooling per
`docs/contributing/engineering-standards.md`

**Primary Dependencies**: no new ones. `toml_edit` and the YAML reader through `adapter-config`;
`redb` in `adapter-index`; `jiff`, `clap`, `serde_json`, `tracing`, `thiserror`.

**Storage**: the content index (derived) is re-keyed by kind name and gains `field_values` and
`kind_order` tables and fields in each item record; schema version 4 (R8, R11). No new store.

**Testing**:
- Contract tests in each crate's `tests/` and doctests; 100 % coverage on each platform and merged.
- `domain`: `TypeSlug`, `ContentTypes`, `FieldDeclaration::new` over every inconsistent
  declaration, `check` over every type and rule, with property tests that every accepted default
  passes `check` and that the value order is total; `ContentSet` references and per-kind slugs and
  hierarchies.
- `application`: the site schema (types, fields, reserved names), the file check of custom items
  and fields in TOML and YAML, the defect catalogue of SC-001 with every problem's place and help;
  the codec with kinds and fields; `Visitors::query` refusals and answers over the fake;
  `list_types` and `list_content --type`.
- `index_store` conformance suite: every existing query for custom kinds of both shapes, and
  `query` against a reference over generated items, on `FakeIndexStore` and `RedbIndex`, with a
  broken fake per rule (SC-004).
- The equivalence gate's snapshot gains custom kinds, fields, and queries (FR-008).
- `whisper type list`, `content list --type`, `validate`, and `rebuild-index` end to end, the JSON
  checked against `docs/schemas/content-types.schema.json` (SC-005); the timing test extended for
  SC-002 and SC-003.

**Target Platform**: Both. Nothing platform-specific is added; the `mobile` guardrail builds the
changed crates for Android and iOS.

**Project Type**: `domain` (types, fields, rules), `application` (schemas, checks, port, codec,
rebuild, `Visitors`, `list_types`), `adapter-config` (front-matter rendering of `fields`),
`adapter-index` (re-keyed tables, queries), `testkit` (fake, conformance, samples), binary
`whisper` (`type list`, `content list --type`, reports).

**Performance Goals**: SC-002: on 10,000 items in posts and three custom types with 10 fields
each, the first 20 visible items of a kind, one item with its fields, a filter of up to 3
conditions, or a sort, in < 10 ms. SC-003: with 4 queryable fields a kind, rebuild at most 25 %
slower than without fields.

**Constraints**: hidden items in no visitor answer (FR-010); answers a function of commit and moment
(FR-008); a site without `[types]` and `[fields]` checks, fingerprints, and answers as before.

**Scale/Scope**: 32 types, 64 fields a kind, 8 queryable, 8 conditions a query, 100 choice values,
1,000 list entries, 10,000 characters a text value.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | UX: WordPress custom post types and fields. Safety is kept: custom items follow the same visibility rules by construction (R4), hidden items have no rows in any table a visitor query reads (FR-010), and invalid values are refused before indexing. Performance: every visitor query is one bounded range scan (R8, SC-002). No higher priority is traded. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `ContentKind` stays `Copy` with an inline slug (R2); `Visitors` stays generic over `ContentIndex`; new types are plain values. The timing test measures SC-002 and SC-003. |
| 3 | Crates added or changed, circle of each, edges inward | I | No new crate. Changed: `domain`, `application`, `adapter-config`, `adapter-index`, `testkit`, `whisper`. No new edges. Rules in `domain`, files, problems, and query checks in `application`, tables in the adapter. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | None. JSON output is checked against its schema's required keys and types with `serde_json` (R13). |
| 6 | Data stores | IV | No new store. The content index (derived) changes layout: schema version 4, applied by rebuilding (IV.6). Declarations are configuration and items content, both only in Git. |
| 7 | Extension write paths | V | None. |
| 8 | No model on the request path | VI | Yes: no model code. |
| 9 | Trust boundaries and capabilities | IX | Declarations and items are read only from verified commits through the existing checks. Records are decoded through the `domain` constructors and each field checked against the build's declarations, so a damaged record is refused (R11). Queries are checked before they reach the index (R10). Policy questions for custom items use their shape's kind (R12). Extensions get no access. |
| 10 | Content/configuration only through Git; schemas validated | X | Yes: `[types]` and `[fields]` in `site.toml`, items in `content/<type>/`, each with its schema; `site.toml` stays at schema 1 because every new setting is optional (R1). |
| 11 | Deterministic, no global mutable state | XI | Yes: queries depend on commit and moment only; value order is total (property test); the equivalence gate covers the new tables. |
| 12 | Administration local-first | XII | Yes: everything works offline. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.type.list` without slugs, names, or values (R14); typed `FieldProblem`, `QueryError`, `ListError::OtherConfiguration`, new `InvalidValue` variants. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes: declarations, checks, value order, and query checks are pure functions; the queries compose port calls. |
| 16 | Contracts and their tests | XVI | contracts/library-api.md, contracts/whisper-cli.md. `ContentIndex` methods made kind-generic and `query` added, in `FakeIndexStore` and the `index_store` conformance suite. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: every rule has a defect file or a declaration case; queries are reached through the conformance suite and `Visitors` tests with fixed cases besides generated ones; damaged records through the codec tests. |
| 18 | Platforms and how each is built and tested | XVIII | macOS, Windows, and Linux in CI; mobile builds by the `mobile` guardrail. The Linux container gate and Windows clippy run before the push. |
| 19 | Within core scope | Scope | Yes: custom post types and meta fields are part of the WordPress content model; the editor, routing, import, and search depend on them. |
| 20 | Quality targets affected | Targets | Request latency (SC-002), rebuild time (SC-003), deterministic delivery and index equivalence (FR-008). |
| 21 | Merge gates switched on / not applicable | Gates | **Switched on:** none new. **Extended:** index rebuild equivalence covers custom kinds, fields, and queries. **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (17), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (content types and fields in `domain::content`; the kind-generic `ContentIndex`); 06 (ingestion of every kind's folder; queries from a moment); 08 (new concept: Content types and custom fields); 09 (new AD-054 "Content kinds are named by slug and custom items share the post and page shapes", AD-055 "Queryable fields are indexed by value in the kind's order"); 11 (TD-26: `Post`/`Page` names now mean shapes; TD-27: per-type permissions wait for the admin client); 12 (glossary: content type, kind, shape, custom field, queryable field, field query). No C4 change; `cargo make check-diagrams` confirms. |

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `TypeSlug`, `ContentKind` (changed), `ContentTypes`, `ContentType`, `FieldName`, `FieldType`, `FieldRules`, `FieldDeclaration`, `FieldValue`, `Fields`, `FieldProblem`, `Details.fields` | domain | types, constructors | data-model.md, contracts/library-api.md |
| `Post::new`, `Page::new`, `ContentItem::{item_kind, with_fields}` (changed); `ContentSet` reference conflicts | domain | rules | contracts/library-api.md |
| `SiteConfiguration::{content_types, with_content_types}`, new `InvalidValue` variants | domain | types | data-model.md |
| `SITE_SCHEMA`, `TYPE_SCHEMA`, `FIELD_SCHEMA`, `POST_SCHEMA`/`PAGE_SCHEMA` `fields`, `unknown-reference` | application | schemas | data-model.md; docs tests |
| `validate_site`, `validate_content_file`, `check_content` (changed) | application | fns | contracts/library-api.md |
| `INDEX_SCHEMA_VERSION` = 4, `IndexBuild::{types, custom}`, `IndexedTerm::custom`, `ContentIndex` (kind-generic, `query`), `FieldQuery`, `encode_item`/`decode_item`, `rebuild_index`, `snapshot` | application | port, fns, types | contracts/library-api.md; `index_store` suite |
| `Visitors::{items, item_by_slug, query, fields}`, `QueryError`, `list_types`, `TypeListing`, `list_content` (kind filter), `ListError::OtherConfiguration` | application | view, use case | contracts/library-api.md |
| `FrontMatter::render` writes `fields` | adapter-config | adapter | the port's contract |
| `RedbIndex` (re-keyed tables, `query`) | adapter-index | adapter | the port's contract |
| `FakeIndexStore`, `conformance::index_store`, `content::{sample_types, sample_custom_items}` | testkit | fake, conformance, samples | contracts/library-api.md |
| `whisper type list`; `content list --type`; `validate` and `rebuild-index` output | whisper | CLI | contracts/whisper-cli.md |

## Dependency Register

No new dependencies.

## Data Store Register

| Store | Classification | Engine and why | Owner | Rebuild or backup |
|-------|----------------|----------------|-------|-------------------|
| Content index (changed) | **Derived** | `redb`, as in feature 10; tables re-keyed by kind name, `field_values` and `kind_order` added (R8) | `adapter-index` | Schema version 4: an older index is reported stale and rebuilt by `whisper rebuild-index` (IV.6). Never backed up. |

## Dispatch and Unsafe Register

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/013-custom-content-types/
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
│   ├── src/content/kind.rs (new: TypeSlug, ContentTypes, ContentType),
│   │   src/content/field.rs (new: FieldName, FieldType, FieldRules, FieldDeclaration,
│   │   FieldProblem), src/content/value.rs (new: FieldValue, Fields, Decimal, ordering),
│   │   src/content/{id,item,set,taxonomy}.rs (kind, shapes, references),
│   │   src/configuration/{site,invalid,fingerprint}.rs
│   └── tests/it/{content_types,fields,field_values}.rs (new); content and configuration tests
├── application/
│   ├── src/configuration/{schema,validate}.rs (types, fields),
│   │   src/content/{schema,validate,check}.rs (folders, `fields`), src/content/fields.rs (new),
│   │   src/index/{ports,codec,rebuild,snapshot}.rs, src/index/query.rs (new: FieldQuery),
│   │   src/visibility.rs, src/visibility/{list,types}.rs (types: new)
│   └── tests/it/{type_config,field_check,custom_items,field_query,type_list}.rs (new); index and
│       visibility tests (extended)
├── adapter-config/
│   └── src/render.rs (`fields`); tests/it (round trip of fields in both formats)
├── adapter-index/
│   ├── src/{tables,rebuild,reader}.rs (re-keying, field_values, kind_order, query)
│   └── tests/it/conformance.rs, files.rs (version 3 index is stale)
├── testkit/
│   ├── src/fakes/index_store.rs, src/conformance/index_store.rs, src/content.rs
│   └── tests/it/index_conformance.rs (broken fakes)
└── whisper/
    ├── src/type_list.rs (new), src/{cli,main,validate,rebuild_index,content_list}.rs
    └── tests/it/type_list.rs (new); validate_content, rebuild_index, content_list,
        index_equivalence, index_timing (extended)
docs/
├── content.md, configuration.md, usage.md, observability.md, changelog.md, README.md
├── schemas/content-types.schema.json (new)
└── arc42/05, 06, 08, 09, 11, 12
```

**Structure Decision**: No new crate. Kinds, fields, and their rules are the content model's, so
`domain`; files, problems, and query checks are `application`'s; the tables that make queries
fast are the adapter's (Principle I).

## Complexity Tracking

No deviations.

**Spec wording changed by this plan** (research R2, R10): type slugs are ASCII (FR-001 said they
follow taxonomy slug rules, which allow any script), and list fields are queryable with "contains"
only, never ranged or sorted (FR-009a). The spec is updated with these; its approval is to be
given again with the plan's.
