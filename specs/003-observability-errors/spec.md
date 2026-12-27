# Feature Specification: Observability and Typed Errors

**Feature Branch**: `003-observability-errors`

**Created**: 2026-12-17

**Status**: Draft

**Input**: User description: "Feature 03. Observability and typed errors — Establish tracing (spans,
structured logs, and metrics) and the typed, contextual error conventions every crate follows.
Later features add their own spans and metrics to this baseline. (XIII)"

## Clarifications

### Session 2026-12-17

- Plan review, 2026-12-17: FR-015 now drops what does not fit instead of the oldest; `https`
  collector addresses are refused until TLS support is added (approved with the plan).
- Q: How should operators read metrics? → A: `whisper` pushes them, and spans when enabled, to a
  collector the operator configures, using a standard, vendor-neutral protocol; off by default.

## User Scenarios & Testing *(mandatory)*

This feature has two kinds of users:

- **Operators**, who run `whisper` and need to understand what it did and why it failed.
- **Contributors**, the people and coding agents who build later features and must instrument
  them and report their errors in one consistent way.

No product behavior exists yet beyond the `whisper` command line. The feature therefore delivers
the shared conventions, the building blocks every crate uses, the runtime setup in `whisper`, the
test support that lets contract tests assert on telemetry, and the guardrails that keep later
features on the conventions.

### User Story 1 - Operators get clear errors and readable diagnostics (Priority: P1)

An operator runs a `whisper` command that fails. They see one clear message saying what failed,
the context it failed in (which file, setting, or operation), and the underlying cause, followed
by a distinct exit status. When they need more detail, they raise the diagnostic level and see the
structured events and timings that led to the failure, in a human-readable form on a terminal or as
machine-readable records for a log collector.

**Why this priority**: Every later feature reports failures to operators. Doing it the same way from
the start is the visible value of this feature.

**Independent Test**: Run `whisper` with a deliberately failing diagnostic command (or an invalid
option) at different diagnostic levels and output formats; check the message, its context chain,
the exit status, and that the diagnostic output is well formed in each format.

**Acceptance Scenarios**:

1. **Given** a command that fails, **When** it ends, **Then** standard error shows one line starting
   with `error:` naming what failed, followed by one `caused by:` line per underlying cause, from
   outermost to innermost, and the process exits with the status assigned to that kind of failure.
2. **Given** no diagnostic setting, **When** `whisper` runs, **Then** only warnings and errors are
   shown, so normal output is not cluttered.
3. **Given** a diagnostic level chosen with a command-line option or an environment variable,
   **When** `whisper` runs, **Then** events at that level and above are shown, and the option wins
   over the environment variable.
4. **Given** the machine-readable format is chosen, **When** `whisper` runs, **Then** every
   diagnostic record is one self-contained structured line with a timestamp, level, message, its
   fields, and the names of the spans it occurred in.
5. **Given** an invalid diagnostic level or format, **When** `whisper` starts, **Then** it fails
   with a usage error naming the invalid value and the accepted ones.
6. **Given** diagnostic output, **When** it is written, **Then** it never mixes with the command's
   normal output: normal results go to standard output, diagnostics to standard error.

---

### User Story 2 - Contributors follow one error convention (Priority: P2)

A contributor adds an operation that can fail. The conventions tell them how to define its error:
a typed error listing each way the operation can fail, carrying the context needed to act on it,
and keeping its cause. Domain and application errors say what went wrong in the system's terms; the
binary turns them into the operator-facing message and exit status of User Story 1.

**Why this priority**: Errors appear in every feature from 04 on; without a convention each crate
invents its own and callers can no longer handle failures by kind.

**Independent Test**: Contract tests for the shared error building blocks show that a typed error
keeps its context and cause chain, renders it as in User Story 1, and maps to the documented exit
status; guardrail tests show that the forbidden patterns below fail the local check.

**Acceptance Scenarios**:

1. **Given** an error raised deep in an operation and passed up through several layers, **When**
   it is reported, **Then** every layer's context and the original cause appear, in order, with
   nothing lost.
2. **Given** a typed error, **When** a caller handles it, **Then** the caller can distinguish each
   kind of failure without inspecting message text.
3. **Given** a library crate (anything but a binary or `xtask`) that uses an untyped catch-all
   error, **When** the local check runs, **Then** it fails naming the file and line.
4. **Given** each kind of operator-facing failure, **When** it ends the process, **Then** the exit
   status is the one documented for that kind, and documented statuses never change meaning.

---

### User Story 3 - Contributors instrument code and test it (Priority: P3)

A contributor adds a use case. Following the conventions, they wrap it in a span named after the
operation, record its outcome as a structured event, and update the metrics that describe it. In
the contract test, they capture the telemetry the use case emitted and assert that the span,
events, fields, and metric changes are present, without depending on how they are written out.

**Why this priority**: Principle XIII requires spans, structured logs, and metrics for every later
feature; contributors need a way to add and verify them from the first use case.

**Independent Test**: The shared telemetry test support captures spans, events, and metric updates
from a sample instrumented operation, and its own contract tests show what it records.

**Acceptance Scenarios**:

1. **Given** an instrumented operation, **When** a contract test runs it with the capture support,
   **Then** the test can assert on each span's name, parent, and fields, each event's level,
   message, and fields, and each metric's name, labels, and value change.
2. **Given** nested operations, **When** they run, **Then** each inner span records its parent, so
   work started by one request or command can be followed end to end.
3. **Given** two tests capturing telemetry at the same time, **When** they run, **Then** each sees
   only its own telemetry.
4. **Given** the conventions, **When** a contributor names a span, event field, or metric, **Then**
   one documented naming scheme and unit rule applies, and the metric catalogue lists every metric
   with its meaning, unit, and labels.

---

### User Story 4 - Sensitive values never reach telemetry or error messages (Priority: P4)

A contributor handles a secret, credential, or visitor's personal data. They wrap it in the
provided sensitive-value type, and from then on it shows as redacted in every log, span field,
metric label, and error message, while the code that legitimately needs it can still use it.

**Why this priority**: Logs leave the process and are kept; a leaked secret or personal datum in
them is a safety failure (Principle IX). Secrets arrive in feature 06 and visitor data in 61, so the
protection must exist before them.

**Independent Test**: Contract tests show that a wrapped value renders as a redaction marker in
every textual form, including inside structured records and error chains, and that it is still
available to code that explicitly asks for it.

**Acceptance Scenarios**:

1. **Given** a wrapped sensitive value, **When** it is formatted, logged as a field, used in an
   error, or included in a structured record, **Then** only the redaction marker appears.
2. **Given** code that needs the real value, **When** it asks for it explicitly, **Then** it gets
   it, and that explicit access is easy to find in review.

---

### User Story 5 - Library code never prints directly (Priority: P5)

Library crates report through structured telemetry and return errors; only binaries write to
standard output and standard error. A direct print in a library crate fails the local check.

**Why this priority**: A stray print bypasses levels, formats, and redaction. It is a small,
mechanical rule, so it ranks last, but it keeps every later feature on the conventions.

**Independent Test**: A library source file with a direct print fails the local check, naming the
file and line; the same in a binary or a test passes.

**Acceptance Scenarios**:

1. **Given** a direct print to standard output or standard error in a library crate's `src/`,
   **When** the local check runs, **Then** it fails naming the file and line and pointing to the
   telemetry conventions.
2. **Given** the same in a binary, in `tests/`, or in `xtask`, **When** the local check runs,
   **Then** it passes.

---

### User Story 6 - Operators send metrics and traces to their collector (Priority: P6)

An operator who runs a monitoring system points `whisper` at their telemetry collector. From then
on, `whisper` pushes its metrics, and its spans if the operator asks for them, to that collector in
a standard, vendor-neutral protocol. Without that setting, nothing leaves the machine.

**Why this priority**: Principle XIII requires metrics operators can read, and the user chose push
to an operator-configured collector. It is opt-in and depends on Stories 1–4 for what it carries,
so it comes last; the server runtime (18) and later features rely on it for their metrics.

**Independent Test**: Start a local test collector, run `whisper` with export configured, and check
that the collector receives the expected metrics and spans with service name and version; run it
with the collector stopped and check that the command's result, exit status, and run time are
unaffected apart from the bounded flush.

**Acceptance Scenarios**:

1. **Given** no collector configured, **When** `whisper` runs, **Then** it makes no network
   connection for telemetry.
2. **Given** a collector configured by option or environment variable, **When** `whisper` runs,
   **Then** the collector receives its metrics, identified by service name and version, and its
   spans only if span export is also enabled.
3. **Given** the collector is unreachable or slow, **When** `whisper` runs, **Then** the command
   completes with the same result and exit status, a single warning reports the export failure, and
   waiting for the collector at exit stops after a bounded time.
4. **Given** a sensitive value in a span field, **When** spans are exported, **Then** the collector
   receives only the redaction marker.
5. **Given** an invalid collector address or protocol setting, **When** `whisper` starts, **Then** it
   fails with a usage error naming the invalid value.

---

### Edge Cases

- **Diagnostics cannot be written** (closed standard error): the command still completes and
  returns its exit status; losing diagnostics never changes the outcome.
- **Very long or multi-line values** in fields: the machine-readable format keeps one record per
  line, with values escaped.
- **An error with no underlying cause**: only the `error:` line is shown.
- **A cause chain that repeats the same message** at two layers: both are shown; conventions tell
  contributors to add context, not restate the cause.
- **Telemetry emitted before diagnostics are set up** (very early startup): it is not lost silently;
  either it is shown once setup completes or setup happens before any work.
- **Unknown or misspelled diagnostic filter targets**: accepted, with no effect, as filters may name
  crates that later features add.
- **The collector is unreachable, slow, or refuses data**: telemetry is held up to a fixed bound,
  then what does not fit is dropped, and how much is reported (FR-015); the command's outcome never depends on export.
- **The collector address uses an insecure transport to a remote host**: allowed only when the
  operator says so explicitly, with a warning; local addresses need no such setting. An encrypted
  (`https`) address is refused until TLS support is added.
- **High-cardinality metric labels** (for example, a page path): forbidden by the conventions; label
  values come from small, fixed sets.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The project MUST document, in one place, the conventions for errors, spans, events,
  metrics, naming, units, levels, and sensitive values, and the engineering standards MUST link to
  them.
- **FR-002**: Every library crate MUST define typed errors that enumerate its failure kinds, carry
  the context needed to act on them, and keep their underlying cause; untyped catch-all errors are
  allowed only in binaries and `xtask`, and the local check MUST fail on them elsewhere.
- **FR-003**: `whisper` MUST report a failure as one `error:` line followed by one `caused by:` line
  per cause, outermost first, on standard error.
- **FR-004**: `whisper` MUST exit with a documented status per kind of failure, including at least:
  success, general failure, usage error, invalid configuration or input, and unavailable external
  resource. A status, once documented, MUST NOT change meaning.
- **FR-005**: `whisper` MUST set up diagnostics before doing any work, writing to standard error in
  a human-readable format by default and a one-record-per-line structured format on request.
- **FR-006**: The diagnostic level and per-component filters MUST be selectable by a command-line
  option and by an environment variable, the option taking precedence; the default MUST show only
  warnings and errors. Invalid values MUST be usage errors.
- **FR-007**: Spans MUST record their parent so related work can be followed end to end, and every
  structured record MUST carry the names of its enclosing spans.
- **FR-008**: The project MUST provide a way to record metrics (counters, gauges, and histograms with
  units and labels) that later features use, and a catalogue listing every metric with its meaning,
  unit, and labels. Operators read metrics by having `whisper` push them to a collector they
  configure (User Story 6).
- **FR-014**: Export MUST be off by default. When an operator configures a collector, by
  command-line option or environment variable (the option taking precedence), `whisper` MUST push
  metrics, and spans if the operator also enables them, to it using a standard, vendor-neutral
  telemetry protocol. Nothing MUST leave the machine unless a collector is configured.
- **FR-015**: Export MUST never change a command's result or exit status, MUST NOT block work while
  the collector is slow or unreachable, MUST bound the telemetry it holds in memory (dropping
  what does not fit and reporting how much it dropped), and MUST bound the time spent flushing at exit. Export
  failures MUST be reported as warnings in the diagnostics, without repeating per record.
- **FR-016**: Exported telemetry MUST pass through the same redaction as diagnostics (FR-010), and
  MUST identify the service and its version so collectors can tell instances apart.
- **FR-009**: The shared test kit MUST let contract tests capture the spans, events, and metric
  changes an operation emits, isolated per test, and assert on names, parents, levels, fields,
  labels, and values.
- **FR-010**: The project MUST provide a sensitive-value type whose every textual form, including
  inside telemetry and errors, is a redaction marker, with an explicit, searchable way to read the
  real value.
- **FR-011**: The local check MUST fail on direct printing to standard output or standard error in
  library crates' `src/`, naming the file and line.
- **FR-012**: `domain` MUST stay free of I/O and global state: it MAY define errors but MUST NOT
  set up or depend on any telemetry output; application code instruments its use cases.
- **FR-013**: Losing the ability to write diagnostics MUST NOT change a command's result or exit
  status.

### Key Entities

- **Span**: a named unit of work with fields, a parent, a start, and a duration.
- **Event**: a structured record at a level with a message, fields, and its enclosing spans.
- **Metric**: a named counter, gauge, or histogram with a unit and a fixed set of labels.
- **Typed error**: a failure kind with its context and optional cause.
- **Exit status**: the number the process returns for a kind of failure.
- **Sensitive value**: a value that is redacted in every textual form.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every failing `whisper` invocation in the test suite, the operator sees what failed
  and every cause, and the exit status matches the documented table; no failure prints only a
  generic message.
- **SC-002**: A contributor can instrument a new operation and assert on its span, event, and metric
  in a contract test by following the conventions alone, demonstrated by the sample in the test kit.
- **SC-003**: A wrapped sensitive value appears in zero of the textual forms the test suite checks
  (display, debug, structured field, error chain, structured record).
- **SC-004**: Each forbidden pattern (untyped catch-all error in a library crate, direct print in a
  library crate) fails the local check, naming the file and line, in at least two forms each.
- **SC-005**: With diagnostics at the default level, setting up diagnostics adds under 10 ms to the
  start-up of `whisper`.
- **SC-006**: In the structured format, 100 % of diagnostic lines in the test suite parse as
  self-contained records with timestamp, level, message, and span names.
- **SC-007**: With a collector configured, a test collector receives every metric and, when
  enabled, every span the run produced; with no collector configured, the run opens no telemetry
  connection.
- **SC-008**: With the collector unreachable, `whisper` returns the same result and exit status as
  without export, and takes at most 2 seconds longer.

## Constitution Alignment *(mandatory)*

- **Priority served**: Safety (redaction, typed errors, contained failures) and DX (one convention,
  testable telemetry). No effect on higher priorities; performance cost is bounded by SC-005.
- **Platforms**: The conventions apply to every crate; `whisper` diagnostics work on macOS, Windows,
  and Linux. The building blocks used by admin clients build for Android, iOS, and iPadOS.
- **Core or extension**: Core primitive: Principle XIII requires every code path to be observable;
  business analytics and dashboards remain out of core scope.
- **Offline behavior**: Diagnostics are local and work offline. Nothing is sent anywhere by default;
  with a collector configured but unreachable, commands behave as offline, within SC-008.
- **Extensions, agents, and models**: N/A for this feature. Extension, agent, and model telemetry
  follow these conventions when those features arrive.
- **Quality targets affected**: Start-up time (SC-005) and run time with export (SC-008); every
  later feature's observability.

## Assumptions

- `whisper` has no commands yet, so User Story 1 is verified with usage errors and with a hidden
  diagnostic self-test command, kept out of the help output, that later features may replace.
- Log files, rotation, and shipping logs to collectors are left to the operator's service manager
  or container runtime, which capture standard error; WhisperCMS writes no log files of its own.
- The standard telemetry protocol is chosen in the plan; it must be vendor-neutral and widely
  supported by collectors. Admin clients on mobile use the same conventions; whether they export is
  decided with the first admin client (41 onward).
- Spans are correlated within one process here; carrying correlation across the network (from
  ingress, into extension sandboxes) is added by the features that introduce those boundaries (19, 21).
- Circuit breaking, retries, and graceful shutdown (Principle XIII.3) belong to the features that
  add external calls and long-running processes (07, 18).
- The crash-safety goal (arc42 8.10, uncaught errors become structured reports) is met for
  `whisper` by reporting every error through FR-003 and FR-005; panics are already excluded from
  production code by the lint table.
