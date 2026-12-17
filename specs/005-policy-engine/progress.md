# Progress: 05. Identities, roles, and policy engine

Branch: `005-policy-engine`

- [x] specify — 2026-12-17: spec.md written; quality checklist passes except three clarifications (policy form, denials, first administrator)
- [x] clarify — 2026-12-17: 3 questions answered: TOML roles translated to Cedar, with Cedar files allowed directly and the Cedar evaluator as the authority; grants only in TOML; `whisper init` requires `--admin`
- [x] spec approved by the user — 2026-12-17, with `forbid` rules allowed in Cedar files supplied directly (TOML stays grants only)
- [x] plan — 2026-12-17: plan.md, research.md (R1–R12), data-model.md, contracts/ (library-api, whisper-cli), quickstart.md; Constitution Check answered, row 18 (XVIII.5, Cedar not building for mobile without SDKs) justified in Complexity Tracking; no spec amendments
- [x] plan approved by the user — 2026-12-17, as written: `adapter-policy` desktop-only until feature 41 (TD-15)
- [x] tasks — 2026-12-17: 40 tasks (T001–T040) by story US1–US4; contract tests before each implementation; new port `PolicyEngine` has a testkit fake and conformance suite, and the `ConfigurationFiles` additions extend its suite; no CI-watching task
- [x] analyze — 2026-12-17: fixed 2 HIGH (spec said the `--admin` identity is the only identity, though `init` also assigns the server and every extension: now "only admin identity"; T014 checked release-build timings in debug and coverage builds, where Cedar is about six times slower: now SC-003's bounds without debug assertions and ten times them otherwise, confirmed in release by the quickstart), 2 MEDIUM (T014 uses the 99th percentile; rendering moved into T006 so the extended conformance suite can pass), and 1 LOW (unknown actions cannot be expressed); rerun: no CRITICAL or HIGH
- [x] implement — 2026-12-17: T001–T040 done; deviations from the design documents listed under Notes and recorded in research.md, data-model.md, contracts/library-api.md, and tasks.md
- [x] gates verified — 2026-12-17: `cargo llvm-cov clean --workspace && cargo xtask check` on macOS: toolchain, fmt, clippy, tests, doctests, coverage (100 % of lines, regions, and functions), mobile, dependency-graph, allowlist, source-rules, deny, and audit pass; miri not applicable (no `unsafe`). The required CI checks enforce them on Linux, macOS, and Windows before merge

## Notes

### Quickstart on macOS (T039) — 2026-12-17

- Section 2: `init` without `--admin` exits 2 and creates nothing; with `--admin ana` it prints
  the `created policy … (administrator admin:ana)` line, `roles.toml` explains each role, and
  `identities.toml` holds `admins.ana` as the only admin. `validate` and `policy validate` exit 0
  with the same policy fingerprint.
- Section 3: `role-cycle`, `unknown-action` (with "did you mean `content.publish`?"), and
  `forbidden-grant`, each with file, line, and column; exit 78. The first run reported only
  `unknown-action`, because the set-wide rules waited for every file to be valid, which fell short
  of FR-016 ("every independent problem"). Fixed in `validate_policy_files`: cycles, forbidden
  grants, and duplicates are reported with per-file problems, since unread parts can only hide
  them; unknown roles and a missing administrator, which unread parts could cause, still wait.
  Tested in `crates/application/tests/policy_validate.rs`.
- Section 4: `no-administrator`, exit 78.
- Section 5: a `forbid` file validates with a different fingerprint; a misspelled action gives
  `cedar-invalid` at 2:29, exit 78. The `forbid` overriding a grant is tested in
  `crates/adapter-policy/tests/cedar_files.rs`.
- Section 6: reversing the roles and adding comments and blank lines keeps the fingerprint.
- Section 7: `cargo test --release -p adapter-policy --test timing` passes at SC-003's bounds
  (measured while tuning: compile 19 ms, average 2.45 µs, 99th percentile 5.7 µs; debug 92 ms,
  18.5 µs, 45 µs).

### Deviations from the design documents

Recorded in research.md (R1, R6, R7, R8), data-model.md, contracts/library-api.md, and tasks.md:

- Rule ids are content-based (`<source>#<role>:<action>[own,kinds=…,statuses=…]`), not indexed,
  so reordering grants does not change them; generated policies carry no `@id`.
- `ItemKind` gains `media`; the Editor's and Administrator's content grants are limited to posts
  and pages, and the Author's `media.delete` to their own media (found by the role matrix test).
- Cedar evaluation is sliced per role set and per action to meet SC-003; the timing test uses a
  representative shape (50 roles in chains of 5, 3 grants each).
- Cedar extension functions are refused by walking each policy's JSON form, since Cedar accepts
  them with their features off.
- Signatures: `validate_policy_files(directory, files)`, `write_identities(path, &Identities)`,
  `NewSite::identities`, `Decision` accessors, `Role::defined_in` and `Role::rule`,
  `InvalidValue::{DuplicateRole, DuplicateIdentity}`, `Invalid::summary`.
- File names: Cedar checking is in `compile.rs` and `evaluate.rs`; `policy validate` is in
  `whisper/src/validate.rs`; the span test is `policy_telemetry.rs`; the TOML fingerprint
  property is in `adapter-config/tests/policy_fingerprint.rs`, since adapters may not depend on
  each other.
