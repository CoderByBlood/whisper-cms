---

description: "Task list template for feature implementation (WhisperCMS override)"
---

# Tasks: [FEATURE NAME]

**Input**: Design documents from `/specs/[###-feature-name]/`

**Prerequisites**: plan.md (required), spec.md (required for user stories), research.md, data-model.md, contracts/

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every public trait and public function signature, and 100 % coverage reached only through those tests. Every user story MUST include its contract test tasks, written before the implementation tasks. Test tasks are never optional in this project, whether or not the spec asks for them.

**Organization**: Tasks are grouped by user story to enable independent implementation and testing of each story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (e.g., US1, US2, US3)
- Include exact file paths in descriptions

## Path Conventions

- Workspace crates live under `crates/` and are layered per Principle I: `domain` → `application` → `adapter-*` → binaries. Shared port fakes and conformance suites live in `crates/testkit/`, a dev-dependency only.
- Tools, lints, and CI configuration follow `docs/contributing/engineering-standards.md`.
- Source: `crates/[crate]/src/`
- Tests: `crates/[crate]/tests/` (contract tests) and doctests on public items. `#[cfg(test)]` modules inside `src/` are not allowed (Principle XVI.5).
- Paths shown below are examples; use the crates named in plan.md.

<!--
  ============================================================================
  IMPORTANT: The tasks below are SAMPLE TASKS for illustration purposes only.

  The /speckit-tasks command MUST replace these with actual tasks based on:
  - User stories from spec.md (with their priorities P1, P2, P3...)
  - Feature requirements and the Contracts table from plan.md
  - Entities from data-model.md
  - Contracts from contracts/

  Tasks MUST be organized by user story so each story can be:
  - Implemented independently
  - Tested independently through its contracts
  - Delivered as an MVP increment

  DO NOT keep these sample tasks in the generated tasks.md file.
  ============================================================================
-->

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Crate scaffolding and guardrails for this feature

- [ ] T001 Create or extend crates named in plan.md under `crates/`, inheriting the workspace lint table (`[lints] workspace = true`; see `docs/contributing/engineering-standards.md`)
- [ ] T002 Register new dependency edges in the allowed list for the dependency-graph test (Principle I)
- [ ] T003 [P] Add new dependencies with `cargo-deny` passing (Principle III)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Domain types and ports that MUST be complete before ANY user story can be implemented

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

Examples of foundational tasks (adjust based on plan.md):

- [ ] T004 [P] Define validated domain types (newtypes, enums) in `crates/domain/src/[module].rs`
- [ ] T005 [P] Contract tests for the domain types' public API in `crates/domain/tests/[module].rs`
- [ ] T006 Define port trait(s) in `crates/application/src/ports/[port].rs` with documented contracts
- [ ] T007 Write the port conformance suite in `crates/testkit/src/conformance/[port].rs` and an in-memory fake in `crates/testkit/src/fakes/[port].rs`, with `crates/testkit/tests/[port].rs` running the suite against the fake
- [ ] T008 Add tracing spans and typed errors for new paths (Principle XIII)

**Checkpoint**: Foundation ready - user story implementation can now begin in parallel

---

## Phase 3: User Story 1 - [Title] (Priority: P1) 🎯 MVP

**Goal**: [Brief description of what this story delivers]

**Independent Test**: [How to verify this story works on its own, through its contracts]

### Contract tests for User Story 1 (MANDATORY) ⚠️

> **NOTE: Write these tests FIRST, through public contracts only, and ensure they FAIL before implementation**

- [ ] T010 [P] [US1] Contract tests for [use case] in `crates/application/tests/[use_case].rs` using port fakes
- [ ] T011 [P] [US1] Conformance suite run against [adapter] in `crates/adapter-[concern]/tests/[port].rs`
- [ ] T012 [P] [US1] CLI/HTTP contract test for [behavior] in `crates/[binary]/tests/[name].rs`

### Implementation for User Story 1

- [ ] T013 [P] [US1] Implement [domain rule] as pure functions in `crates/domain/src/[module].rs`
- [ ] T014 [US1] Implement [use case] in `crates/application/src/[use_case].rs` (depends on T013)
- [ ] T015 [US1] Implement [port] in `crates/adapter-[concern]/src/[file].rs`
- [ ] T016 [US1] Wire the adapter in the composition root `crates/[binary]/src/main.rs`
- [ ] T017 [US1] Remove any code not reachable through the story's contracts (Principle XVII.2)

**Checkpoint**: At this point, User Story 1 should be fully functional and testable independently

---

## Phase 4: User Story 2 - [Title] (Priority: P2)

**Goal**: [Brief description of what this story delivers]

**Independent Test**: [How to verify this story works on its own, through its contracts]

### Contract tests for User Story 2 (MANDATORY) ⚠️

- [ ] T018 [P] [US2] Contract tests for [use case] in `crates/application/tests/[use_case].rs`
- [ ] T019 [P] [US2] CLI/HTTP contract test for [behavior] in `crates/[binary]/tests/[name].rs`

### Implementation for User Story 2

- [ ] T020 [P] [US2] Implement [domain rule] in `crates/domain/src/[module].rs`
- [ ] T021 [US2] Implement [use case] in `crates/application/src/[use_case].rs`
- [ ] T022 [US2] Integrate with User Story 1 through its public contracts only (if needed)

**Checkpoint**: At this point, User Stories 1 AND 2 should both work independently

---

[Add more user story phases as needed, following the same pattern]

---

## Phase N: Verification & Cross-Cutting Concerns

**Purpose**: Constitution gates that apply across all stories

- [ ] TXXX Merged coverage is 100 % of lines, regions, and functions with no exclusions (Principle XVII)
- [ ] TXXX [P] CI platform matrix builds and tests every changed component on each platform it runs on (Principle XVIII)
- [ ] TXXX [P] `cargo fmt --check`, `cargo clippy` under the workspace lint table, `cargo-deny`, `cargo-audit` pass
- [ ] TXXX [P] `dyn` and `unsafe` allowlist checks pass; Miri passes on allowlisted `unsafe` crates
- [ ] TXXX Benchmarks show no unexplained regression; zero-cost evidence recorded (Principle VIII)
- [ ] TXXX [P] Update the affected `docs/arc42/` sections
- [ ] TXXX Run quickstart.md validation

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: No dependencies - can start immediately
- **Foundational (Phase 2)**: Depends on Setup completion - BLOCKS all user stories
- **User Stories (Phase 3+)**: All depend on Foundational phase completion
  - User stories can then proceed in parallel (if staffed)
  - Or sequentially in priority order (P1 → P2 → P3)
- **Verification (Final Phase)**: Depends on all desired user stories being complete

### User Story Dependencies

- **User Story 1 (P1)**: Can start after Foundational (Phase 2) - No dependencies on other stories
- **User Story 2 (P2)**: Can start after Foundational (Phase 2) - May integrate with US1 through its contracts but must be independently testable
- **User Story 3 (P3)**: Can start after Foundational (Phase 2) - May integrate with US1/US2 through their contracts but must be independently testable

### Within Each User Story

- Contract tests MUST be written and FAIL before implementation
- Domain before application before adapters before composition root (inward-first, Principle I)
- Core implementation before integration
- Story complete before moving to next priority

### Parallel Opportunities

- All Setup tasks marked [P] can run in parallel
- All Foundational tasks marked [P] can run in parallel (within Phase 2)
- Once Foundational phase completes, all user stories can start in parallel (if team capacity allows)
- All contract tests for a user story marked [P] can run in parallel
- Different user stories can be worked on in parallel by different team members

---

## Parallel Example: User Story 1

```bash
# Launch all contract tests for User Story 1 together:
Task: "Contract tests for [use case] in crates/application/tests/[use_case].rs"
Task: "Conformance suite run against [adapter] in crates/adapter-[concern]/tests/[port].rs"

# Launch independent domain work together:
Task: "Implement [domain rule] in crates/domain/src/[module].rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Complete Phase 1: Setup
2. Complete Phase 2: Foundational (CRITICAL - blocks all stories)
3. Complete Phase 3: User Story 1
4. **STOP and VALIDATE**: Run User Story 1's contract tests and coverage independently
5. Deploy/demo if ready

### Incremental Delivery

1. Complete Setup + Foundational → Foundation ready
2. Add User Story 1 → Test independently → Deploy/Demo (MVP!)
3. Add User Story 2 → Test independently → Deploy/Demo
4. Add User Story 3 → Test independently → Deploy/Demo
5. Each story adds value without breaking previous stories' contracts

### Parallel Team Strategy

With multiple developers:

1. Team completes Setup + Foundational together
2. Once Foundational is done:
   - Developer A: User Story 1
   - Developer B: User Story 2
   - Developer C: User Story 3
3. Stories complete and integrate independently through contracts

---

## Notes

- [P] tasks = different files, no dependencies
- [Story] label maps task to specific user story for traceability
- Each user story should be independently completable and testable through its contracts
- Verify contract tests fail before implementing
- Tests never reference private items; a refactor that keeps contracts intact must not change tests
- Commit after each task or logical group
- Stop at any checkpoint to validate story independently
- Avoid: vague tasks, same file conflicts, cross-story dependencies that break independence
