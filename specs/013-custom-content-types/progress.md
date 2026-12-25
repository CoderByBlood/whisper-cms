# Progress: 013. Custom content types and fields

Branch: `013-custom-content-types`

- [x] specify — 2026-12-18: spec.md written
- [x] clarify — 2026-12-18: 2 questions answered (fields under `fields`; filter and sort by queryable fields)
- [x] spec approved by the user — 2026-12-18
- [x] plan — 2026-12-18: plan, research (R1–R14), data model, contracts, quickstart; spec reworded for ASCII type slugs and list-field queries (R2, R10)
- [x] plan approved by the user — 2026-12-18: including the spec changes for ASCII type slugs and list-field queries
- [x] tasks — 2026-12-18: 49 tasks (T001–T049), contract tests before each implementation
- [x] analyze — 2026-12-18: 0 critical, 1 high (spec US2.5 refused field names that `fields` makes free: clause removed), 1 medium (custom counts in `taxonomy list`: contract and T017–T018), 2 low (T006 build note, `ListedItem.kind` citation); re-check found none above low
- [x] implement — 2026-12-18: T001–T049 done; deviations below
- [x] gates verified — 2026-12-18: `cargo xtask check` on macOS and in the Linux container (toolchain, fmt, clippy, tests, doctests, 100 % coverage, mobile, dependency graph, allowlist, source rules, deny, audit; miri not applicable, no `unsafe`), clippy for `x86_64-pc-windows-gnu`, `cargo make check-diagrams`, and the index timing tests in release; the required CI checks enforce them on every platform before merge

## Notes

- Quickstart, 2026-12-18, macOS: every section runs end to end as process tests against a signed,
  pulled repository, or as the test commands it names. Section 1:
  `validate_content::items_of_declared_types_are_checked_and_counted_by_kind`,
  `custom_type_problems_are_reported_where_they_are_in_both_formats`,
  `a_reserved_or_invalid_type_is_a_configuration_problem`, and `rebuild_index` (2 docs, 2
  recipes). Section 2: `validate_content::custom_field_problems_are_reported_alike_in_both_formats`
  (`invalid-value`, `wrong-type`, `unknown-setting` with "move `servings` there", and
  `missing-setting`, alike in TOML and YAML). Section 3: `content_list` (`--type`), testkit
  `index_conformance` (4 passed) and `adapter-index` (13 passed). Section 4: application
  `visibility` (28) and `field_query` (5); `index_timing` in release, both tests passed (10,000
  items: the first 20 of each type, one item's fields, filters of up to 3 conditions, and sorts
  under 10 ms; the rebuild with fields within 125 % of the one without). Section 5: `type_list`
  (6), the JSON checked against `docs/schemas/content-types.schema.json`, and a `site.toml`
  declaring a reserved type exits 78.

### Deviations from the plan and contracts

#### Foundation and US1
- ContentType::new(kind, name, hierarchical): fields added later (T022) by a builder.
- ContentTypes::new(declared): posts/pages fields added later.
- InvalidValue::ReservedType { slug } (contract: Reserved).
- ContentStatus::needs_date(dated: bool); ContentSet::ancestors(kind, path).
- application::content::SiteRules { zone, taxonomies, types } (+ SiteRules::of(site)) passed to
  check_content, validate_content_file, rebuild_index instead of separate zone/taxonomies/types
  (keeps within 7 arguments).
- application::visibility::{ListedTerm.custom: BTreeMap<TypeSlug, Counted>, Counted { total, visible }}.
- Index record: shape as a flag byte (0 dated, 1 hierarchical) then the kind's folder name.
- Metric label kind: post | page | custom (no slugs, R14).
- US1: `list_content(store, commit, rules: SiteRules, moment, kind: Option<ContentKind>)` and `list_terms(store, commit, rules: SiteRules, moment)` take the site's rules; `ContentListing` keeps `posts`/`pages` and gains `custom: Vec<ListedKind { kind, hierarchical, items }>`; `ListedItem.kind` is its id's kind (JSON `kind`), no new field.
- US1: `--type` on a new `ContentKindArgs` (content list only); an undeclared kind is the CLI refusal `unknown_kind` (2).
- US1: `whisper validate` counts each kind (`checked 1 post, 0 pages, 1 docs, and 2 recipes`; JSON `content.custom`).
- US1 bug fixed: `TermSet::check` resolved items through `posts()`/`pages()` with hard-coded kinds; now every item by its own id (domain term_set test added).
- `rebuild-index` JSON gains `custom`; human lists each declared type with items after pages.

#### US2 (T020–T030)
- `FieldDeclaration::new(name, type, FieldOptions)` instead of many arguments; `ContentType::with_fields` and `ContentTypes::with_fields(kind, fields)` instead of `ContentTypes::new(declared, posts, pages)`.
- New `InvalidValue` variants `OutOfRange`, `NotFinite`, `RuleMissing`; `FieldValue::Address(String)` rather than `HttpsAddress`.
- `ContentSet` checks `UnknownReference` only; the reference kind is checked per file by `FieldDeclaration::check` and reported as `wrong-kind` (as is a reference to a kind the site lacks).
- `FieldKind::FieldValue` ("the field's type") for `default`, `min`, and `max` in `FIELD_SCHEMA`.
- `http://` in an `address` field is `invalid-value` ("must use `https`"), not `insecure-address`.
- `application::content::FieldValue` (the writer's) gains `Number(String)`; `List` holds values; new `custom_fields(item)`; `fields` is written last, `[fields]` in TOML and an indented block in YAML.
- The configuration fingerprint covers every field setting (`fields.<kind>.<name>` lines).
- testkit gains `sample_field_types()` and `sample_field_items()`; the front-matter conformance run includes the field items.
- Noted: `adapter-telemetry` `subscriber::off_shows_nothing` failed once in a full parallel run and passed 3/3 alone; the crate is untouched by this feature (pre-existing flake).

#### US3–US5 and polish
- The codec stores field declarations in the build; `Visitors::fields` uses `build().types`.
- `visible_counts` recounts custom kinds; hierarchical `Visitors::items` lists depth-first.
- Snapshot fields renamed to `dated`/`trees`, with one list per kind.
- redb keeps "all" rows (`0xFF`) in `FIELD_VALUES` instead of reusing `KIND_ORDER`, because `STICKY` is split from it; rows hold the queryable fields via `encode_fields`, and conditions are checked with `FieldQuery::matches`.
- `QueryError::WrongValue.expected` is a String, and choice values are checked.
- The rebuild counts items of each custom kind from the items written (rather than the declarations), and the conformance suite does the same.
- R14's rebuild span fields `custom_items` and `queryable_fields` had no task: added to `whisper.index.rebuild` (recorded only once built), with a test in `crates/application/tests/index_telemetry.rs`.
- `whisper type list`: `content_list::listed` takes the instance options, `--at`, and the format separately, so `type list` (which has no `--at`) shares it. The human listing aligns field names and types to the widest in the listing, two spaces apart, shows a field's `label` and `default`, and writes `(no fields)` for a type without fields; the contract's example is otherwise followed.
- The schema check in `crates/whisper/tests/it/type_list.rs` is a small `serde_json` checker of the keywords the schema uses (`$ref`, `type`, `const`, `enum`, `required`, `properties`, `additionalProperties`, `items`, `minimum`), as R13 decided.
- T045 found the first page of a hierarchical kind took 21.8 ms in release on 2,500 top-level docs (over SC-002's 10 ms): `Visitors::items` walked and looked up the whole tree before paging. The depth-first walk now stops once it has `offset + limit` items; answers are unchanged.
- T045's timing test is a separate test function (its own site of 10,000 items: posts, two dated types, one hierarchical) rather than an extension of the 10,000-post test.
- T046 found `docs/guide/configuration.md` said `queryable` lets `content list` filter, and that `media` takes only paths; both corrected. `content_docs` gained `unknown-reference`.
- The coverage gate found a region of `FieldText::new` (generic over `impl Into<String>`) missed by its best instantiation: its checks moved to a non-generic `checked`.
- After the first CI run, whose Windows `tests` step took 1,207 s against 778 s on `main`: the custom-type timing test's items are 1 KiB instead of 10 KiB (SC-002 and SC-003 set no size), which cut it from 63 s to 43 s in debug on macOS; in release the rebuild with fields stayed at 1.08–1.15 times the one without.
- 2026-12-24: feature 30 replaced the engine of the content index by `tantivy` (AD-118, specs/030-site-search); research R8 and the documents that describe the index updated.
