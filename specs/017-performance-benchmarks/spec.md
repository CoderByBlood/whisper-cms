# Feature Specification: Performance Benchmark Suite

**Feature Branch**: `017-performance-benchmarks`

**Created**: 2026-12-19

**Status**: Draft

**Input**: Feature 17 of `docs/features.md`: "Add the benchmark harness and benchmarks for ingestion,
URL resolution, and rendering, and switch on the merge gate that fails on an unexplained performance
regression. Later features add benchmarks for their own hot paths. (VII, VIII)"

**Terms**: A *benchmark* is a named piece of work on fixed input whose cost is measured. A benchmark's
*cost* is the amount of work it takes, by a measure that gives nearly the same number each time. The
*base* is the commit of `main` a change starts from. A *regression* is a benchmark whose cost is over
the base's by more than its tolerance. An *explanation* is a reviewed entry in the repository that
names a benchmark and says why it costs more. The *timing tests* of earlier features check fixed limits,
such as 60 seconds for a rebuild; they stay, and this feature does not replace them.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A change that makes a hot path slower cannot merge unnoticed (Priority: P1)

A contributor opens a pull request. A required check compares each benchmark on the change with the
same benchmark on its base, and fails if one costs clearly more, naming it and both numbers. A rise far
inside the fixed limits of the timing tests is caught too, if it is over the tolerance.

**Why this priority**: This is the merge gate the constitution asks for and has had to leave off until now.

**Independent Test**: On a branch that does some work of a rebuild twice, the check fails and names the
rebuild benchmark; on a branch that changes only documentation or comments, it passes.

**Acceptance Scenarios**:

1. **Given** a change that raises a benchmark's cost by more than its tolerance, **When** the check
   runs, **Then** it fails, and names the benchmark, its cost before and after, and the difference in
   percent.
2. **Given** a change that raises it by less than its tolerance, **When** the check runs, **Then** it
   passes, and the report shows the difference.
3. **Given** the same commit measured on two days and two machines of the same kind, **When** nothing
   else changed, **Then** the check never reports a regression.
4. **Given** a change that makes a benchmark cheaper, **When** the check runs, **Then** it passes and
   shows the gain, and the cheaper cost is the base for the next change once it is merged.
5. **Given** a pull request whose check failed, **When** its author reads the failure, **Then** it says
   how to see the same result locally and how to explain the regression.

---

### User Story 2 - A regression that is worth it can be explained (Priority: P1)

Some changes must cost more: a safety check, or a new kind of problem to report. The author adds an
explanation in the same pull request, the reviewer sees it next to the code, and the check passes.

**Why this priority**: Without it the gate would block changes that Safety requires, which Performance
may never do (Principle VII), or be bypassed.

**Independent Test**: The failing branch of User Story 1 passes once it has an explanation for that
benchmark that allows the measured rise, and fails again if the rise grows past what is allowed.

**Acceptance Scenarios**:

1. **Given** a regression and an explanation that names the benchmark, gives a reason, and allows at least
   the measured rise, **When** the check runs, **Then** it passes and the report shows the reason.
2. **Given** an explanation that allows less than the measured rise, **When** the check runs, **Then** it
   fails and shows both numbers.
3. **Given** an explanation that was already in the base, **When** a later change regresses the same
   benchmark, **Then** the old explanation does not excuse it.
4. **Given** an explanation without a reason, for a benchmark that does not exist, or given twice,
   **When** the check runs, **Then** it fails and says which entry is wrong.

---

### User Story 3 - A contributor measures before pushing (Priority: P2)

A contributor working on a hot path runs the benchmarks locally, all or one, against `main` or another
commit, and sees cost and time side by side.

**Why this priority**: Waiting for CI to learn the effect of each attempt would make performance work slow.

**Independent Test**: On each desktop platform, one command runs the benchmarks and prints a table of them.

**Acceptance Scenarios**:

1. **Given** a checkout on macOS, Windows, or Linux, **When** the contributor runs the benchmarks,
   **Then** each is reported with the time it takes.
2. **Given** a platform where cost can be measured, **When** they compare with another commit, **Then**
   they get the result CI would give for that pair.
3. **Given** a platform where cost cannot be measured, **When** they ask for the comparison, **Then**
   they are told so, and how to get it, and never shown a pass.
4. **Given** the name of one benchmark or of a group, **When** they run it, **Then** only that is run.

---

### User Story 4 - A later feature adds its own benchmark (Priority: P2)

The author of a later feature, such as the server, adds a benchmark for its hot path by writing the
work and its input. The gate covers it from the change after the one that adds it.

**Why this priority**: The suite must grow with the product; most hot paths do not exist yet.

**Independent Test**: A benchmark added on a branch is reported as new and passes; a change after it that
makes it cost more fails.

**Acceptance Scenarios**:

1. **Given** a benchmark that the base does not have, **When** the check runs, **Then** it is reported as
   new, with its cost, and passes.
2. **Given** a change that removes or renames a benchmark without an explanation, **When** the check
   runs, **Then** it fails, so that a regression cannot be hidden by removing what shows it.
3. **Given** a benchmark that fails, or does other work than it says, **When** the check runs, **Then** it
   fails with that benchmark's error; it is never left out.

### Edge Cases

- The base has no benchmarks, as for this feature's own pull request: all are new, and the check passes.
- The base cannot be built or measured: the check fails and says so; it never passes unmeasured.
- The toolchain or a dependency changes in the pull request: the change is measured as any other, with
  each commit built as it says, so a slower compiler or library needs an explanation too.
- `main` moved on while a pull request was open: only the change itself is compared, not what others merged.
- The tool that measures cost is missing or too old: the check fails and says how to install it.
- A change to the benchmark's own input or work: it is compared as it is; a higher cost needs an
  explanation, which can say that the benchmark now does more.
- Two benchmarks have the same name: the check fails.
- A run on `main` itself, after a merge, has no change to compare: it records the costs and passes.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The project MUST have a benchmark suite covering, on fixed input that is the same on every
  run:
  - **ingestion**: checking a site's content, and rebuilding the content index, also for a site with
    taxonomies, custom fields, a history of changed addresses, and declared redirects;
  - **URL resolution**: an item, an archive page, an address to redirect, and one that names nothing;
  - **rendering**: an ordinary post, one with many links to other items, and one with much HTML;
  - **policy decisions**: one that is allowed and one that is denied, since
    `docs/arc42/08_crosscutting_concepts.md` promises that the benchmarks measure them.
- **FR-002**: Each benchmark MUST check that its work gave the right result, so that work skipped by mistake
  is a failure and not a gain.
- **FR-003**: The suite MUST measure the cost of each benchmark by a measure that does not depend on how
  busy the machine is: two measurements of one commit on machines of the same kind differ by less than 1 %. A benchmark that does too little work for
  that MUST be refused.
- **FR-004**: The gate MUST compare each benchmark of a change with its cost at the base, both measured in the
  same run on the same machine, and fail when one rose by more than its tolerance.
- **FR-005**: The tolerance MUST be 5 % unless a benchmark states another one with its reason; none may state
  more than 10 %.
- **FR-006**: The gate MUST accept a regression only with an explanation added by the same change, that names
  the benchmark, gives a reason, and states the rise it allows. It MUST refuse explanations that are
  incomplete, repeated, or for an unknown benchmark.
- **FR-007**: The gate MUST fail when a benchmark of the base is missing without an explanation, when a
  benchmark fails, and when anything it needs cannot be built or measured.
- **FR-008**: The report MUST list each benchmark with its cost at the base and now and the difference in
  percent, and mark it as unchanged, faster, slower, explained, new, or removed. On failure it MUST say
  how to repeat the comparison locally and how to write an explanation.
- **FR-009**: One documented command MUST run the gate, the same locally and in CI. On a platform where cost
  cannot be measured, it MUST say so and not report a pass.
- **FR-010**: One documented command MUST run all benchmarks, or those named, on macOS, Windows, and Linux and
  report the time each takes.
- **FR-011**: The gate MUST be a required check for merging into `main`.
- **FR-012**: Adding a benchmark MUST need only its name, its input, and its work, and no change to the gate or
  to CI.
- **FR-013**: The gate's rules MUST themselves be tested: each way to pass and fail in the user stories above.
- **FR-014**: The timing tests MUST stay as they are: the gate catches change, they hold the fixed limits.
- **FR-015**: Nothing of the suite may be part of what is shipped.
- **FR-016**: The engineering standards MUST describe the suite, the gate, the tolerances, and explanations.

### Key Entities

- **Benchmark**: a name in a group (such as ingestion), its input, its work, and its tolerance.
- **Measurement**: a benchmark's cost and time at one commit.
- **Explanation**: a benchmark's name, the rise allowed in percent or its removal, and the reason.
- **Comparison**: the base, the change, and for each benchmark both measurements and the verdict.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Making any one benchmark cost 12 % more makes the gate fail and name that benchmark, for
  every benchmark in the suite.
- **SC-002**: Comparing a commit with itself 20 times reports no regression in any benchmark.
- **SC-003**: The gate takes under 15 minutes in CI, runs beside the other checks, and does not make the
  slowest of them slower.
- **SC-004**: A contributor can run one benchmark locally and see its result in under 2 minutes once the project is
  built.
- **SC-005**: Every unmerged pull request shows the gate's result, and none can merge by the normal way while
  it fails.
- **SC-006**: A new benchmark can be added by writing one function and its registration, in one file.

## Constitution Alignment *(mandatory)*

- **Priority served**: Performance, by keeping it from being lost piece by piece. Safety stays above it: a
  regression that Safety needs is explained and merged (User Story 2).
- **Platforms**: the benchmarks run on macOS, Windows, and Linux; the gate runs where cost can be measured
  repeatably, and covers code that is shared by every platform.
- **Core or extension**: development tooling of the core; nothing reaches a user's site.
- **Offline behavior**: everything runs without a network once the tools and dependencies are installed.
- **Extensions, agents, and models**: N/A; no benchmark uses a model.
- **Quality targets affected**: request latency, rebuild time, and zero-cost claims get their evidence; the
  merge gate "no unexplained regression in the performance benchmark suite" is switched on.

## Assumptions

- The measure of cost is chosen in the plan. Time alone cannot meet FR-003 on shared CI machines: in feature 16
  a timing test failed there on work that had not changed.
- Cost does not show everything, such as waiting for a disk. Time is therefore reported too, and the timing
  tests keep checking it against fixed limits.
- An explanation lives in a file of the repository rather than in a label or comment on the pull request, so
  it is reviewed with the code, kept in the history, and works locally.
- Comparing with the base in the same run, instead of with stored numbers, needs no storage and is not upset
  when CI's machines change.
- Startup time and memory are measured once there is a server (feature 18) and optional modules to disable;
  admin clients get their benchmarks with their own features.
- Making the gate required changes the repository's settings, which the owner applies with the existing command
  for required checks.
- Out of scope: charts of performance over time, comparison with other systems, and making anything faster.
