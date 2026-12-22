---

description: "Tasks for feature 005: identities, roles, and policy engine"
---

# Tasks: Identities, Roles, and Policy Engine

**Input**: Design documents from `/specs/005-policy-engine/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US4 in spec.md). The domain policy types,
the `PolicyEngine` port, the `ConfigurationFiles` additions, and their fakes and conformance suites
are foundational, because every story uses them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path Conventions

- Tests live in each crate's `tests/` directory or in doctests; no `#[cfg(test)]` in `src/`. Test
  helpers that are not `#[test]` functions must not use `unwrap`, `expect`, `panic!`, or indexing.
- No `cfg(windows)` or other target `cfg` in `domain` or `application`, tests included
  (`source-rules`); test paths are made absolute at run time (feature 04 lesson).
- `whisper` is tested through its process with the `tests/support/site.rs` sandbox.
- Generic functions stay branch-free; decisions live in non-generic functions, and library errors
  that cannot be provoked are not given their own arms.
- Every public item has rustdoc stating behavior, errors, and effects (Principle XV.7).
- Rules are cited as `data-model.md` `Type` (for example `data-model.md IdentityName`); the rule
  lives there and is not repeated here.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies and the new crate

- [x] T001 Add `cedar-policy = { version = "4.16", default-features = false }` to `[workspace.dependencies]` in `Cargo.toml` (plan Dependency Register, research R1); create `crates/adapter-policy/` (`Cargo.toml` with workspace lints and dependencies `application`, `domain`, `cedar-policy`, `serde_json`; dev-dependencies `testkit`, `proptest`; `src/lib.rs` with crate docs); add `adapter-policy` to `crates/whisper/Cargo.toml`; do not add it to `admin-client-crates` (research R2)
- [x] T002 Add a `policy-engine` category with `cedar-policy` to `crates/xtask/banned-core-crates.toml`; run `cargo xtask check` for `deny`, `dependency-graph`, and `audit`, and add any `deny.toml` duplicate skips Cedar needs, each with a reason

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Domain types, the engine port, file-port additions, fakes, and conformance suites

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

- [x] T003 [P] Write contract tests in `crates/domain/tests/policy.rs` for every constructor at, inside, and outside each bound: `data-model.md IdentityName`, `ExtensionId`, `SystemIdentity`, `IdentityId` (parse and display round trip for each kind), `DisplayName`, `RoleName`, `Action` (every name parses back; `scope` and `allowed_kinds` match research R8), `ItemKind`, `Status`, `Grant` (a condition on a site action is refused), `Role`, `AdminIdentity`, and `PolicySet::new` (unknown included or assigned role, cycle naming its roles, forbidden grant per kind, no active administrator, disabled administrator not counted); `PolicyFingerprint` equal for sets built in different orders, different when any value changes, and a pinned golden value; errors never contain the rejected value
- [x] T004 Implement `domain::policy` in `crates/domain/src/policy.rs` and `crates/domain/src/policy/{identity,action,role,set,decision,fingerprint}.rs`: every type in `data-model.md` Domain types and the new `InvalidValue` variants, re-exported from `crates/domain/src/lib.rs` (contracts/library-api.md `domain::policy`)
- [x] T005 [P] Write contract tests in `crates/application/tests/configuration.rs` for `Position::at` (first byte, after newlines, after multi-byte characters, at the end) and extend `crates/testkit/src/conformance/configuration_files.rs` with the `list` and `read_text` behaviors in contracts/library-api.md (missing directory, sorted entries, text round trip, link rule) and `write_roles`/`write_identities` (refuses to overwrite; result reads back through `read`)
- [x] T006 Add `Position::at` to `crates/application/src/configuration/document.rs` and `list`, `read_text`, `write_roles`, `write_identities` to `ConfigurationFiles` in `crates/application/src/configuration/ports.rs`; implement them in `FakeConfigurationFiles` (`crates/testkit/src/fakes/configuration_files.rs`, with `Step::WriteRoles` and `Step::WriteIdentities`) and in `TomlFiles` (`crates/adapter-config/src/files.rs`, with `render_roles` and `render_identities` in `crates/adapter-config/src/render.rs`); extend `crates/adapter-config/tests/files.rs` and `conformance.rs` and `crates/testkit/tests/configuration_conformance.rs`
- [x] T007 [P] Define `PolicyEngine`, `CedarSource`, and `EngineVerdict` in `crates/application/src/policy/ports.rs` and the module root `crates/application/src/policy.rs`, re-exported from `crates/application/src/lib.rs` (contracts/library-api.md `application::policy`)
- [x] T008 [P] Implement the `PolicyEngine` conformance suite in `crates/testkit/src/conformance/policy_engine.rs` (permit with the deciding grant's rule id, `NoDecision` when ungranted, same verdict on repetition) and `FakePolicyEngine` in `crates/testkit/src/fakes/policy_engine.rs` (evaluates grants and conditions directly; rule ids in the format of research R6; can return a `Forbid` for a configured rule); register both
- [x] T009 Run the suite against `FakePolicyEngine` in `crates/testkit/tests/policy_conformance.rs`, plus implementations that break each rule, which the suite must reject

**Checkpoint**: Foundation ready — user stories can begin

---

## Phase 3: User Story 1 - Decide whether an identity may perform an action (Priority: P1) 🎯 MVP

**Goal**: One authorization point that answers allow or deny with the deciding rule, enforces the
constitution's rules first, and is deterministic.

**Independent Test**: Build a policy set with domain constructors, ask a table of questions through
`authorize` with `CedarEngine`, and compare answers and rules.

### Tests for User Story 1 ⚠️

- [x] T010 [P] [US1] Write tests in `crates/application/tests/authorize.rs` with `FakePolicyEngine` and `FakeMetrics`: each step of `data-model.md` Decision flow (unknown identity, disabled admin, each forbidden kind for every action in `Action::ALL`, wrong resource scope, granted, not granted, forbidden by policy); the decision carries the question and policy fingerprint; `POLICY_DECISIONS` is recorded with `outcome` and `reason`; captured events contain identifiers but never display names (FR-011, FR-012, research R5, R12)
- [x] T011 [P] [US1] Write tests in `crates/adapter-policy/tests/translate.rs`: the generated Cedar schema and the translation of a policy set validate in strict mode; each grant becomes one `permit` with its `@id` (research R6); `includes` become role parents; `own`, `kinds`, and `statuses` conditions decide as written; then run the `PolicyEngine` conformance suite against `CedarEngine` in `crates/adapter-policy/tests/conformance.rs`
- [x] T012 [P] [US1] Write `crates/adapter-policy/tests/invariants.rs`: for every action and every identity kind not allowed it, `authorize` with `CedarEngine` denies with `Forbidden` even when the policy set's engine would permit it (a `.cedar` permit for extensions in US4 extends this) (SC-005)
- [x] T013 [P] [US1] Write `crates/adapter-policy/tests/properties.rs` with `proptest`: random policy sets and questions give the same decision and rule when roles, grants, and identities are shuffled, and on repeated evaluation (FR-013, SC-004)
- [x] T014 [P] [US1] Write `crates/adapter-policy/tests/timing.rs`: a set of 1,000 identities and 50 roles compiles, and 10,000 questions are evaluated, within SC-003's bounds (average under 10 µs, 99th percentile under 100 µs, compile under 100 ms) when built without debug assertions, and within ten times those bounds in debug and coverage builds, where Cedar runs about six times slower (research R1); the release figures are confirmed by T039 and taken over by feature 10's benchmarks

### Implementation for User Story 1

- [x] T015 [US1] Implement `authorize` in `crates/application/src/policy/authorize.rs` (Decision flow; invariants in a non-generic function) and add `POLICY_LOAD_DURATION` and `POLICY_DECISIONS` to `crates/application/src/telemetry/catalogue.rs` and the table in `docs/contributing/observability.md` (research R12)
- [x] T016 [US1] Implement `CedarEngine` and `CedarPolicies` in `crates/adapter-policy/src/{lib,schema,translate,evaluate}.rs`: schema generated from `Action::ALL`, entity store built once, context per question, extension entities per question, determining rules sorted (research R1, R6)

**Checkpoint**: Questions are answered and attributed through Cedar

---

## Phase 4: User Story 2 - Start with WordPress-equivalent roles (Priority: P1)

**Goal**: Default roles and `whisper init --admin`.

**Independent Test**: Evaluate the role matrix for the default roles; create a site and validate it.

### Tests for User Story 2 ⚠️

- [x] T017 [P] [US2] Write `crates/adapter-policy/tests/role_matrix.rs`: for `default_roles()` and one identity per role, every row of the research R8 table against own and others' posts and pages in every status, through `authorize` with `CedarEngine` (SC-001)
- [x] T018 [P] [US2] Write tests in `crates/adapter-config/tests/render.rs`: `render_roles(default_roles())` and `render_identities` parse and validate back (after T028) to equal values, explain each role in a comment, and are stable
- [x] T019 [P] [US2] Extend `crates/application/tests/init.rs`: `NewSite::admin` is written as the only administrator with the Administrator role; `write_roles` and `write_identities` run after the site configuration; a failure at either step removes everything created (research R11)
- [x] T020 [P] [US2] Extend `crates/whisper/tests/init.rs`: no `--admin` exits 2 and creates nothing; invalid `--admin` and `--admin-name` exit 2; the output gains the `created policy` line and the new next steps (contracts/whisper-cli.md); the new site passes `whisper validate` and `whisper policy validate` (SC-006)

### Implementation for User Story 2

- [x] T021 [US2] Implement `default_roles()` in `crates/application/src/policy/defaults.rs` (research R8: four admin roles, `server`, `extension`)
- [x] T022 [US2] Extend `NewSite`, `init`, and rollback in `crates/application/src/configuration/init.rs` to write the policy files
- [x] T023 [US2] Add `--admin` (required) and `--admin-name` to `InitArgs` in `crates/whisper/src/cli.rs`, build the `AdminIdentity` in `crates/whisper/src/init.rs`, and print the new output
- [x] T024 [US2] Make `render_roles` and `render_identities` in `crates/adapter-config/src/render.rs` explain each role from its description and each section of the identities file in comments, as T018 checks

**Checkpoint**: New sites start with the default roles and one administrator

---

## Phase 5: User Story 3 - Validate policies before they take effect (Priority: P2)

**Goal**: `validate_policy_files`, `load_policy`, `whisper policy validate`, and policy in
`whisper validate`.

**Independent Test**: The default policy set passes; each defect in the catalogue fails with its
position and exit 78.

### Tests for User Story 3 ⚠️

- [x] T025 [P] [US3] Write `crates/application/tests/policy_validate.rs` with hand-built `SourceFile`s: each row of `data-model.md` Policy files (required, type, rule), every new problem code except the Cedar ones, a suggestion for a misspelled action, role, and setting, at most 50 problems per file, and a valid set giving the expected `PolicySet` (FR-016, FR-017, SC-002)
- [x] T026 [P] [US3] Write `crates/application/tests/policy_load.rs` with `FakeConfigurationFiles`, `FakePolicyEngine`, and `FakeMetrics`: missing `policy/` directory, unexpected files, unreadable files, TOML problems, engine problems, all or nothing, the fingerprint, and `POLICY_LOAD_DURATION` with `outcome`; plus a separate binary `policy_load_telemetry.rs` for the `whisper.policy.load` span (feature 04 lesson) (written as `policy_telemetry.rs`, which also checks the decision event)
- [x] T027 [P] [US3] Write `crates/application/tests/policy_docs.rs`: `docs/guide/policy.md` has a row for every action in `Action::ALL` and every field of both schemas, with matching types and defaults
- [x] T028 [P] [US3] Write `crates/whisper/tests/policy.rs`: `whisper policy validate` on a valid site (output and fingerprint), on each defect (exit 78, code, position), with `--format json`, with `--site`; and extend `crates/whisper/tests/validate.rs`: `whisper validate` lists policy files, prints the policy fingerprint, and fails on invalid policy (FR-019, FR-020)

### Implementation for User Story 3

- [x] T029 [US3] Implement `ROLES_SCHEMA`, `IDENTITIES_SCHEMA`, and `validate_policy_files` in `crates/application/src/policy/{schema,validate}.rs`, reusing the configuration walker and problem types; add the new `ProblemCode` variants
- [x] T030 [US3] Implement `load_policy` and `LoadedPolicy` in `crates/application/src/policy/load.rs` (`data-model.md` Load states; research R10)
- [x] T031 [US3] Add `whisper policy validate` in `crates/whisper/src/cli.rs` and `crates/whisper/src/policy.rs` (implemented in `validate.rs` as `Check::Policy`, which shares the reports), and load policy in `crates/whisper/src/validate.rs` (human and JSON output per contracts/whisper-cli.md)
- [x] T032 [US3] Write `docs/guide/policy.md`: where policy lives, both TOML kinds as tables, the action catalogue, the default role matrix, the Cedar schema and how Cedar files are evaluated, the new problem codes; link it from `docs/guide/configuration.md`

**Checkpoint**: Policy is validated by both commands and at load

---

## Phase 6: User Story 4 - Define custom roles and conditions (Priority: P3)

**Goal**: Custom TOML roles work; owners' `.cedar` files are checked and evaluated with `forbid`.

**Independent Test**: A custom role and a Cedar file validate and decide as written.

### Tests for User Story 4 ⚠️

- [x] T033 [P] [US4] Write `crates/adapter-policy/tests/cedar_files.rs`: a valid `.cedar` file is evaluated with the TOML-derived policies; `forbid` overrides a TOML grant and is named as the rule; `cedar-syntax` and `cedar-invalid` problems carry file, line, and column; files without `@id` are named `policy/<file>.cedar#<n>`; extension functions are refused; a Cedar `permit` for an extension or system identity outside its allowed actions is reported by validation and denied by `authorize` (FR-007, FR-009, FR-014a, SC-005)
- [x] T034 [P] [US4] Extend `crates/adapter-policy/tests/translate.rs` with custom roles: `includes` chains, `kinds` limited to pages, `statuses` limited to drafts (US4 scenarios 1–3)
- [x] T035 [P] [US4] Extend `crates/adapter-policy/tests/properties.rs`: the fingerprint ignores comments, formatting, and order in both TOML and Cedar files, and changes when any rule changes (FR-018, SC-004) (the TOML half is `crates/adapter-config/tests/policy_fingerprint.rs`, since one adapter may not depend on another)

### Implementation for User Story 4

- [x] T036 [US4] Implement Cedar file checking and canonical forms in `crates/adapter-policy/src/cedar_files.rs` (implemented in `compile.rs` and `evaluate.rs`) (research R7, R9) and wire them into `compile` and `canonical`

**Checkpoint**: All four stories work independently

---

## Phase 7: Polish & Cross-Cutting Concerns

- [x] T037 [P] Update `docs/contributing/engineering-standards.md` (`cedar-policy` dependency note, the `policy-engine` banned category, `adapter-policy` not yet in `admin-client-crates` and why), `docs/guide/configuration.md` (policy problem codes; link to `docs/guide/policy.md`), `CONTRIBUTING.md` and `README.md` (where policy lives), `docs/changelog.md`
- [x] T038 [P] Update arc42 per plan row 22: `05_building_block_view.md`, `06_runtime_view.md`, `08_crosscutting_concepts.md` (8.3, 8.9), `09_architecture_decisions.md` (index row and section AD-046), `11_risks_and_technical_debt.md` (TD-15), `12_glossary.md`
- [x] T039 Run `quickstart.md` sections 2–6 on macOS and record the results in `progress.md` Notes
- [x] T040 Run `cargo llvm-cov clean --workspace && cargo xtask check`; fix anything it finds until every guardrail passes with 100 % coverage

---

## Dependencies & Execution Order

- **Setup (T001–T002)** → **Foundational (T003–T009)** → user stories.
- **US1 (T010–T016)** first: the engine and `authorize`.
- **US2 (T017–T024)** needs US1 (`CedarEngine` for the matrix); T018 and T020 also need US3's validation (T029–T031), so run them after it or mark them blocked until then.
- **US3 (T025–T032)** needs Foundational; its process tests need US2's `init`.
- **US4 (T033–T036)** needs US1 and US3.
- **Polish (T037–T040)** last.

Within each story, tests are written first and fail before the implementation. Watching CI on the
pull request is not a task: the required checks are a condition for merging.

## Parallel Example: User Story 1

```text
T010 authorize tests ┐
T011 translate tests │
T012 invariants      ├─ in parallel (different files)
T013 properties      │
T014 timing          ┘
then T015 → T016
```

## Implementation Strategy

1. Setup and Foundational, then US1: the engine answers questions (MVP for later features).
2. US2 and US3 together: default roles, `init --admin`, validation, and both commands.
3. US4: custom roles and Cedar files.
4. Polish and the full guardrail run.
