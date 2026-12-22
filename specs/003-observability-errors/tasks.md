---

description: "Tasks for feature 003: observability and typed errors"
---

# Tasks: Observability and Typed Errors

**Input**: Design documents from `/specs/003-observability-errors/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: MANDATORY. The constitution (Principles XVI and XVII) requires contract tests for every
public trait and public function signature, and 100 % coverage reached only through those tests.
Every phase writes its contract tests before the implementation they cover.

**Organization**: Tasks are grouped by user story (US1–US6 in spec.md). Workspace dependencies,
the new crate, and the banned-crate category are foundational.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- Tests live in each crate's `tests/` directory or in doctests; no `#[cfg(test)]` in `src/`. Test
  helpers that are not `#[test]` functions must not use `unwrap`, `expect`, `panic!`, or indexing.
- `whisper` is tested through its process; tests read the binary path from
  `env!("CARGO_BIN_EXE_whisper")`.
- Generic functions stay branch-free; decisions live in non-generic functions, and SDK errors that
  cannot be provoked are not given their own arms (feature 01 coverage lesson).
- Every public item has rustdoc stating behavior, errors, and effects (Principle XV.7).

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies and the new crate

- [X] T001 Add to `[workspace.dependencies]` in `Cargo.toml`: `thiserror = "2"`, `tracing` (default features off; `std`, `attributes`), `tracing-subscriber` (default features off; `std`, `registry`, `fmt`, `json`, `env-filter`, `ansi`), `opentelemetry` and `opentelemetry_sdk` (default features off; `trace`, `metrics`), `opentelemetry-otlp` (default features off; `http-proto`, `reqwest-blocking-client`, `trace`, `metrics`, `internal-logs`), `tracing-opentelemetry` (default features off), `opentelemetry-proto` (default features off; `gen-tonic-messages`, `trace`, `metrics`), `prost = "0.14"` (plan Dependency Register, research R9)
- [X] T002 Create `crates/adapter-telemetry/` with `Cargo.toml` (workspace package fields, `[lints] workspace = true`, dependencies `domain`, `application`, and the telemetry crates from T001; dev-dependencies `testkit`, `serde_json`) and `src/lib.rs` with crate docs naming its circle and FR-012; add `tracing`, `tracing-subscriber`, `application`, `domain`, `opentelemetry-proto`, `prost` to `crates/testkit/Cargo.toml`; add `adapter-telemetry`, `application`, `domain`, `thiserror`, `tracing`, and clap's `env` feature to `crates/whisper/Cargo.toml` with dev-dependencies `testkit`, `serde_json`
- [X] T003 Add the `syn` 2 `skip` entry to `deny.toml` with its reason and removal condition (research R9); run `cargo deny check` and record any further finding in research.md R9 before continuing

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Keep telemetry backends out of the core before any code uses them (FR-012)

- [X] T004 Extend `crates/xtask/tests/dependency_graph.rs`: `telemetry-backend` parses as a category and is in `Category::ALL`; a fixture workspace in which `application` depends on a crate listed as `telemetry-backend` is a finding naming the category (contracts/xtask-rules.md "Banned core crates")
- [X] T005 Add `Category::TelemetryBackend` (`telemetry-backend`) to `crates/xtask/src/dependency_graph.rs`, and the four entries from data-model.md "Banned core crates" to `crates/xtask/banned-core-crates.toml`

**Checkpoint**: `cargo xtask check` passes with the new crate and dependencies

---

## Phase 3: User Story 1 - Operators get clear errors and readable diagnostics (Priority: P1) 🎯 MVP

**Goal**: `whisper` sets up diagnostics before work, reports failures as an error chain with a
documented exit status, and offers human and JSON formats with filtering.

**Independent Test**: quickstart.md §2 and §3.

### Tests for User Story 1

- [X] T006 [P] [US1] Contract tests in `crates/adapter-telemetry/tests/settings.rs` for `LogFilter` (default `warn`; levels; `target=level` lists; unknown targets accepted; empty string, bare non-level word, `=debug`, and unknown level rejected with messages naming the directive and the accepted levels; `Display` round-trip) and `LogFormat` (`human`, `json`, anything else rejected naming the accepted values) (data-model.md `LogFilter.directives`, `LogFormat`)
- [X] T007 [P] [US1] Contract tests in `crates/adapter-telemetry/tests/subscriber.rs` using a capturing `MakeWriter`: default filter passes `warn` and `error` only; `debug` and per-target filters; human lines contain level, message, and fields, with no colour codes when `color` is false and with them when true; each JSON line parses with `serde_json` and has `timestamp`, `level`, `target`, `fields.message`, and `spans` with the enclosing span names; a writer whose every write fails leaves `init`, events, and `shutdown` results unchanged (FR-013); `init` without export has a median under 10 ms over 11 runs (SC-005); a field value with a newline and quotes stays on one JSON line and round-trips (spec edge case); `shutdown` without export returns `Flushed`
- [X] T008 [P] [US1] Process tests in `crates/whisper/tests/cli.rs` (extend) and `crates/whisper/tests/diagnostics.rs`: `self-test` absent from `--help`; `self-test` prints `self-test passed` on standard output and exits 0; each `--fail` kind exits 65, 78, 69, 1 with one `error:` line and two `caused by:` lines in order on standard error and nothing on standard output; default shows only warn and error events; `--log debug`; `WHISPER_LOG` applies and the option overrides it; `--log-format json` lines all parse with the required keys and span names (SC-006); invalid `--log`, `WHISPER_LOG`, `--log-format` exit 2 naming the value and accepted values; global options accepted before and after the subcommand; a standard error closed by the reader leaves the exit status unchanged (contracts/whisper-cli.md; FR-003, FR-004, FR-005, FR-006, FR-013, SC-001, SC-006)

### Implementation for User Story 1

- [X] T009 [US1] Implement `LogFilter`, `LogFormat`, `LogFilterError`, `LogFormatError` (thiserror) in `crates/adapter-telemetry/src/settings.rs` (research R6)
- [X] T010 [US1] Implement `ServiceIdentity`, `TelemetrySettings` (with `export: Option<ExportSettings>` defined as an empty-for-now type completed in US6), `Telemetry::init` building the registry with the filtered human or JSON `fmt` layer, `dispatch`, `shutdown`, and `ShutdownOutcome` in `crates/adapter-telemetry/src/subscriber.rs`; re-export from `src/lib.rs`
- [X] T011 [US1] Split `crates/whisper/src/main.rs` into `cli.rs` (clap types: global options with `env`, hidden `self-test` with `--fail <input|configuration|unavailable|internal>`, value parsers using T009 so invalid values are usage errors), `report.rs` (`ExitStatus` with the data-model.md table, error-chain rendering with indented continuation lines), and `self_test.rs` (spans `whisper.self_test` and `whisper.self_test.step`, one event per level, three-level typed error chain per kind); `main` parses, builds settings (colour from `IsTerminal` and `NO_COLOR`), calls `Telemetry::init`, installs the dispatch once with `set_global_default`, runs the command in a span, writes the report with `writeln!` ignoring write errors, calls `shutdown(1.5 s)` and logs `Failed`/`TimedOut` as one warning, and returns the `ExitCode` without calling `process::exit`

**Checkpoint**: quickstart.md §2–§3 pass; US1 is usable on its own

---

## Phase 4: User Story 2 - Contributors follow one error convention (Priority: P2)

**Goal**: Typed errors everywhere; catch-all errors rejected in library code.

**Independent Test**: quickstart.md §5 (the `anyhow` half).

### Tests for User Story 2

- [X] T012 [P] [US2] Extend `crates/xtask/tests/source_rules.rs` for `untyped-error` and `SourceFile::is_library_code`: `use anyhow::Result;`, `anyhow::Result<()>` in a signature, `eyre::Report`, `color_eyre::Result`, `Box<dyn std::error::Error>`, and `Box<dyn Error + Send + Sync>` in a library file are findings with the right line and a message pointing to `docs/contributing/observability.md`; the same in `src/main.rs`, `src/bin/x.rs`, `tests/`, and `crates/xtask/src/` are not; `#[derive(thiserror::Error)]` and `Box<dyn Fn()>` are not (contracts/xtask-rules.md; FR-002, SC-004)

### Implementation for User Story 2

- [X] T013 [US2] Add `SourceFile::is_library_code` to `crates/xtask/src/workspace.rs` and the `untyped-error` rule to `crates/xtask/src/source_rules.rs` (data-model.md "Source rules")
- [X] T014 [US2] Write `docs/contributing/observability.md` sections "Errors" (thiserror enums, one variant per kind, context fields, `#[source]`, no restating the cause, binaries map variants to exit statuses) and "Exit statuses" (the table, never renumbered); link it from `docs/contributing/engineering-standards.md` and list the new source rule there

**Checkpoint**: an `anyhow` use in a library crate fails `cargo xtask check`

---

## Phase 5: User Story 3 - Contributors instrument code and test it (Priority: P3)

**Goal**: The `Metrics` port, catalogue, test capture, and the sample instrumented operation.

**Independent Test**: `cargo test -p testkit --test telemetry` and `--test metrics_conformance`.

### Tests for User Story 3

- [X] T015 [P] [US3] Contract tests in `crates/application/tests/telemetry.rs`: descriptor and `Label` accessors; `Unit::ucum`; `Metric` accessors and `kind`; `catalogue_findings` reports each name rule of data-model.md "Name rules" with one case each and is empty for `CATALOGUE`; every `CATALOGUE` name appears in the metric table of `docs/contributing/observability.md` (`include_str!`); `&M` forwards to `M` (data-model.md `Counter.name`, `Counter.labels`, `Label.key`, `Label.value`)
- [X] T016 [P] [US3] Tests in `crates/testkit/tests/metrics_conformance.rs`: `conformance::metrics::check` passes for `FakeMetrics`, and fails with a message for wrapper implementations that break each rule (lost counter additions, lost labels, gauge not last-value, invalid values kept)
- [X] T017 [P] [US3] Tests in `crates/testkit/tests/telemetry.rs`: the sample instrumented operation (span with fields and a child span, events at two levels, one histogram record through the port) captured with `capture` (FR-007, FR-009), asserting span names, parents, fields (including fields added with `record`), event level, target, message, fields, enclosing spans, and the recorded metric (SC-002); two threads capturing at once each see only their own telemetry

### Implementation for User Story 3

- [X] T018 [US3] Implement `Unit`, `Counter`, `Histogram`, `Gauge`, `Label`, `Metric`, `MetricKind`, the `Metrics` trait with the `&M` impl in `crates/application/src/telemetry.rs`, and `catalogue.rs` with `COMMAND_DURATION`, `CATALOGUE`, `catalogue_findings`; export from `crates/application/src/lib.rs`
- [X] T019 [US3] Implement `FakeMetrics` and `Recorded` in `crates/testkit/src/fakes/metrics.rs` (a `Mutex` with its reason on the item) and `conformance::metrics::check` in `crates/testkit/src/conformance/metrics.rs`
- [X] T020 [US3] Implement `telemetry::capture` and `Captured`, `CapturedSpan`, `CapturedEvent` in `crates/testkit/src/telemetry.rs` with a capture layer under `tracing::subscriber::with_default`
- [X] T021 [US3] Tests then implementation of `OtelMetrics`: `crates/adapter-telemetry/tests/metrics_conformance.rs` runs the conformance suite against `OtelMetrics` created with `OtelMetrics::new` on a provider whose periodic reader feeds the SDK's `InMemoryMetricExporter` (add `opentelemetry_sdk` with the `testing` feature to the crate's dev-dependencies), read back after `force_flush`; `crates/adapter-telemetry/src/metrics.rs` creates every instrument from `CATALOGUE` at construction, records through them, ignores metrics not in the catalogue and invalid values; `Telemetry::metrics` returns it (disabled provider when export is off)
- [X] T022 [US3] Record `whisper.command.duration` with `command` and `outcome` labels around each command in `crates/whisper/src/main.rs` through `Telemetry::metrics`; its delivery is verified by T033
- [X] T023 [US3] Write `docs/contributing/observability.md` sections "Spans and events" (naming `whisper.<area>.<operation>`, fields, levels and what each is for, application instruments use cases, `domain` never does), "Metrics" (naming and unit rules, labels from fixed sets, the catalogue table), and "Instrumenting a use case" (the T017 sample and how to assert on it)

**Checkpoint**: the sample test passes; the catalogue test ties code and docs together

---

## Phase 6: User Story 4 - Sensitive values never reach telemetry or error messages (Priority: P4)

**Goal**: `Sensitive<T>` and its use in diagnostics.

**Independent Test**: `cargo test -p domain --test sensitive`; quickstart.md §3 redaction check.

### Tests for User Story 4

- [X] T024 [P] [US4] Contract tests in `crates/domain/tests/sensitive.rs`: `{}`, `{:?}`, `{:#?}`, `{:>20}` give exactly `[redacted]`; a `#[derive(Debug)]` struct holding one shows `[redacted]`; an error whose `Display` includes one shows `[redacted]`; `expose`, `into_exposed`, `From`, `Clone`; compile-fail doctests on `Sensitive` show it cannot be compared or used where `serde::Serialize` is required, with `serde` added to `crates/domain/Cargo.toml` dev-dependencies only (data-model.md `Sensitive.value`; FR-010)
- [X] T025 [P] [US4] Extend `crates/adapter-telemetry/tests/subscriber.rs` and `crates/whisper/tests/diagnostics.rs`: a `Sensitive` span field, event field, and error-chain message show `[redacted]` in human and JSON output, and `self-test-secret` never appears in any output of any `self-test` run (SC-003)

### Implementation for User Story 4

- [X] T026 [US4] Implement `Sensitive<T>` and `REDACTED` in `crates/domain/src/sensitive.rs`, exported from `crates/domain/src/lib.rs`
- [X] T027 [US4] Add the `secret = Sensitive::new("self-test-secret")` field to the self-test events and the innermost error of the `--fail` chain in `crates/whisper/src/self_test.rs`; write the "Sensitive values" section of `docs/contributing/observability.md`

**Checkpoint**: no output of the test suite contains the self-test secret

---

## Phase 7: User Story 5 - Library code never prints directly (Priority: P5)

**Goal**: The `direct-print` rule.

**Independent Test**: quickstart.md §5 (the `println!` half).

### Tests for User Story 5

- [X] T028 [P] [US5] Extend `crates/xtask/tests/source_rules.rs` for `direct-print`: `println!`, `eprintln!`, `print!`, `eprint!`, `dbg!` in a library file are findings with the right line; the same in `src/main.rs`, `src/bin/`, `tests/`, and `crates/xtask/src/` are not; `writeln!(out, …)` is not (contracts/xtask-rules.md; FR-011, SC-004)

### Implementation for User Story 5

- [X] T029 [US5] Add the `direct-print` rule to `crates/xtask/src/source_rules.rs`; list it in `docs/contributing/engineering-standards.md` and in `docs/contributing/observability.md` "Output"

**Checkpoint**: a `println!` in a library crate fails `cargo xtask check`

---

## Phase 8: User Story 6 - Operators send metrics and traces to their collector (Priority: P6)

**Goal**: Opt-in OTLP/HTTP export with bounded memory and flush.

**Independent Test**: quickstart.md §4.

### Tests for User Story 6

- [X] T030 [P] [US6] Tests in `crates/testkit/tests/collector.rs`: `TestCollector::start` decodes a metrics and a traces request built with `opentelemetry-proto` and posted over `std::net::TcpStream`, answering 200; other paths get 404; `start_unresponsive` accepts and never answers; `endpoint` is a loopback `http://` URL
- [X] T031 [P] [US6] Extend `crates/adapter-telemetry/tests/settings.rs` for `CollectorEndpoint::parse` and `signal_url`: `localhost`, `127.0.0.1`, `127.1.2.3`, `[::1]` accepted; a remote host rejected without `allow_insecure_remote` and accepted with it; `https` rejected with the TLS message; invalid URLs, a missing host, and non-HTTP schemes rejected naming the URL; trailing slash and base path handled (data-model.md `CollectorEndpoint`)
- [X] T032 [P] [US6] Tests in `crates/adapter-telemetry/tests/export.rs` against `TestCollector`: metrics arrive with `service.name`, `service.version`, and a 32-hex-digit `service.instance.id`; spans arrive only with `spans` set, with the child's parent id equal to the parent's span id; a `Sensitive` span field arrives as `[redacted]`; an unresponsive collector makes `shutdown(500 ms)` return `TimedOut` within 750 ms; a refused port returns within the deadline and an export-failure warning reaches the diagnostics writer once (FR-015)
- [X] T033 [P] [US6] Process tests in `crates/whisper/tests/export.rs`: without an endpoint the collector receives nothing; `--otlp-endpoint` and `WHISPER_OTLP_ENDPOINT` deliver `whisper.command.duration` with `command = self-test`; `--otlp-spans` delivers `whisper.self_test` and its child with the parent link (SC-007); an unresponsive collector leaves the exit status unchanged and the run within 2 s of a run without export (SC-008); `https://` and a remote `http://` without `--otlp-allow-insecure-remote` exit 2; with it, a remote endpoint is accepted

### Implementation for User Story 6

- [X] T034 [US6] Implement `TestCollector`, `Received`, and the decoded types in `crates/testkit/src/collector.rs` (research R12)
- [X] T035 [US6] Implement `CollectorEndpoint`, `Signal`, `EndpointError`, and `ExportSettings` in `crates/adapter-telemetry/src/endpoint.rs` (data-model.md `CollectorEndpoint`, `ExportSettings`)
- [X] T036 [US6] Implement export in `crates/adapter-telemetry/src/export.rs`: resource from `ServiceIdentity`; OTLP/HTTP metric exporter with a periodic reader and, when `spans` is set, a span exporter with the batch processor and a `tracing-opentelemetry` layer filtered to exclude `opentelemetry*` targets; 1 s request timeout; `shutdown` shuts both providers down on a separate thread and waits until the deadline; use the SDK's bounded batch queue (2,048 spans) and metric cardinality limit, documented in T037; wire into `Telemetry::init`, `metrics`, and `TelemetryError` (research R4, R5; FR-014, FR-015, FR-016)
- [X] T037 [US6] Wire `--otlp-endpoint`, `--otlp-spans`, and `--otlp-allow-insecure-remote` into `TelemetrySettings` in `crates/whisper/src/cli.rs` and `main.rs`, with endpoint errors as usage errors; write the "Export" section of `docs/contributing/observability.md` (options, variables, what is sent, the memory and time bounds, no TLS yet; FR-001)

**Checkpoint**: quickstart.md §4 passes against the test collector

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T038 [P] Update arc42: `docs/arc42/05_building_block_view.md` (crate structure: `adapter-telemetry`), `07_deployment_view.md` (optional collector on the host), `08_crosscutting_concepts.md` 8.10 and 8.11 (point to `docs/contributing/observability.md`, exit statuses, redaction, bounded export), `09_architecture_decisions.md` (index row and §9.44 AD-043 "Observe through `tracing`, a metrics port, and OTLP push"), `11_risks_and_technical_debt.md` (TD-14 "No TLS to telemetry collectors")
- [X] T039 [P] Update `docs/contributing/engineering-standards.md`: dependency notes (telemetry crates, `syn` 2 skip), the `telemetry-backend` banned category, and the conventions link; update `CONTRIBUTING.md` with a pointer to `docs/contributing/observability.md`
- [X] T040 Run `cargo xtask check`; fix every finding until all guardrails pass with merged-equivalent 100 % coverage locally
- [X] T041 Run quickstart.md §1–§6 by hand on macOS and record the results in `progress.md` Notes
- [X] T042 Verify on GitHub after the user approves pushing: CI `check (linux)`, `check (macos)`, `check (windows)`, and `coverage` pass on the pull request

---

## Dependencies & Execution Order

- **Setup (T001–T003)** → **Foundational (T004–T005)** → user stories.
- **US1 (T006–T011)** first: it creates `Telemetry` and the `whisper` modules the others extend.
- **US2 (T012–T014)** and **US5 (T028–T029)** touch only `xtask` and docs; they can run any time
  after Foundational, but share `source_rules.rs`, so not at the same time.
- **US3 (T015–T023)** needs US1 (`Telemetry`, `main.rs`).
- **US4 (T024–T027)** needs US1 (self-test) for T025 and T027; T024 and T026 can start any time.
- **US6 (T030–T037)** needs US1 and US3 (`OtelMetrics`), and US4 for the redaction export check.
- **Polish (T038–T042)** last.

Within each story, tests are written first and fail before the implementation.

## Parallel Example: User Story 1

```text
T006 settings tests   ┐
T007 subscriber tests ├─ in parallel (different files)
T008 whisper tests    ┘
then T009 → T010 → T011
```

## Implementation Strategy

1. **MVP:** Setup, Foundational, US1 — operators get the error report, exit statuses, and
   diagnostics.
2. Add US2 and US5 (guardrails), then US3 (metrics and capture), then US4 (redaction), then US6
   (export).
3. Each checkpoint runs `cargo xtask check`; coverage stays at 100 % after every story.
