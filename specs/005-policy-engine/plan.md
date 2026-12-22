# Implementation Plan: Identities, Roles, and Policy Engine

**Branch**: `005-policy-engine` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/005-policy-engine/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow. It is the WhisperCMS project override of the Spec Kit core template and follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Give every privileged action one place to be authorized, with an answer that names its rule.

- **Domain types:** `domain::policy` holds identities (`admin:`, `system:`, `extension:`), the
  closed action catalogue with the identity kinds each action allows, roles, grants with
  conditions, the validated `PolicySet`, questions, decisions, and the policy fingerprint.
- **Application:** `application::policy` declares the two TOML policy kinds (`roles`,
  `identities`) as schema data and validates them with feature 04's walker; `load_policy` loads
  `policy/` all or nothing; `authorize` enforces the constitution's rules (unknown, disabled,
  wrong kind of identity) before asking a new `PolicyEngine` port, so they hold whatever any policy
  says. `default_roles()` defines the WordPress-equivalent roles.
- **Cedar adapter:** a new `adapter-policy` implements `PolicyEngine` with `cedar-policy` 4.16. It
  translates the TOML-derived set into Cedar, checks the owner's `.cedar` files against a schema
  generated from the catalogue, and evaluates both together; `forbid` overrides `permit`.
- **Commands:** `whisper policy validate`; `whisper validate` also checks policy; `whisper init`
  requires `--admin` and writes commented default policy files.
- **Test support:** a fake engine and a `PolicyEngine` conformance suite in `testkit`; the role
  matrix (SC-001), invariant tests (SC-005), property tests (SC-004), and a timing test (SC-003).

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: `cedar-policy` 4.16 (default features off) in `adapter-policy`; `serde_json` (already in the workspace) in `adapter-policy` for request context and canonical forms. Domain and application gain no dependency. (Dependency Register)

**Storage**: Files only: `policy/*.toml` and `policy/*.cedar` in the site repository. No data store (Principle IV); durable decision records arrive with the operational store.

**Testing**: Contract tests in each crate's `tests/` and doctests (Principle XVI); 100 % coverage merged across platforms (Principle XVII); a `PolicyEngine` conformance suite run against the fake and `CedarEngine`; the extended `ConfigurationFiles` suite against its fake and `TomlFiles`; table-driven role-matrix tests; property tests for order and formatting independence; a timing test for SC-003; process tests for the three commands

**Target Platform**: `whisper`, `adapter-policy`: macOS, Windows, Linux. `domain`, `application`, `adapter-config` keep building for Android, iOS, iPadOS. `adapter-policy` does not yet (research R2; Complexity Tracking).

**Project Type**: domain (policy types), application (schemas, validation, use cases, port), new adapter `adapter-policy`, `adapter-config` (new port methods), testkit, binary (`whisper`)

**Performance Goals**: one decision under 10 µs on average and 100 µs at p99 for 1,000 identities and 50 roles; loading such a set under 100 ms (SC-003), measured by a timing test that checks these bounds in builds without debug assertions and ten times them in debug and coverage builds (research R1: 1.2 µs release, 6.8 µs debug); feature 10 adds benchmarks

**Constraints**: Offline only; decisions deterministic; problems never echo display names; policy loaded once per command, with the configuration; extension identities can never be allowed more than `proposal.submit`

**Scale/Scope**: 16 actions, 6 default roles, 1 system identity; later features add actions, kinds, and system identities

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety: every privileged action has one authorization point with default deny, attributed decisions, and constitution rules no policy can override. Performance bounded by SC-003 (probe: 1.2 µs per decision). No other effect. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `PolicyEngine` is generic with an associated `Compiled` type (static dispatch). The entity store is built once per policy set; each request adds only context (research R6). Timing test for SC-003; benchmarks start with feature 10. |
| 3 | Crates added or changed, circle of each, edges inward | I | `domain` (domain), `application` (→ domain), `adapter-config` (adapter → application, domain), new `adapter-policy` (adapter → application, domain), `testkit` (→ application, domain), `whisper` (binary → adapters, application, domain). All edges inward; `cedar-policy` is reachable only from `adapter-policy` and is added to the banned-core list as a policy-engine crate. |
| 4 | New `dyn` uses | II | None. |
| 5 | New dependencies | III | Dependency Register: `cedar-policy` (Apache-2.0, about 66 crates; `cargo deny check licenses advisories` with this repository's `deny.toml` passed on a probe crate). Any duplicate versions get `deny.toml` skips with reasons. |
| 6 | Data stores | IV | N/A: policy files in Git. |
| 7 | Extension write paths | V | Enforced: extension identities may only ever be allowed `proposal.submit`; `policy.change` and `proposal.decide` are admin only; checked in `authorize` before the engine and in validation (research R5). No write path is added. |
| 8 | No model on the request path | VI | Yes: no model code. |
| 9 | Trust boundaries and capabilities | IX | Implements IX.9: one policy check for every privileged action by system, admin, and extension identities, with every decision attributed. Policy files are untrusted input (bounded reads, UTF-8, no links, every value through a domain constructor; Cedar strictly validated). No network. |
| 10 | Content/configuration only through Git | X | Yes: policies are read only from `policy/` in the site repository, versioned, schema-checked, and changed only by commits; signer rules for who may change them arrive in 08. |
| 11 | Deterministic, no global mutable state | XI | Yes: decisions depend only on the policy set and question; determining rules are sorted (research R6); the fingerprint ignores order and formatting (R9). Loaded once per command. No globals. |
| 12 | Administration local-first | XII | Yes: offline. Evaluation on mobile waits for feature 41 (research R2), as no admin client exists before it. |
| 13 | Tracing, typed errors, containment | XIII | Span `whisper.policy.load`, histogram `whisper.policy.load.duration`, counter `whisper.policy.decisions`, `debug` event per decision with identifier, action, outcome, rule, and fingerprint (research R12). `thiserror` errors throughout. |
| 14 | New `unsafe` | XIV | None in workspace code. |
| 15 | Pure logic, no panics, documented | XV | Yes: catalogue, validation, translation, invariants, fingerprint, and rendering are pure; file I/O stays in `adapter-config` and `whisper`. |
| 16 | Contracts and their tests | XVI | `contracts/library-api.md`, `contracts/whisper-cli.md`. New port `PolicyEngine` with a `testkit` fake and conformance suite; `ConfigurationFiles` additions get conformance checks. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes: every reason is reached through `authorize` with both engines; Cedar errors through invalid files; `init` rollback of the policy files through the fake's failing steps. |
| 18 | Platforms and how each is built and tested | XVIII | Tests on macOS, Windows, Linux in CI. `domain`, `application`, `adapter-config` build for every mobile target. **`adapter-policy` does not (research R2) — see Complexity Tracking.** |
| 19 | Within core scope | Scope | Yes: Principle IX.9 requires the policy engine in the core. |
| 20 | Quality targets affected | Targets | Startup (policy load, SC-003), privileged-action cost (SC-003), determinism (SC-004), error transparency (SC-002), coverage. |
| 21 | Merge gates switched on / not applicable | Gates | **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds (unchanged set), dependency graph, allowlists, source rules, deny, audit, arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (10), index-rebuild equivalence (17), request-path invariants (18), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (`adapter-policy` in the crate structure; Security and Policy), 06 (startup step 3 validates policy), 08.3 and 08.9 (rewritten: identity kinds, catalogue, roles, invariants, Cedar), 09 (new AD-046 "Cedar evaluates policy; owners author TOML"), 11 (TD-15 Cedar on mobile), 12 (glossary: grant, role, decision, policy fingerprint, action catalogue). No diagram changes. |

## Spec amendments

None. Research confirmed the spec as approved; the mobile question (research R2) is a planning
decision recorded in Complexity Tracking.

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `IdentityKind`, `IdentityName`, `ExtensionId`, `SystemIdentity`, `IdentityId`, `DisplayName`, `RoleName`, `Action`, `ItemKind`, `Status`, `Condition`, `Grant`, `Role`, `AdminIdentity`, `ExtensionSelector`, `PolicySet`, `PolicyFingerprint`, `Resource`, `Question`, `RuleId`, `Reason`, `Decision` | domain | public types | data-model.md; errors name the rule, never the value |
| `ROLES_SCHEMA`, `IDENTITIES_SCHEMA`, `validate_policy_files`, `default_roles`, `POLICY_DIRECTORY` | application | public items | data-model.md, research R4, R8 |
| `load_policy`, `LoadedPolicy`, `authorize` | application | use cases | data-model.md Load states and Decision flow |
| `PolicyEngine`, `CedarSource`, `EngineVerdict` | application | port trait | Conformance suite in `testkit` |
| `ConfigurationFiles::{list, read_text, write_roles, write_identities}`, `Position::at` | application | port additions | Conformance additions |
| `POLICY_LOAD_DURATION`, `POLICY_DECISIONS` | application | catalogue entries | research R12 |
| `CedarEngine`, `CedarPolicies`, `cedar_schema` | adapter-policy | adapter | research R1, R6, R7 |
| `render_roles`, `render_identities` | adapter-config | public fn | commented starter policy |
| `FakePolicyEngine`, `conformance::policy_engine` | testkit | fake / conformance | port behavior |
| `whisper policy validate`, `whisper validate` additions, `whisper init --admin` | whisper | CLI | `contracts/whisper-cli.md` |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `cedar-policy` 4.16 (default features off) | adapter-policy | Evaluate and validate policies | Cedar project (open source, formally verified core semantics); Apache-2.0; no advisories at planning time; pure Rust except `psm` (assembly via `stacker`, research R2); about 66 crates |
| `serde_json` 1 | adapter-policy | Request context; canonical policy JSON for the fingerprint | already a workspace dependency (whisper) |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| — | — | — | — |

No `dyn` and no `unsafe` in workspace code.

## Project Structure

### Documentation (this feature)

```text
specs/005-policy-engine/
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
│   ├── src/policy.rs, src/policy/{identity,action,role,set,decision,fingerprint}.rs
│   └── tests/policy.rs
├── application/
│   ├── src/policy.rs, src/policy/{schema,validate,load,authorize,defaults,ports}.rs
│   ├── src/configuration/{document,ports,init}.rs   # Position::at; port additions; init writes policy
│   ├── src/telemetry/catalogue.rs                  # + POLICY_LOAD_DURATION, POLICY_DECISIONS
│   └── tests/policy_validate.rs, policy_load.rs, authorize.rs, policy_docs.rs, init.rs
├── adapter-config/
│   ├── src/files.rs (list, read_text, write_roles, write_identities), src/render.rs
│   └── tests/files.rs, render.rs, conformance.rs
├── adapter-policy/                                  # new adapter crate
│   ├── Cargo.toml
│   ├── src/lib.rs, translate.rs, schema.rs, cedar_files.rs, evaluate.rs
│   └── tests/translate.rs, role_matrix.rs, cedar_files.rs, invariants.rs, properties.rs, timing.rs, conformance.rs
├── testkit/
│   ├── src/fakes/policy_engine.rs, src/conformance/policy_engine.rs (+ configuration_files additions)
│   └── tests/policy_conformance.rs
├── xtask/banned-core-crates.toml                    # + policy-engine category: cedar-policy
└── whisper/
    ├── src/cli.rs (policy validate, --admin), src/policy.rs, src/validate.rs, src/init.rs
    └── tests/policy.rs, validate.rs, init.rs
docs/
├── policy.md                                        # new: catalogue, TOML kinds, roles, Cedar schema
├── configuration.md                                 # link to policy.md; problem codes
├── observability.md                                 # catalogue rows
├── engineering-standards.md                         # dependency notes; adapter-policy and mobile
└── arc42/05, 06, 08, 09, 11, 12
Cargo.toml, deny.toml
```

**Structure Decision**: One new adapter crate, `adapter-policy`, implementing the new
`PolicyEngine` port; `whisper → adapter-policy`. Everything except evaluation lives in `domain` and
`application` so that it builds on every platform and the constitution's rules do not depend on
the adapter.

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|-----------|------------|--------------------------------------|
| Principle XVIII.5: `adapter-policy` will run in admin clients but does not build for the mobile targets in the `mobile` guardrail, which builds without platform SDKs (research R2) | The user chose Cedar as the evaluator; `cedar-policy` needs `stacker`/`psm`, which compiles assembly with the target's C toolchain. No admin client exists before feature 41, which sets up mobile CI and can provide the SDKs; until then nothing on mobile evaluates policy. Everything else about policy (catalogue, validation, invariants, fingerprint) stays mobile-buildable in `domain` and `application`. Tracked as TD-15. | Requiring Xcode and the Android NDK in the `mobile` guardrail now breaks it on any machine without them, including this one; forking Cedar to drop `stacker` leaves us maintaining a fork; a second, non-Cedar evaluator for mobile could disagree with the authority. |
