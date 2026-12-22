---

description: "Tasks for feature 015: Redirects"
---

# Tasks: Redirects

**Input**: Design documents from `/specs/015-redirects/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US4 in spec.md): US1 and US2 (P1), US3 (P2),
US4 (P3). The redirect types, the settings, the index table, and the repository reads are
foundational, because US1 and US2 both need them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path Conventions

- **Where tests live:** each crate's `tests/it/` module, registered in its `main.rs`, or doctests;
  no `#[cfg(test)]` in `src/`. Tests that capture telemetry with `testkit::telemetry::capture` are
  in a binary of their own, `tests/<name>.rs`.
- **Test helpers:** helpers that are not `#[test]` functions return `Result` or `Option`, or carry
  an `expect` with a reason.
- **Target `cfg`:** none in `domain` and `application`, tests included (`source-rules`).
- **Coverage:** every platform reaches 100 % on its own; a `?` whose error only a damaged index can
  cause is written with combinators; in generic code, one instantiation runs every path, and checks
  go in non-generic helpers; error paths have fixed tests, not only generated ones; run
  `cargo llvm-cov clean --workspace` before measuring.
- **Rustdoc:** every public item states its behavior, errors, and effects (Principle XV.7).
- **Citing rules:** cite them as `data-model.md` `Type` or `Type.field`, or as research R-numbers;
  the rule lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

No setup: the feature adds no crate, dependency, or store (plan, Constitution Check rows 3, 5, 6).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: What a redirect is, where it is set and stored, and how history is read

- [X] T001 [P] Write `crates/domain/tests/it/redirects.rs` for `data-model.md` `Destination` (`Destination.Site`, `Destination.Elsewhere`), `Declared` (`Declared.from`, `Declared.to`, `Declared.below`, `Declared.permanent`: every refusal, and base addresses with and without a path, research R1), `Declared::destination` (nothing, one, and several segments appended; percent-encoded after an `https://` destination, whose host never changes), and `Redirects::{covering, digest}` (exact before `below`, nearest `below` first, capitals and composed form ignored; `Redirects.automatic` and every field change the digest).
- [X] T002 [P] Write `crates/domain/tests/it/redirect_chains.rs` for `Redirects::new` (research R6, `data-model.md` `RedirectError`): loops of one, two, and three redirects; the `below` loop whose destinations do not name each other's source; a chain that grows forever; 10 redirects in a chain accepted and 11 refused; a duplicate by key; the maximum of `Redirects`; and property tests that a set is refused exactly when a redirect's own address, or one below it that no redirect names, takes more than 10 steps, and that with an accepted set every request ends.
- [X] T003 Implement `data-model.md` `Destination.Site`, `Destination.Elsewhere`, `Declared.from`, `Declared.to`, `Declared.permanent`, `Declared.below`, `Redirects.automatic`, the declared redirects of `Redirects`, and `RedirectError`, as T001 and T002 test them, in `crates/domain/src/redirect.rs` (exported from `crates/domain/src/lib.rs`), `crates/domain/src/redirect/{declared,chains}.rs`, and `crates/domain/src/configuration/invalid.rs` until they pass.
- [X] T004 Implement `data-model.md` `Holder` (`Holder.target`, `Holder.since`), `StoredRedirect` (`StoredRedirect.address`, `StoredRedirect.declared`, and `StoredRedirect.holders`, checked by its constructor), and `RedirectReason` in `crates/domain/src/redirect/stored.rs`, with their cases first in `crates/domain/tests/it/redirects.rs`.
- [X] T005 Change `Resolution::Redirect` as `data-model.md` "`domain::address` (changed)" says in `crates/domain/src/address/target.rs`, and its users `crates/application/src/visibility/resolve.rs`, `crates/whisper/src/address_resolve.rs`, and `crates/testkit/src/resolution.rs`; the tests of feature 14 pass with the new shape and unchanged answers.
- [X] T006 [P] Extend `crates/domain/tests/it/configuration.rs` for `SiteConfiguration::{redirects, with_redirects}`: a site without redirects keeps its fingerprint, and each setting changes it; implement in `crates/domain/src/configuration/{site,fingerprint}.rs` (after T003).
- [X] T007 [P] Write `crates/application/tests/it/redirect_config.rs` for `validate_site` with `[[redirects]]` and `permalinks.automatic_redirects` (research R1): valid settings and defaults; `unknown-setting`, `wrong-type`, and `missing-setting` in an entry; and `crates/application/tests/it/configuration_docs.rs` for the new rows of docs/guide/configuration.md.
- [X] T008 Implement T007 in `crates/application/src/configuration/{schema,validate,redirects}.rs` (`REDIRECT_SCHEMA`; `redirects.rs` new), add `SiteRules.redirects` in `crates/application/src/content/validate.rs` and its users, and document the settings in docs/guide/configuration.md.
- [X] T009 [P] Extend `crates/adapter-config/tests/it/files.rs` and `crates/adapter-config/tests/it/render.rs`: `site.toml` accepted at 4 MiB and refused above it, by `read` and by `parse`; every other file refused above 1 MiB as before; 10,000 redirects load (FR-012); the starter file's commented redirect example reads back. Implement in `crates/adapter-config/src/{files,render}.rs`, the `ConfigurationFiles` docs, the fake, and its conformance suite.
- [X] T010 Add `data-model.md` `BlobId`, `LineCommit` (`LineCommit.time`), and `FileChange` (`FileChange.was`, `FileChange.is`) to `crates/domain/src/repository*`, with their cases in `crates/domain/tests/it/repository.rs`, and `SiteRepository::{line, changed_files, read_blob}` to `crates/application/src/repository/ports.rs` (contracts/library-api.md).
- [X] T011 Extend `crates/testkit/src/conformance/repository.rs` for T010's three reads (a merge followed by its first parent only; oldest first with committer times; files added, changed, removed, made executable, and replaced by a link; nested and unchanged folders; every file without `before`; the read limit; a missing commit as `Damaged`), `FakeRepository` with commits at a given time in `crates/testkit/src/fakes/repository.rs`, and a broken fake per rule in `crates/testkit/tests/it/repository_conformance.rs`.
- [X] T012 Implement T010's reads in `crates/adapter-git/src/{history,tree,lib}.rs` until T011's suite passes in `crates/adapter-git/tests/it/conformance.rs`; damaged and shallow repositories in `crates/adapter-git/tests/it/history.rs`.
- [X] T013 Add `IndexRebuild::put_redirect`, `ContentIndex::{redirect, redirects}`, `data-model.md` `IndexBuild.redirects` and `IndexBuild.former_page_bases`, and `INDEX_SCHEMA_VERSION` = 7 in `crates/application/src/index/ports.rs`; write the cases of the record version in `crates/application/tests/it/index_codec.rs` (both kinds round-trip; each invalid record is `IndexError::Damaged`), then implement them in `crates/application/src/index/codec.rs`.
- [X] T014 Extend `crates/testkit/src/conformance/index_store.rs` for `redirect` and `redirects` (every stored key and absent ones; pages of 1, 2, and 7 in key order; a later put replaces an earlier one), implement them in `crates/testkit/src/fakes/index_store.rs`, and add a broken fake per rule in `crates/testkit/tests/it/index_conformance.rs`.
- [X] T015 Add the `redirects` table of `data-model.md` "`adapter-index` tables" in `crates/adapter-index/src/{tables,rebuild,reader}.rs` until T014's suite passes on `RedbIndex`; `crates/adapter-index/tests/it/files.rs` reports version 6 as `Stale`.

**Checkpoint**: redirects can be declared, stored, and read back, and history can be read, on the
fakes and the real adapters.

---

## Phase 3: User Story 1 — Old links keep working when an address changes (Priority: P1) 🎯 MVP

**Goal**: Former addresses derived from Git at each rebuild, and resolved.

**Independent Test**: quickstart §1.

- [X] T016 [P] [US1] Write `crates/application/tests/it/former_addresses.rs` for `former_addresses` (contracts/library-api.md, research R3 and R4) on `FakeRepository`, one case each: every acceptance scenario of US1; every edge case of spec.md about automatic redirects; each reason an item may leave its address (its file, a page above it, a term file, zone, types, taxonomies, permalinks, the path of the base address, in both directions); a term archive and a listing after a base change, and a term no longer used by then; a rename by body, between kinds, refused for an edited body, an empty body, and two equal bodies; a file deleted and added again; a scheduled post before and after its date; an unreadable file and an unreadable or missing `site.toml`; a merge; several holders in order; former page bases.
- [X] T017 [US1] Implement T016 in `crates/application/src/index/history.rs` (new, exported from `crates/application/src/index.rs`) until T016 passes.
- [X] T018 [US1] Write the reference `resolution::former_reference` in `crates/testkit/src/resolution.rs` (contracts/library-api.md) and a property test in `crates/application/tests/it/former_addresses.rs` over generated histories of edits, renames, deletions, hidden and scheduled items, and changes of settings (SC-001, SC-004).
- [X] T019 [P] [US1] Extend `crates/application/tests/it/index_rebuild.rs`: the rebuild stores automatic redirects with `data-model.md` `Rebuilt.automatic`, drops those of research R4 (target gone, its own address, covered by a `below` one, an item's at a declared address), keeps an archive's beside a declared one, reads no history when `automatic_redirects` is false (FR-011) or the line has one commit, and reports a missing history as `RebuildError::Git` with the help of research R8.
- [X] T020 [US1] Implement T019, with `data-model.md` `Rebuilt.automatic` and `IndexBuild.former_page_bases`, in `crates/application/src/index/rebuild.rs` and its caller `crates/whisper/src/rebuild_index.rs` until T019 passes.
- [X] T021 [P] [US1] Write `crates/application/tests/it/redirect_resolve.rs` for `Visitors::resolve` (research R5 steps 1, 3, and 4): content before a redirect; a hidden item's address answered by the redirect; a hidden target not found, equal to an unknown address; the first visible of several holders; numbered pages with the present and a former page base, and beyond the last page; always the present address in one step (FR-008).
- [X] T022 [US1] Implement T021 in `crates/application/src/visibility/resolve.rs` until T021 passes; extend `crates/application/tests/it/resolve_reference.rs` and `crates/adapter-index/tests/it/resolve.rs` with the reference's former addresses (SC-004) on both stores.
- [X] T023 [US1] Add redirects to `snapshot` in `crates/application/src/index/snapshot.rs` with `crates/application/tests/it/index_snapshot.rs`, and extend `crates/whisper/tests/it/index_equivalence.rs`: a site with history, rebuilt over an older index and from nothing, gives equal snapshots (FR-005).

**Checkpoint**: changed addresses redirect on a real repository.

---

## Phase 4: User Story 2 — Redirects the site owner declares (Priority: P1)

**Goal**: Declared redirects stored and resolved.

**Independent Test**: quickstart §2.

- [X] T024 [P] [US2] Extend `crates/application/tests/it/index_rebuild.rs` for declared redirects stored with `data-model.md` `Rebuilt.declared`, and an index built with other redirects refused as `ListError::OtherConfiguration` in `crates/application/tests/it/address_report.rs`.
- [X] T025 [P] [US2] Extend `crates/application/tests/it/redirect_resolve.rs` (research R5 step 2): exact, `below`, and nearest `below`; temporary and permanent; `https://` destinations; a declared redirect before an automatic one and after visible content; the numbered pages of an archive's old address that is also declared, still automatic; a chain through declared and automatic redirects answered with its last address (FR-008); a destination that names nothing answered as declared; capitals, percent-encoding, and composed form.
- [X] T026 [US2] Implement T024 and T025, with `data-model.md` `Rebuilt.declared` and `IndexBuild.redirects`, in `crates/application/src/index/rebuild.rs`, `crates/application/src/visibility/{resolve,list}.rs` until they pass.

**Checkpoint**: both kinds resolve, in the order of FR-007.

---

## Phase 5: User Story 3 — Mistakes are found before publishing (Priority: P2)

**Goal**: Every mistake of FR-010 reported by `whisper validate`.

**Independent Test**: quickstart §3.

- [X] T027 [P] [US3] Extend `crates/application/tests/it/redirect_config.rs` with a catalogue of every `redirect-loop`, `duplicate-redirect`, `bad-redirect`, `insecure-address`, and `credential-in-address` of contracts/whisper-cli.md, each at its entry with help, and valid near-misses that report none (SC-005).
- [X] T028 [US3] Implement T027 in `crates/application/src/configuration/{redirects,problem}.rs` until T027 passes.
- [X] T029 [P] [US3] Write `crates/application/tests/it/redirect_check.rs` for `redirect-hides-content` from `check_content` (research R6): a source that is the address of an item, a hidden item, a term archive, and a listing, in other capitals too; a `below` source above content accepted; and `crates/application/tests/it/configuration_docs.rs` for the new problem codes.
- [X] T030 [US3] Implement T029 in `crates/application/src/content/{addresses,check}.rs` and document the problems in docs/guide/configuration.md until T029 passes.
- [X] T031 [US3] Extend `crates/whisper/tests/it/validate_content.rs` for each problem in human and JSON output, and `rebuild-index` refusing a site with one (78); pass the redirects to the check in `crates/whisper/src/validate.rs`.

**Checkpoint**: mistakes are found at validation; the rebuild refuses them.

---

## Phase 6: User Story 4 — Seeing every redirect (Priority: P3)

**Goal**: `whisper redirect list`, and redirects in `address resolve` and the rebuild report.

**Independent Test**: quickstart §4.

- [X] T032 [P] [US4] Write `crates/application/tests/it/redirect_report.rs` for `list_redirects` (contracts/library-api.md): both kinds in address order, over more than one page of the index; where each leads at a moment (FR-013); one that leads nowhere; every refusal of `list_content`.
- [X] T033 [US4] Implement T032 in `crates/application/src/visibility/redirects.rs` (new) until T032 passes.
- [X] T034 [P] [US4] Write `docs/schemas/redirect-list.schema.json`, extend `docs/schemas/address-resolution.schema.json`, and write `crates/whisper/tests/it/redirect_list.rs` and extend `crates/whisper/tests/it/{address_resolve,rebuild_index}.rs` for the outputs of contracts/whisper-cli.md, JSON checked against the schemas, `--at`, and every refusal with its exit status.
- [X] T035 [US4] Implement T034 in `crates/whisper/src/redirect_list.rs` (new) and `crates/whisper/src/{cli,main,address_resolve,rebuild_index}.rs` until T034 passes.
- [X] T036 [US4] Extend `crates/application/tests/index_telemetry.rs` for research R11, checking that no address, slug, or commit is recorded, and implement it in `crates/application/src/index/{history,rebuild}.rs` and `crates/application/src/visibility/resolve.rs`.

**Checkpoint**: every story works on its own.

---

## Phase 7: Verification & Cross-Cutting Concerns

- [X] T037 Extend `crates/whisper/tests/it/index_timing.rs` as research R10 says, for SC-002 and SC-003.
- [X] T038 [P] Update `docs/guide/configuration.md` (redirects for a move from WordPress, FR-015), `docs/guide/content.md` (what happens when an address changes), `docs/guide/usage.md`, `docs/contributing/observability.md`, and `docs/changelog.md`.
- [X] T039 [P] Update `docs/arc42/` as plan row 22 lists, and run `cargo make check-diagrams`.
- [X] T040 Run every section of `specs/015-redirects/quickstart.md` on macOS and record the results in `specs/015-redirects/progress.md` Notes.
- [X] T041 Run `cargo llvm-cov clean --workspace && cargo xtask check` on macOS and in the Linux container, run clippy for the Windows target, and fix anything found until every guardrail passes with 100 % coverage.

---

## Dependencies & Execution Order

- **Foundational (T001–T015)** first: T001–T002 before T003; T003 before T004–T008; T004 before
  T005 and T013; T010 before T011–T012; T013 before T014–T015.
- **US1 (T016–T023)** needs the foundation. T017 before T019–T020; T020 and T022 before T023.
- **US2 (T024–T026)** needs the foundation; it shares `index/rebuild.rs` and
  `visibility/resolve.rs` with US1, so follows it.
- **US3 (T027–T031)** needs T003 and T008 only.
- **US4 (T032–T036)** needs US1 and US2 for both kinds.
- **Verification (T037–T041)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: Foundational

```text
T001 redirect rules  ┐
T002 chains          ┘ in parallel, then T003
T006 configuration   ┐
T007 settings        │ in parallel after T003
T009 file limit      ┘
```

User Story 1: T016, T019, and T021 in parallel; T018 follows T016, whose file it
extends. User Story 2: T024 and T025. User Story 3: T027 and T029. User Story 4: T032 and T034.

## Implementation Strategy

1. Foundational and US1: automatic redirects, derived and resolved (MVP). The time of a rebuild
   with 1,000 commits (SC-003) is measured as soon as T020 works, not only in T037, because it is
   the plan's main risk.
2. US2: declared redirects.
3. US3: mistakes at validation.
4. US4: the commands and telemetry.
5. Verification, then the full guardrail run on macOS, Linux, and Windows clippy.
