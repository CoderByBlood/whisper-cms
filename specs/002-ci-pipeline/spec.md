# Feature Specification: Continuous Integration Pipeline

**Feature Branch**: `002-ci-pipeline`

**Created**: 2026-12-16

**Status**: Draft

**Input**: User description: "Feature 02. Continuous integration pipeline — Run the guardrails from
01 in GitHub Actions on every pull request, calling the same local command, and make each one a
required check on `main`: build and test every crate on macOS, Windows, and Linux, and merge their
coverage before the 100 % threshold is checked; build the crates used by admin clients for Android,
iOS, and iPadOS (their tests start running on those platforms in 41); Miri on any allowlisted
`unsafe` crate; scheduled mutation testing and dependency audits against `main`. It also proves
that the local check passes on a fresh clone on each desktop platform (feature 01's SC-001).
(XVI, XVII, XVIII)"

## User Scenarios & Testing *(mandatory)*

The users of this feature are **contributors**, who open pull requests, and **maintainers**, who
merge them into `main`. The feature makes every merge gate of the constitution an automatic,
required check, so a pull request cannot reach `main` unless the guardrails pass on every
supported platform.

### User Story 1 - Every pull request is checked on every desktop platform (Priority: P1)

A contributor opens or updates a pull request. Without doing anything else, they see the result of
the same guardrails they ran locally, on fresh checkouts on macOS, Windows, and Linux, each
reported as its own check with the same guardrail names and messages as the local command.

**Why this priority**: This is what makes the merge gates real instead of a promise: nothing that
breaks a guardrail on any desktop platform can go unnoticed. It also verifies feature 01's SC-001
(the local check passes on a fresh clone of each desktop platform).

**Independent Test**: Open a pull request from an unmodified branch: every check on every desktop
platform passes. Open one that breaks a guardrail (for example, a misformatted file): the matching
check fails and its log names the rule and location.

**Acceptance Scenarios**:

1. **Given** a pull request against `main`, **When** it is opened or a commit is pushed to it,
   **Then** the checks start automatically and run the local check command on fresh checkouts of
   macOS, Windows, and Linux.
2. **Given** an unmodified branch, **When** the checks finish, **Then** every check passes on every
   desktop platform.
3. **Given** a change that breaks any guardrail, **When** the checks finish, **Then** the check that
   runs that guardrail fails, and its log shows the same guardrail name, rule, and location the
   local command shows.
4. **Given** a test that fails on only one platform, **When** the checks finish, **Then** that
   platform's check fails and names the failing test, and the other platforms still report their
   own results.
5. **Given** a new commit pushed while checks are still running for the previous one, **When** the
   new run starts, **Then** the outdated run is cancelled.

---

### User Story 2 - Coverage is merged across platforms before the threshold is checked (Priority: P2)

Tests run on each desktop platform, and their coverage is combined into one measurement. The pull
request fails if the combined coverage of lines, regions, or functions is below 100 %, and the
failure lists the uncovered locations.

**Why this priority**: Principle XVII.4 requires platform-specific code to be covered on its own
platform, which only a merged measurement can check. Until platform-specific code exists the merge
gives the same result as any single platform, so this ranks after the basic matrix.

**Independent Test**: On a branch with an untested public function, the coverage check fails and
names the function's file and lines. With the function tested, it passes.

**Acceptance Scenarios**:

1. **Given** test results from macOS, Windows, and Linux, **When** coverage is checked, **Then**
   one merged measurement is compared with the 100 % threshold for lines, regions, and functions.
2. **Given** code reached only by tests on one platform, **When** coverage is merged, **Then** that
   code counts as covered.
3. **Given** merged coverage below 100 % on any metric, **When** the check finishes, **Then** it
   fails and reports the uncovered files and lines.
4. **Given** that the tests failed on any platform, **When** the coverage check runs, **Then** it
   fails rather than passing on partial data.

---

### User Story 3 - Crates used by admin clients build for every mobile platform (Priority: P3)

Every pull request builds the crates that admin clients use for Android, iOS, and iPadOS, so code
that does not compile for a mobile platform is caught before it is merged, long before the first
admin client exists.

**Why this priority**: Principle XVIII.5 requires these builds until mobile testing starts (feature
41). Today only `domain` and `application` are in this set, and they hold no platform code, so the
risk is lower than the desktop matrix.

**Independent Test**: An unmodified branch builds for every mobile target. A change that uses a
desktop-only API in `domain` fails the mobile build check, naming the target and the error.

**Acceptance Scenarios**:

1. **Given** a pull request, **When** the checks run, **Then** the crates used by admin clients are
   built for each mobile target covering Android, iOS, and iPadOS devices and simulators.
2. **Given** a change that does not compile for one mobile target, **When** the checks finish,
   **Then** the mobile build check fails and names the target and the compiler error.
3. **Given** the list of crates used by admin clients, **When** a later feature adds a crate to it,
   **Then** the mobile build check includes that crate without any other change to the pipeline.

---

### User Story 4 - Allowlisted `unsafe` code runs under Miri (Priority: P4)

When a crate gets an `[[unsafe]]` entry in the allowlist, the guardrail that is "not applicable"
today runs that crate's tests under the undefined-behavior checker, locally and in CI, and fails on
any undefined behavior.

**Why this priority**: Principle XIV.5 requires it for every allowlisted `unsafe` use, but no crate
has one yet, so it changes nothing today. Building it now means the first feature that needs
`unsafe` does not also have to build the check.

**Independent Test**: With no `[[unsafe]]` entries the guardrail reports "not applicable". With an
entry for a crate, the guardrail runs that crate's tests under the undefined-behavior checker and
reports the result, verified with contract tests that simulate both outcomes.

**Acceptance Scenarios**:

1. **Given** no `[[unsafe]]` entries, **When** the check runs, **Then** the undefined-behavior
   guardrail is reported as not applicable with its reason.
2. **Given** one or more `[[unsafe]]` entries, **When** the check runs, **Then** the tests of each
   listed crate run under the undefined-behavior checker on the pinned verification toolchain, and
   the guardrail passes only if every run passes.
3. **Given** undefined behavior in an allowlisted crate, **When** the check runs, **Then** the
   guardrail fails, names the crate, and includes the checker's report.
4. **Given** the verification toolchain is not installed, **When** the guardrail runs, **Then** it
   fails with the command that installs it.

---

### User Story 5 - Scheduled audits and mutation testing watch `main` (Priority: P5)

Without anyone opening a pull request, `main` is audited daily for newly published advisories and
mutation-tested weekly for tests that cover code without checking its behavior. Findings are
reported where maintainers will see them.

**Why this priority**: New advisories appear without any code change, and mutation testing is too
slow for every pull request. Both are required (Principles III and XVII) but are background
safeguards rather than merge gates.

**Independent Test**: Trigger each scheduled job by hand on `main`: the audit reports no advisories
and the mutation run reports its result. Simulate a finding: an issue is opened that names it.

**Acceptance Scenarios**:

1. **Given** the daily schedule, **When** a new advisory affects a dependency on `main`, **Then**
   the audit job fails and a tracking issue names the advisory and the affected crate.
2. **Given** the weekly schedule, **When** mutation testing finds a mutant no test detects, **Then**
   a tracking issue lists each surviving mutant with its file, line, and change, so it can be fixed
   as a defect.
3. **Given** an open tracking issue for a finding that still exists, **When** the job runs again,
   **Then** it updates that issue instead of opening a duplicate.
4. **Given** either scheduled job, **When** a maintainer wants a result now, **Then** they can start
   it by hand.

---

### User Story 6 - The checks are required on `main` (Priority: P6)

Maintainers configure `main` so that a pull request can be merged only when every required check
passes, and the list of required checks is kept in the repository so it can be reviewed and
reapplied.

**Why this priority**: The checks have value as soon as they run (P1–P3); making them required is a
one-time repository setting that depends on them existing first.

**Independent Test**: After the settings are applied, a pull request with a failing check shows
that merging is blocked; a passing one can be merged.

**Acceptance Scenarios**:

1. **Given** the required-check list in the repository, **When** a maintainer applies it, **Then**
   `main` requires each listed check to pass before a pull request can merge.
2. **Given** a renamed or added check, **When** the list in the repository is changed and applied,
   **Then** the setting matches the list, and a check missing from the pipeline is reported rather
   than blocking every pull request forever.

---

### Edge Cases

- **A tool or download is unavailable on a runner** (for example, the advisory database or a
  toolchain release): the affected check fails and says which download failed; it never passes by
  skipping the guardrail.
- **A pull request from a fork**: the checks run with read-only permissions and no secrets; nothing
  in the checks needs a secret.
- **Platform-specific code that only another platform's tests reach**: the local single-platform
  check reports it as uncovered while the merged CI measurement does not. No such code exists yet;
  the first feature that adds platform-specific code decides how the local coverage report treats
  code for other platforms.
- **Path differences between platforms** (separators, drive letters): merged coverage counts each
  source file once, whatever platform measured it.
- **Changes that touch only documentation**: the checks still run, so a required check never stays
  pending.
- **A flaky test**: it is a defect. The pipeline does not retry tests to hide it.
- **The scheduled jobs on a repository fork**: they do not run, so forks do not open issues.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every pull request against `main`, and every push to `main`, MUST start the checks
  automatically.
- **FR-002**: The checks MUST run the local check command from feature 01, not a separate
  re-implementation, so a guardrail's name, rules, and messages are identical locally and in CI.
- **FR-003**: The checks MUST run the tests on fresh checkouts of macOS, Windows, and Linux, each
  reported as its own check, and MUST run the platform-independent guardrails (formatting, lints,
  dependency graph, allowlist, source rules, dependency policy, audit) at least once per pull
  request.
- **FR-004**: Coverage from the desktop platforms MUST be merged into one measurement before the
  100 % threshold for lines, regions, and functions is checked, and a failure MUST list the
  uncovered locations.
- **FR-005**: The crates used by admin clients MUST be built for every mobile target that covers
  Android, iOS, and iPadOS devices and simulators. The set of such crates MUST be declared in one
  place in the repository; it starts as `domain` and `application`.
- **FR-006**: The undefined-behavior guardrail MUST run the tests of every crate with an
  `[[unsafe]]` allowlist entry under the undefined-behavior checker, on a pinned verification
  toolchain, both locally and in CI; with no entries it MUST report not applicable.
- **FR-007**: A dependency audit MUST run on `main` daily, and mutation testing MUST run on `main`
  weekly, each week on a quarter of the code so that every file it covers is tested every four weeks
  (changed on 2026-12-28); both MUST also be startable by hand. Each finding MUST open or update a tracking issue
  that names it, without duplicates.
- **FR-008**: The list of required checks on `main` MUST be kept in the repository, and the
  repository MUST provide a documented way to apply it to `main`.
- **FR-009**: A newer push to the same pull request MUST cancel the checks still running for the
  older commit.
- **FR-010**: The checks MUST run with the least permissions they need and MUST NOT need secrets.
  Third-party pipeline steps MUST be pinned to exact versions, so an upstream change cannot alter
  the checks without a reviewed pull request.
- **FR-011**: The checks MUST use the toolchain pinned in the repository and the tool versions
  named in the engineering standards.
- **FR-012**: Contributor documentation MUST explain what each check does, how to reproduce a
  failing check locally, and how a maintainer starts the scheduled jobs by hand.

### Key Entities

- **Check**: one named result on a pull request (for example, the tests on one platform); it passes
  or fails, and links to its log.
- **Required-check list**: the checks `main` requires before merging, kept in the repository.
- **Admin-client crate set**: the crates built for the mobile targets, declared in one place.
- **Tracking issue**: an issue opened or updated by a scheduled job, naming each advisory or
  surviving mutant.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On an unmodified branch, every check passes on macOS, Windows, and Linux, proving that
  the local check passes on a fresh clone of each desktop platform (feature 01's SC-001).
- **SC-002**: For each guardrail, a pull request that breaks it fails a required check whose log
  names the rule and location, and `main` cannot accept that pull request without an administrator
  override.
- **SC-003**: A contributor sees the complete result of every check within 30 minutes of pushing.
- **SC-004**: An untested function on any platform makes the merged coverage check fail and name its
  location; testing it on any one platform makes the check pass.
- **SC-005**: A change that does not compile for any one mobile target fails the mobile build check.
- **SC-006**: Each scheduled job can be run by hand, and a simulated finding opens exactly one
  tracking issue, which the next run updates rather than duplicates.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety and DX — the safety rules become merge-blocking on every platform,
  and contributors get the same feedback in CI as locally. No effect on higher priorities.
- **Platforms**: Tests and coverage on macOS, Windows, and Linux; builds of the admin-client crates
  for Android, iOS, and iPadOS. Mobile tests start in feature 41.
- **Core or extension**: Project infrastructure; not on the out-of-core-scope list.
- **Offline behavior**: Not applicable to the product. Locally, every guardrail except the advisory
  checks still runs offline, as in feature 01.
- **Extensions, agents, and models**: N/A. No requests are served.
- **Quality targets affected**: Coverage (100 %, now merged across platforms), unsafe code (checked
  under Miri when allowlisted), and dependency hygiene (now audited daily on `main`).

## Assumptions

- The repository is hosted on GitHub and uses its hosted runners for macOS, Windows, and Linux
  (AD-039); no self-hosted runners.
- The mobile targets are those of the Rust toolchain for Android (64-bit ARM and 64-bit x86
  emulators), iOS devices and simulators, which also cover iPadOS. Mobile builds compile only; tests
  on devices or simulators start in feature 41.
- No crate has an `[[unsafe]]` entry yet, so the Miri run is exercised through contract tests that
  simulate the checker; its first real run comes with the first allowlisted crate.
- The verification toolchain for Miri is a nightly release pinned in the repository (AD-034); the
  product is never built with it.
- Applying the required-check setting needs repository administrator rights; a maintainer applies it
  once with the documented command, and again whenever the list changes.
- Mutation testing runs on `main` only, never on pull requests, because of its running time; a
  surviving mutant is a defect fixed in a later pull request.
- The scheduled audit runs the same advisory checks as the local command.
