# Implementation Plan: Observability and Typed Errors

**Branch**: `003-observability-errors` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/003-observability-errors/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow. It is the WhisperCMS project override of the Spec Kit core template and follows `.specify/memory/constitution.md`, which is authoritative.

## Summary

Give every crate one way to report failures and one way to be observed, and make `whisper` the
first user of both.

- **Errors:** library crates use `thiserror` enums that keep context and cause. Binaries render
  `error:` and `caused by:` lines and exit with a documented `sysexits` status. Two new `xtask`
  source rules reject catch-all errors and direct printing in library code.
- **Spans and events:** `tracing`, installed once by `whisper` through a new adapter crate,
  `adapter-telemetry`. Output is human-readable or JSON on standard error, filtered by
  `--log`/`WHISPER_LOG`.
- **Metrics:** a `Metrics` port with typed descriptors and a single catalogue in `application`,
  implemented with OpenTelemetry in `adapter-telemetry`.
- **Export:** off by default. With `--otlp-endpoint`, metrics (and spans with `--otlp-spans`) are
  pushed over OTLP/HTTP, with bounded memory and a bounded flush at exit.
- **Redaction:** `domain::Sensitive<T>` shows `[redacted]` in every text form.
- **Test support:** `testkit` captures spans, events, and metrics per test, fakes the port with a
  conformance suite, and provides a test OTLP collector.

## Technical Context

**Language/Version**: Rust, the stable release pinned in `rust-toolchain.toml`, edition 2024; safe Rust only (Principle XIV), functional style (Principle XV); tooling per `docs/contributing/engineering-standards.md`

**Primary Dependencies**: `thiserror` 2, `tracing` 0.1, `tracing-subscriber` 0.3, `opentelemetry`/`opentelemetry_sdk`/`opentelemetry-otlp` 0.33, `tracing-opentelemetry` 0.34; dev-only `opentelemetry-proto` 0.33 and `prost` 0.14; `clap` gains its `env` feature in `whisper` (Dependency Register)

**Storage**: N/A

**Testing**: Contract tests in each crate's `tests/` directory and doctests (Principle XVI); 100 % line/region/function coverage merged across platforms, no exclusions (Principle XVII); process tests for `whisper`; a loopback test collector for export; a conformance suite for the `Metrics` port

**Target Platform**: Server binary and `adapter-telemetry`: macOS, Windows, Linux. `domain` and `application` changes also build for Android, iOS, iPadOS (the existing `mobile` guardrail).

**Project Type**: domain (`Sensitive`), application (`Metrics` port, catalogue), adapter (new `adapter-telemetry`), testkit, binary (`whisper`), tooling (`xtask`)

**Performance Goals**: Diagnostics set-up adds < 10 ms to start-up (SC-005); with an unreachable collector, a run takes at most 2 s longer (SC-008); a disabled log callsite costs one cached check

**Constraints**: Nothing leaves the machine unless an endpoint is configured; no TLS to collectors yet (research R4, TD-14); `domain` and `application` never reach a telemetry backend (FR-012); no OpenTelemetry global providers

**Scale/Scope**: One metric in the catalogue; later features add theirs

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design. Any "No" must be justified in Complexity Tracking or the plan is rejected. Principles VII and IX admit no deviation.*

| # | Check | Principle | Answer |
|---|-------|-----------|--------|
| 1 | Priority served, and impact on every higher priority | VII | Safety (redaction, typed errors, contained export) and DX (one convention, testable telemetry). Performance is bounded by SC-005 and SC-008, and a disabled log callsite costs one cached check. No other effect. |
| 2 | Evidence that new abstractions are zero-cost | VIII | `Metrics` is a generic port (static dispatch), and `Sensitive<T>` is a newtype with no runtime cost. SC-005 is measured by a test. Benchmarks start with feature 10. |
| 3 | Crates added or changed, circle of each, edges inward | I | `domain` (domain), `application` (application → domain), new `adapter-telemetry` (adapter → application, domain), `testkit` (testkit → application, domain), `whisper` (binary → adapter-telemetry, application, domain), `xtask` (tooling, no edges). All edges point inward, and the `dependency-graph` guardrail checks them. |
| 4 | New `dyn` uses | II | One, required by a library trait: `testkit`'s capture layer implements `tracing::field::Visit::record_debug(&mut self, &Field, &dyn Debug)` (Dispatch Register; allowlisted). Otherwise none written. Walking `Error::source()` uses std's trait object by inference, and `tracing::Dispatch` holds the subscriber internally. Both are library APIs, not our dispatch. |
| 5 | New dependencies | III | Dependency Register. Every crate is MIT or Apache-2.0 with no advisories. One `deny.toml` skip: `syn` 2, for the build-time `prost-derive`. |
| 6 | Data stores | IV | N/A. |
| 7 | Extension write paths | V | N/A. |
| 8 | No model on the request path | VI | Yes: no request path or model code. |
| 9 | Trust boundaries and capabilities | IX | Telemetry is a new outbound flow, and it is off by default: no connection opens without `--otlp-endpoint` or `WHISPER_OTLP_ENDPOINT`. Plain HTTP to a non-loopback host needs explicit consent, and `https` is refused until TLS exists. `Sensitive` values are redacted in every log, span, export, and error. Exported resources carry only service name, version, and a random instance id, with no hostnames, paths, or user data. No extension is involved. |
| 10 | Content/configuration only through Git | X | N/A: telemetry settings are per-run instance settings, not site configuration. |
| 11 | Deterministic, no global mutable state | XI | Yes. `whisper` installs the subscriber once, before any work, with `set_global_default`, which cannot be replaced afterwards (research R2). This is write-once, not mutable. No OpenTelemetry globals are used, and metric instruments are created once from the catalogue. Tests use thread-scoped subscribers. |
| 12 | Administration local-first | XII | Yes: diagnostics are local, export is optional, and an unreachable collector changes nothing (SC-008). |
| 13 | Tracing, typed errors, containment | XIII | This feature delivers XIII.2's baseline: spans with parents, structured events, and metrics with a catalogue. Typed errors are enforced by `untyped-error`. Export failures are contained (FR-013, FR-015). Circuit breaking, retries, and graceful shutdown come in features 07 and 18. |
| 14 | New `unsafe` | XIV | None. |
| 15 | Pure logic, no panics, documented | XV | Yes. `Sensitive`, descriptors, catalogue checks, filter and endpoint parsing, and error rendering are pure functions with typed errors. I/O is confined to `adapter-telemetry`, `testkit::collector`, and `whisper`. `FakeMetrics` uses a `Mutex` (interior mutability in `testkit`, reason stated on the item). |
| 16 | Contracts and their tests | XVI | `contracts/library-api.md`, `contracts/whisper-cli.md`, `contracts/xtask-rules.md`. The new `Metrics` port has `testkit::fakes::FakeMetrics` and `testkit::conformance::metrics`, run against the fake and against `OtelMetrics`. |
| 17 | 100 % coverage through contracts, no exclusions | XVII | Yes. Export paths are reached through the test collector, and error paths through invalid settings and unreachable collectors. SDK errors that cannot be provoked are not wrapped in their own arms (research R4 and R5; coverage lesson from feature 01). |
| 18 | Platforms and how each is built and tested | XVIII | Everything builds and tests on macOS, Windows, and Linux in CI. The `domain` and `application` changes build for every mobile target through `mobile`. The test collector uses only `std::net` on a loopback port, so it runs on every desktop runner. |
| 19 | Within core scope | Scope | Yes: Principle XIII requires observability in core. Dashboards and analytics stay out of core. |
| 20 | Quality targets affected | Targets | Start-up (SC-005, timed test), run time with export (SC-008, process test), coverage (100 %). |
| 21 | Merge gates switched on / not applicable | Gates | **Applies:** fmt, clippy, tests and doctests on every desktop platform, merged coverage, mobile builds, dependency graph (now including `telemetry-backend`), allowlists, source rules (now including `untyped-error` and `direct-print`), deny, audit, and arc42 updated. **N/A:** Miri (no `unsafe`). **Not yet applicable:** benchmarks (10), index-rebuild equivalence (17), request-path invariants (18), mobile device tests (41), model-disabled suite (68). |
| 22 | arc42 sections and diagrams | Docs | 05 (new adapter crate in the crate structure), 07 (optional collector), 08.10 and 08.11 (point to `docs/contributing/observability.md`; exit statuses; redaction), 09 (new AD-043 "Observe through `tracing`, a metrics port, and OTLP push"), 11 (new TD-14 "No TLS to telemetry collectors"). No diagram changes. |

## Spec amendments

Found during research and approved with the plan on 2026-12-17; applied to spec.md.

- **FR-015:** "dropping the oldest and counting what it dropped" becomes "dropping what does not
  fit and reporting how much it dropped". The OpenTelemetry batch processor rejects new spans when
  its queue is full and logs the count (research R5).
- **Edge case (insecure transport):** add "an `https` endpoint is refused until TLS support is
  added (TD-14)" (research R4).

## Contracts

| Contract | Crate | Kind | Documented behavior and errors |
|----------|-------|------|--------------------------------|
| `Sensitive<T>`, `REDACTED` | domain | public type | Redacted in `Debug`/`Display`; explicit `expose` |
| `Metrics` | application | port trait | add / record / set; never fails; invalid values dropped |
| `Counter`, `Histogram`, `Gauge`, `Label`, `Unit`, `Metric`, `MetricKind` | application | public types | data-model.md descriptor rules |
| `catalogue::CATALOGUE`, `COMMAND_DURATION`, `catalogue_findings` | application | public items | Name rules; catalogue is complete and valid |
| `LogFilter`, `LogFormat`, `CollectorEndpoint`, `Signal`, `ExportSettings`, `ServiceIdentity`, `TelemetrySettings` | adapter-telemetry | public types | Parsing errors name the value and accepted values |
| `Telemetry::init`, `dispatch`, `metrics`, `shutdown`, `ShutdownOutcome`, `OtelMetrics`, error enums | adapter-telemetry | public fn | Bounded shutdown; export only when configured |
| `FakeMetrics`, `Recorded`, `conformance::metrics::check` | testkit | fake / conformance | Port behavior |
| `telemetry::capture`, `Captured*` | testkit | public fn | Per-thread capture of spans, events, metrics |
| `collector::TestCollector`, `Received` | testkit | public type | OTLP/HTTP receiver on loopback |
| Global options, hidden `self-test`, exit statuses, error report | whisper | CLI | `contracts/whisper-cli.md` |
| `untyped-error`, `direct-print`, `SourceFile::is_library_code`, `Category::TelemetryBackend` | xtask | CLI / public fn | `contracts/xtask-rules.md` |

## Dependency Register

| Crate | Used by | Purpose | Why this crate (maintenance, licence, advisories, unsafe usage) |
|-------|---------|---------|-------------------------------------------------------------------|
| `thiserror` 2 | adapter-telemetry, whisper; any library crate from now on | Derive `Error`, `Display`, `From` for typed errors | dtolnay; MIT/Apache-2.0; no advisories; compile-time derive, nothing in public APIs |
| `tracing` 0.1 (`std`, `attributes`) | adapter-telemetry, testkit, whisper; `application` from its first use case | Spans and events | tokio-rs; MIT; no advisories; the ecosystem standard, named in arc42 8.10; builds on every mobile target |
| `tracing-subscriber` 0.3 (`registry`, `fmt`, `json`, `env-filter`, `ansi`) | adapter-telemetry, testkit | Subscriber, filter, human and JSON formats, capture layer | tokio-rs; MIT; no advisories |
| `opentelemetry` 0.33, `opentelemetry_sdk` 0.33 (`trace`, `metrics`) | adapter-telemetry | Metric instruments, providers, batch processing | OpenTelemetry project; Apache-2.0; no advisories; explicit providers, no globals |
| `opentelemetry-otlp` 0.33 (`http-proto`, `reqwest-blocking-client`, `trace`, `metrics`) | adapter-telemetry | OTLP/HTTP protobuf exporter | Same project; Apache-2.0. Brings Tokio, Hyper, and Reqwest into this adapter only (kept out of the core by the banned list). No TLS: research R4 |
| `tracing-opentelemetry` 0.34 (default features off) | adapter-telemetry | Turn `tracing` spans into OTLP spans | tokio-rs/OpenTelemetry; MIT; no advisories |
| `opentelemetry-proto` 0.33, `prost` 0.14 | testkit (dev-only use by tests) | Decode what the test collector receives | Same project; Apache-2.0. `prost-derive` uses `syn` 2, hence the one `deny.toml` skip |
| `clap` `env` feature | whisper | Environment variables for options | Existing dependency, no new crates |

## Dispatch and Unsafe Register

| Location | `dyn` or `unsafe` | Why the safe/static alternative is impossible | Allowlist entry / Miri coverage |
|----------|-------------------|-----------------------------------------------|---------------------------------|
| `testkit::telemetry` (`Fields::record_debug`) | `&dyn fmt::Debug` | `tracing::field::Visit::record_debug` is declared with this parameter; implementing the trait to capture field values requires it. Found during implementation (T020). | `[[dyn]]` entry in `allowlist.toml` |

No `unsafe`. See row 4 for trait objects used only inside libraries.

## Project Structure

### Documentation (this feature)

```text
specs/003-observability-errors/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── library-api.md
│   ├── whisper-cli.md
│   └── xtask-rules.md
├── checklists/requirements.md
├── progress.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── domain/
│   ├── src/lib.rs, src/sensitive.rs           # Sensitive<T>, REDACTED
│   └── tests/sensitive.rs
├── application/
│   ├── src/lib.rs, src/telemetry.rs           # Metrics port, descriptors, Label, Unit
│   ├── src/telemetry/catalogue.rs             # CATALOGUE, COMMAND_DURATION, catalogue_findings
│   └── tests/telemetry.rs
├── adapter-telemetry/                         # new adapter crate
│   ├── Cargo.toml
│   ├── src/lib.rs, settings.rs, endpoint.rs, subscriber.rs, export.rs, metrics.rs
│   └── tests/settings.rs, subscriber.rs, export.rs, metrics_conformance.rs
├── testkit/
│   ├── src/fakes/metrics.rs, src/conformance/metrics.rs
│   ├── src/telemetry.rs, src/collector.rs
│   └── tests/metrics_conformance.rs, telemetry.rs, collector.rs
├── whisper/
│   ├── src/main.rs, cli.rs, report.rs, self_test.rs
│   └── tests/cli.rs (extended), diagnostics.rs, export.rs
└── xtask/
    ├── banned-core-crates.toml                # + telemetry-backend entries
    ├── src/source_rules.rs, workspace.rs, dependency_graph.rs
    └── tests/source_rules.rs, dependency_graph.rs (extended)
docs/
├── observability.md                           # new: the conventions (FR-001)
├── engineering-standards.md                   # links to it; new source rules; dependency notes
└── arc42/05, 07, 08, 09, 11
deny.toml                                      # syn 2 skip with reason
Cargo.toml                                     # workspace dependencies
```

**Structure Decision**: Adds `adapter-telemetry` in the adapter circle, with edges
`adapter-telemetry → application, domain` and `whisper → adapter-telemetry`. `testkit` gains
third-party dependencies but no new workspace edges. The `whisper` code is split into modules but
stays a binary-only crate, tested through its process (feature 01 practice).

## Complexity Tracking

No deviations. Row 11's write-once subscriber is answered Yes, with its reasoning in research R2,
for you to confirm at plan review.
