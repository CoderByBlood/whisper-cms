# Feature Specification: Workspace Skeleton and Local Guardrails

**Feature Branch**: `001-workspace-guardrails`

**Created**: 2026-12-16

**Status**: Draft

**Input**: User description: "Feature 01. Workspace skeleton and local guardrails — Create the Cargo
workspace with the `domain`, `application`, and `testkit` crates and the `whisper` binary
(composition root) with a command-line entry point that later features extend. Pin the toolchain
and add the guardrails the constitution requires from the start, configured as
`docs/contributing/engineering-standards.md` describes, so that every one of them runs locally with a single
command: the workspace lint table, with panicking constructs allowed only in `#[test]` functions,
and formatting checks; the dependency-graph test, which fails on any disallowed dependency edge and
on I/O crates in `domain` and `application`; the `dyn` and `unsafe` allowlist checks against
`allowlist.toml`; dependency policy (advisories, licences, bans, duplicates) and the dependency
audit; the 100 % coverage check with no exclusions, and checks that fail on `#[cfg(test)]` modules
in `src/` and on target-specific `cfg` in `domain` and `application`. Every later feature lands
inside these guardrails. (I, II, III, XIV, XV, XVI, XVII, XVIII)"

## User Scenarios & Testing *(mandatory)*

The users of this feature are **contributors**: the people and coding agents who build every later
WhisperCMS feature. The feature gives them a working project skeleton and one local check that
tells them, before they open a pull request, whether their change obeys the constitution.

### User Story 1 - Build the skeleton and pass the full local check (Priority: P1)

A contributor clones the repository on macOS, Windows, or Linux, builds it, runs the `whisper`
command, and runs the single local check. On an unmodified checkout every guardrail runs and
passes, and the result clearly says so.

**Why this priority**: Every later feature starts from this skeleton and must pass this check.
Without it nothing else can be built or verified.

**Independent Test**: On a fresh clone with the pinned toolchain, build the project, run `whisper`
with `--help` and `--version`, and run the local check; all succeed, and the check lists every
guardrail it ran as passed.

**Acceptance Scenarios**:

1. **Given** a fresh clone on a supported desktop platform, **When** the contributor builds the
   project, **Then** the build uses the pinned toolchain release automatically and succeeds without
   warnings.
2. **Given** a built project, **When** the contributor runs `whisper --help`, **Then** it prints
   usage information and exits successfully; `whisper --version` prints the product version.
3. **Given** a built project, **When** the contributor runs `whisper` with an unknown command or
   option, **Then** it prints an actionable error and exits with a failure status.
4. **Given** an unmodified checkout, **When** the contributor runs the local check, **Then** every
   guardrail in this specification runs, each is reported by name as passed, and the check exits
   successfully.

---

### User Story 2 - Architecture violations are caught (Priority: P2)

A contributor makes a change that breaks the architecture rules: a dependency that points outward,
an I/O or framework crate reachable from the core, a test module inside implementation code,
target-specific code in the core, or an unreviewed `dyn` or `unsafe` use. The local check fails
and says which rule was broken and where.

**Why this priority**: The architecture rules (Principles I, II, XIV, XVI, XVIII) are the hardest
to repair once violated, so they must be caught from the first line of code.

**Independent Test**: Introduce each violation listed in the acceptance scenarios into a scratch
copy of the skeleton, one at a time; the local check fails for each, naming the rule and the
location, and passes again once the violation is removed.

**Acceptance Scenarios**:

1. **Given** the skeleton, **When** `domain` gains a dependency on any workspace crate, or
   `application` on any workspace crate other than `domain`, **Then** the check fails naming the
   disallowed edge.
2. **Given** the skeleton, **When** any crate other than a test-only use depends on `testkit`,
   **Then** the check fails naming the disallowed edge.
3. **Given** the skeleton, **When** `domain` or `application` depends, directly or transitively, on
   a crate on the I/O, async-runtime, framework, or storage-engine list, **Then** the check fails
   naming the crate and the path by which it is reached.
4. **Given** the skeleton, **When** a test module is added inside a crate's implementation sources,
   **Then** the check fails naming the file.
5. **Given** the skeleton, **When** target-specific conditional code is added to `domain` or
   `application`, **Then** the check fails naming the file and line.
6. **Given** the skeleton, **When** a `dyn` or `unsafe` use is added without a matching allowlist
   entry, **Then** the check fails naming the location; **When** an allowlist entry no longer
   matches any code, **Then** the check fails naming the stale entry.

---

### User Story 3 - Code-quality violations are caught (Priority: P3)

A contributor writes code that panics instead of returning an error, leaves a public item
undocumented, suppresses a lint without a reason, or leaves code unformatted. The local check fails
with the rule and location. Inside `#[test]` functions, asserting with panicking constructs is
allowed.

**Why this priority**: These rules (Principles XIV and XV) keep code total, documented, and
consistent, and are cheap to fix when caught immediately.

**Independent Test**: Introduce each violation below into a scratch copy, one at a time; the check
fails for each. Add an `unwrap` inside a `#[test]` function; the check still passes.

**Acceptance Scenarios**:

1. **Given** the skeleton, **When** non-test code uses `unwrap`, `expect`, `panic!`,
   `unreachable!`, `todo!`, `unimplemented!`, or unchecked indexing, **Then** the check fails.
2. **Given** the skeleton, **When** a `#[test]` function uses `unwrap`, `expect`, `panic!`, or
   indexing, **Then** the check passes; **When** a test helper that is not a `#[test]` function
   uses them, **Then** the check fails.
3. **Given** the skeleton, **When** a public item has no documentation, **Then** the check fails.
4. **Given** the skeleton, **When** a lint is suppressed without a stated reason, or `unsafe` code
   appears in a crate not on the allowlist, **Then** the check fails.
5. **Given** the skeleton, **When** a file is not formatted to the project's formatting rules,
   **Then** the check fails naming the file.

---

### User Story 4 - Dependency policy violations are caught (Priority: P4)

A contributor adds a third-party dependency that has a known vulnerability, a licence outside the
allowlist, an unpinned or unreviewed source, or that introduces a duplicate version. The local
check fails and names the dependency and the policy it breaks.

**Why this priority**: Supply-chain risk (Principle III, R-06) grows with every dependency; the
policy must exist before the first dependency is added.

**Independent Test**: In a scratch copy, add a dependency with a disallowed licence, then one with
a known advisory, then a wildcard version requirement; the check fails for each with the reason.

**Acceptance Scenarios**:

1. **Given** the skeleton, **When** a dependency with a licence outside the allowlist is added,
   **Then** the check fails naming the crate and its licence.
2. **Given** the skeleton, **When** a dependency affected by a known security advisory, or marked
   unmaintained, is added without a recorded, dated exception, **Then** the check fails naming the
   advisory.
3. **Given** the skeleton, **When** a dependency uses a wildcard version or an unreviewed source,
   or two versions of the same crate are introduced without a recorded exception, **Then** the
   check fails.

---

### User Story 5 - Incomplete coverage is caught (Priority: P5)

A contributor adds code that no test reaches, or tries to exclude code from coverage. The local
check fails and reports what is uncovered.

**Why this priority**: Principle XVII requires 100 % coverage through contracts from the first
change; the skeleton's own code is the first code it measures.

**Independent Test**: In a scratch copy, add a public function with no test; the check fails and
names it. Add a coverage-exclusion attribute or ignore pattern; the check fails. Remove both; the
check passes.

**Acceptance Scenarios**:

1. **Given** the skeleton, **When** any line, region, or function of workspace code is not reached
   by a test, **Then** the check fails and reports the uncovered locations and the measured
   percentages.
2. **Given** the skeleton, **When** a coverage-exclusion attribute, ignore pattern, or excluded file
   is added, **Then** the check fails naming it.
3. **Given** the skeleton, **When** the check runs, **Then** the skeleton's own code (including
   the `whisper` entry point and the `xtask` guardrails) is covered at 100 % by contract tests.

---

### Edge Cases

- **Wrong toolchain installed**: the pinned release is selected or installed automatically; if it
  cannot be, the build stops with a message naming the required release.
- **Verification tool missing**: if a tool the local check needs is not installed, the check fails
  immediately, names the tool, and says how to install it, instead of skipping that guardrail.
- **No network**: guardrails that need a current advisory database report that it could not be
  updated and fail, rather than silently passing on stale data. All other guardrails run offline.
- **Several violations at once**: the check runs every guardrail and reports all failures, not only
  the first, then exits with a failure status.
- **Allowlisted `unsafe` crate exists**: none exists in this feature; the guardrail that checks
  allowlisted `unsafe` crates for undefined behavior reports "not applicable" until one does.
- **Test helpers in `tests/`**: helpers that are not `#[test]` functions follow the full lint rules
  and must assert or return errors instead of panicking.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The repository MUST define one workspace containing exactly the crates of the engineering
  standards' layout table: at first `domain`, `application`, `testkit`, the `whisper` binary, and
  `xtask`, a development-tooling crate that provides the single local command and is never part of a
  shipped binary (later features added one `adapter-*` crate for each external concern, since
  2026-12-16, and the extension SDK, on 2026-12-21 by feature 24).
- **FR-002**: The toolchain MUST be pinned to one stable release, as described in the engineering
  standards, and selected automatically when building in the repository.
- **FR-003**: The `whisper` binary MUST provide a command-line entry point with `--help` and
  `--version`, structured so that later features add subcommands without changing existing ones.
  Unknown commands and options MUST produce an actionable error and a failure exit status.
- **FR-004**: Every crate MUST inherit one workspace lint configuration that enforces the rules of
  Principles XIV and XV as listed in the engineering standards, with panicking constructs allowed
  only inside `#[test]` functions.
- **FR-005**: A dependency-graph test MUST fail on any dependency edge not allowed by Principle I
  and the engineering standards' layout table, including any non-dev-dependency on `testkit`.
- **FR-006**: The dependency-graph test MUST fail when `domain` or `application` can reach, directly
  or transitively, a crate on a maintained list of I/O, async-runtime, framework, and
  storage-engine crates, and MUST name the path by which it is reached.
- **FR-007**: An allowlist file MUST record every reviewed `dyn` and `unsafe` use in the format the
  engineering standards define. A check MUST fail on any unlisted use and on any stale entry. The
  allowlist starts empty.
- **FR-008**: A dependency policy MUST check advisories, licences (the allowlist in the engineering
  standards), bans (wildcards, unreviewed sources), and duplicate versions, and a dependency audit
  MUST check for known vulnerabilities.
- **FR-009**: A coverage check MUST measure lines, regions, and functions of all workspace code and
  fail below 100 % on any of them.
- **FR-010**: Checks MUST fail on coverage-exclusion attributes or ignore patterns, on test modules
  inside implementation sources, and, in `domain` and `application`, on target-specific conditional
  code and on state that changes behind a shared reference (the latter since 2026-12-27, AD-159).
- **FR-011**: A formatting check MUST fail on any file not formatted to the project's rules.
- **FR-012**: One local command MUST run every guardrail above, report each by name as passed,
  failed, or not applicable, continue after a failure so that all failures are reported, and exit
  with a failure status if any guardrail fails.
- **FR-013**: `testkit` MUST exist with the module structure the engineering standards describe
  (fakes and conformance suites), so later features add fakes and suites without restructuring it.
  Its tests arrive with its first fake and conformance suite.
- **FR-014**: The local command MUST be the same entry point continuous integration will call
  (feature 02), so local and CI results agree.
- **FR-015**: Contributor documentation MUST explain how to install the required tools and run the
  local check.

### Key Entities

- **Crate layout**: the crates and the dependency edges allowed between them.
- **Banned core dependency list**: the crates that must never be reachable from `domain` or
  `application`, kept next to the dependency-graph test.
- **Allowlist**: reviewed `dyn` and `unsafe` uses, each with its location, reason, and approving
  plan.
- **Dependency policy**: allowed licences, banned sources, duplicate exceptions, and advisory
  exceptions with expiry dates.
- **Guardrail result**: each guardrail's name and outcome (passed, failed, not applicable) with the
  details of any failure.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a fresh clone of an unmodified checkout, a contributor with the documented tools
  installed builds the project and gets a passing local check by following the documentation alone.
  This feature verifies it on the development platform and keeps the check portable (no
  platform-specific paths or shell commands); feature 02's CI matrix verifies it on each of macOS,
  Windows, and Linux.
- **SC-002**: Each of the violations listed in User Stories 2–5 (at least 20 distinct cases) makes
  the local check fail, and every failure message names the broken rule and its location.
- **SC-003**: Removing a violation makes the check pass again, with no other change needed.
- **SC-004**: The skeleton's own code is covered at 100 % of lines, regions, and functions, with no
  exclusions.
- **SC-005**: The fast local checks that the engineering standards describe (*Local check*) complete
  in about ten minutes on a typical developer machine after the first build (changed on 2026-12-27
  from under 5 minutes for the full check, as features added tests, timing tests, and benchmarks; CI
  runs every guardrail).
- **SC-006**: No guardrail is ever silently skipped: every run reports every guardrail by name.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety and DX — enforces the Safety rules (safe Rust, contained
  dependencies, architecture boundaries) from the first change, and gives contributors fast,
  precise feedback. No effect on higher priorities.
- **Platforms**: The workspace and local check run on macOS, Windows, and Linux. Building the crates
  used by admin clients for Android, iOS, and iPadOS, and the cross-platform coverage merge, are
  added by continuous integration in feature 02.
- **Core or extension**: Core project infrastructure; not on the out-of-core-scope list.
- **Offline behavior**: Every guardrail runs offline except the advisory database update, which
  fails visibly when it cannot reach the network (see Edge Cases).
- **Extensions, agents, and models**: N/A. No requests are served, so no model can be on the request
  path.
- **Quality targets affected**: Unsafe code (0 outside allowlisted crates), coverage (100 %), and
  dependency hygiene, all enforced from this feature on.

## Assumptions

- Contributors use a desktop platform (macOS, Windows, or Linux); mobile target builds, the CI
  platform matrix, merged coverage, Miri jobs, and scheduled mutation testing belong to feature 02.
- Since no `unsafe` crate is allowlisted, the undefined-behavior check is reported as not
  applicable; it becomes applicable when the first allowlist entry is added.
- The merge gates for benchmarks, the index-rebuild test, request-path invariants, and the
  model-disabled suite are not applicable yet and are switched on by features 10, 17, 18, and 68.
- `domain` and `application` start with only what the skeleton needs to be compiled, documented,
  and covered; no domain entities or ports are added by this feature.
- The exact tools are those named in `docs/contributing/engineering-standards.md`; the plan may refine that file
  where a tool turns out not to fit, without weakening any rule.
- Installing the required tools is the contributor's responsibility, guided by the documentation.
