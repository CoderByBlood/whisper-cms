# Research: Observability and Typed Errors

Decisions for feature 03. Versions were checked on 2026-12-17 with `cargo search`, and the
candidate dependency set was resolved in a scratch crate and checked with the workspace's
`deny.toml`.

## R1. Spans and events: the `tracing` facade

- **Decision:** Code emits spans and events with `tracing` 0.1 (`std`, `attributes`). Only the
  composition root (the binary) installs a subscriber, built by `adapter-telemetry` from
  `tracing-subscriber` 0.3 (`registry`, `fmt`, `json`, `env-filter`, `ansi`). Tests install a
  capturing subscriber for the duration of one closure (`tracing::subscriber::with_default`), which
  is scoped to the current thread, so parallel tests see only their own telemetry (FR-009).
- **Rationale:** `tracing` is the Rust ecosystem's standard, is what arc42 8.10 names, carries span
  parents (FR-007), costs a disabled-callsite check when nothing listens, and builds for every
  mobile target. Its macros are no-ops without a subscriber, so `application` stays deterministic.
- **Alternatives considered:** `log` (no spans); calling OpenTelemetry's API directly (no
  structured local logs, heavier at every call site).

## R2. Installing the subscriber: once, at startup

- **Decision:** `whisper` builds the subscriber before any work and installs it with
  `tracing::subscriber::set_global_default`, which succeeds only once and can never be replaced.
  Tests never install a global subscriber.
- **Rationale:** OpenTelemetry's exporters run on their own threads and report export failures and
  dropped spans as `tracing` events (the `internal-logs` feature). A thread-scoped subscriber would
  lose them, breaking FR-015's warning. A value set once before any work and never changed is not
  *mutable* global state (Principle XI.5); this is recorded in the plan's Constitution Check.
- **Alternatives considered:** running all work inside a thread-scoped dispatcher (loses exporter
  warnings, and every thread the server starts in feature 18 would need the dispatcher passed in);
  OpenTelemetry's `global` providers (mutable, replaceable globals: rejected).

## R3. Metrics: a port in `application`, implemented with OpenTelemetry

- **Decision:** `application::telemetry` defines the `Metrics` port (add to a counter, record a
  histogram value, set a gauge), typed metric descriptors (`Counter`, `Histogram`, `Gauge`, each
  with a name, unit, description, and label keys), `Label` with `&'static str` keys and values, and
  the metric catalogue (every descriptor, in one list). `adapter-telemetry` implements the port with
  `opentelemetry_sdk` 0.33, creating every instrument from the catalogue at start-up. `testkit` has
  the fake and the conformance suite.
- **Rationale:** Recording a metric is a side effect, so it goes behind a port (Principle XV.2) with
  static dispatch (II). Label values of type `&'static str` make high-cardinality labels such as a
  page path impossible to pass (spec edge case). Creating instruments from the catalogue makes the
  catalogue the only way to define a metric, so it cannot fall out of date (FR-008). No meter is
  global.
- **Alternatives considered:** the `metrics` crate facade (global recorder; a second facade beside
  `tracing`; its OpenTelemetry bridge is less mature); metrics as specially named `tracing` events
  through `tracing-opentelemetry`'s `MetricsLayer` (labels lose their types, no units, and every
  label key must be a static field name at the call site).

## R4. Export protocol and transport: OTLP over HTTP with protobuf

- **Decision:** `opentelemetry-otlp` 0.33 with `http-proto` and `reqwest-blocking-client`, plus
  `tracing-opentelemetry` 0.34 for spans. Export is built only when an endpoint is configured.
  Metrics use a periodic reader (60 s interval, plus a final flush at exit); spans use the batch
  processor with its bounded queue (2,048 spans). Plain `http://` only in this feature: an
  `https://` endpoint is a usage error saying TLS is not supported yet. A non-loopback `http://`
  endpoint needs the explicit insecure-remote setting (spec edge case).
- **Rationale:** OTLP is the vendor-neutral standard (FR-014), accepted by the OpenTelemetry
  Collector, Grafana Alloy, Jaeger, Prometheus's OTLP receiver, and most vendors' agents.
  HTTP/protobuf on port 4318 needs no async runtime in our code: the SDK's batch processor and
  periodic reader run on their own threads with a blocking client. The scratch resolution with TLS
  (`reqwest-rustls`) pulled in `aws-lc-sys` (a C and CMake build), a `CDLA-Permissive-2.0` licence
  that `deny.toml` rejects, and duplicate `getrandom` and `r-efi` versions. Without TLS, licences
  and advisories are clean and the only duplicate is `syn` (R9). The usual deployment runs a
  collector agent on the same host, which forwards over TLS.
- **Alternatives considered:** gRPC (`tonic`, needs a Tokio runtime in our code); OTLP/JSON
  (larger payloads, same dependencies); TLS through `native-tls` (OpenSSL on Linux as a system
  dependency). TLS to a remote collector is recorded as technical debt in arc42 11 (TD-14), to be
  added when a deployment needs it.

## R5. Bounded export at exit

- **Decision:** The OTLP exporter's request timeout is 1 s. At exit, `Telemetry::shutdown(deadline)`
  shuts the trace and meter providers down on a separate thread and waits for it at most until the
  deadline (1.5 s from `whisper`), then returns without waiting further; the process exits normally.
  Spans that do not fit the batch queue are dropped, and the SDK reports the first drop and, at
  shutdown, the total dropped, as warnings.
- **Rationale:** `SdkMeterProvider::shutdown_with_timeout` ignores its timeout in 0.33, so only an
  outer deadline bounds the wait (SC-008: at most 2 s longer with an unreachable collector). The
  batch processor drops spans that arrive when its queue is full rather than the oldest ones; it
  counts them and logs the count once at the first drop and once at shutdown. The spec's
  "dropping the oldest" is amended to "dropping what does not fit" (plan, Spec amendments).
- **Alternatives considered:** a custom span processor that evicts the oldest (more code for no
  operator benefit); unbounded waits (breaks SC-008).

## R6. Diagnostic output and filtering

- **Decision:** Diagnostics go to standard error. The human format is `tracing-subscriber`'s
  compact format, coloured only when standard error is a terminal and `NO_COLOR` is unset. The
  structured format is JSON, one object per line, with `timestamp`, `level`, `target`, `fields`
  (including `message`), and `spans` (the list of enclosing spans with their names and fields). The
  filter grammar is ours, parsed into `tracing-subscriber`'s `EnvFilter`: a comma-separated list of
  directives, each `<level>` or `<target>=<level>`, level one of `off`, `error`, `warn`, `info`,
  `debug`, `trace`; default `warn`. Unknown targets are accepted (spec edge case); a bare word that
  is not a level is rejected.
- **Rationale:** `EnvFilter` alone would accept `loud` as a target name and silently enable nothing
  useful; parsing our own small grammar lets an invalid level fail as a usage error naming the value
  and the accepted ones (US1 scenario 5). Write errors on standard error are ignored by the
  formatter, so losing diagnostics never changes the outcome (FR-013).
- **Alternatives considered:** passing the string straight to `EnvFilter` (accepts typos);
  per-component flags (more options, same expressiveness).

## R7. Command-line and environment settings

- **Decision:** Global options of `whisper`, each with an environment variable that the option
  overrides (clap's `env` feature):

  | Option | Environment variable | Default |
  | ------ | -------------------- | ------- |
  | `--log <FILTER>` | `WHISPER_LOG` | `warn` |
  | `--log-format <human\|json>` | `WHISPER_LOG_FORMAT` | `human` |
  | `--otlp-endpoint <URL>` | `WHISPER_OTLP_ENDPOINT` | none: no export |
  | `--otlp-spans` | `WHISPER_OTLP_SPANS` | off |
  | `--otlp-allow-insecure-remote` | `WHISPER_OTLP_ALLOW_INSECURE_REMOTE` | off |

  Export is built only from these settings. The standard `OTEL_EXPORTER_OTLP_*ENDPOINT` variables
  never enable export on their own.
- **Rationale:** FR-006 and FR-014 require an option and a variable with the option winning, which
  clap provides. A `WHISPER_` prefix keeps operators from enabling export by accident through a
  variable set for another program. These settings are per-run instance settings; feature 04 may
  later also read them from local instance settings.
- **Alternatives considered:** configuring export in site configuration (it is per-instance and
  must work before configuration loads); honouring `OTEL_EXPORTER_OTLP_ENDPOINT` (enables export
  without a WhisperCMS-specific decision).

## R8. Typed errors and exit statuses

- **Decision:** Library crates define error enums with `thiserror` 2: one variant per failure kind,
  fields for the context, `#[source]` for the cause. `anyhow` and other catch-all error types are
  allowed only in binaries and `xtask` (source rule `untyped-error`). Binaries map each top-level
  error variant to an exit status and render the error as one `error:` line and one `caused by:`
  line per `source()`. Exit statuses follow BSD `sysexits.h` where one exists:

  | Status | Meaning |
  | ------ | ------- |
  | 0 | success |
  | 1 | failure: an internal or otherwise unclassified error |
  | 2 | usage error: invalid options or arguments |
  | 65 | invalid input (`EX_DATAERR`) |
  | 69 | an external resource is unavailable (`EX_UNAVAILABLE`) |
  | 78 | invalid configuration (`EX_CONFIG`) |

- **Rationale:** `thiserror` generates exactly the hand-written `Display`, `Error`, and `From`
  code, with no runtime cost and no types in public APIs (FR-002). `sysexits` numbers are familiar
  to operators and service managers; 2 matches clap. Splitting configuration (78) from input (65)
  lets an operator tell "fix the settings" from "fix the data".
- **Alternatives considered:** `anyhow` everywhere (callers cannot match on kinds); `snafu` (more
  ceremony for the same result); exit status 1 for every failure (operators cannot script on it).

## R9. Dependency policy

- **Decision:** New workspace dependencies: `thiserror` 2, `tracing` 0.1, `tracing-subscriber` 0.3,
  `opentelemetry` 0.33, `opentelemetry_sdk` 0.33, `opentelemetry-otlp` 0.33, `tracing-opentelemetry`
  0.34; dev-only: `opentelemetry-proto` 0.33 (`gen-tonic-messages`, `trace`, `metrics`) and
  `prost` 0.14, to decode what the test collector receives. `deny.toml` gains one `skip` entry:
  `syn` 2, used only by the build-time `prost-derive` while the rest of the workspace uses `syn` 3,
  to be removed when `prost` moves to `syn` 3. Implementation (T003) found two more duplicates,
  both Windows-only bindings: `windows-sys` 0.61 and `windows-link` 0.2, used by Tokio's stack
  (`mio`, `socket2`, `tokio`) while `clap` uses 0.101; they get `skip` entries too, to be removed
  when Tokio upgrades. A new banned-crate category, `telemetry-backend`,
  keeps `tracing-subscriber`, `opentelemetry_sdk`, `opentelemetry-otlp`, and
  `tracing-opentelemetry` out of `domain` and `application` (FR-012).
- **Rationale:** All are maintained by the `tokio-rs` and OpenTelemetry projects, MIT or
  Apache-2.0, with no open advisories (scratch `cargo deny check advisories bans licenses`). The
  exporter brings Tokio, Hyper, and Reqwest into `adapter-telemetry` only; the existing banned list
  already keeps them out of the core.
- **Alternatives considered:** writing an OTLP encoder ourselves (large, and the protocol changes);
  vendoring a `syn` 3 `prost-derive` (maintenance burden).

## R10. Sensitive values

- **Decision:** `domain::Sensitive<T>`, written in the project: `Debug` and `Display` print
  `[redacted]`; the value is read only with `expose()` (by reference) or `into_exposed()`; it does
  not implement `Serialize`, `PartialEq`, or `Hash`. Telemetry and error messages reach a value
  only through `Debug` or `Display`, so a wrapped value is redacted in logs, span fields, exports,
  and error chains (FR-010, FR-016).
- **Rationale:** About 30 lines with no dependencies, in `domain` because secrets (06) and visitor
  personal data (61) are domain values. No `Serialize` makes accidental structured output a compile
  error instead of a leak. `expose` is easy to search for in review.
- **Alternatives considered:** `secrecy` (requires `Zeroize`, prints its type name, no `Display`);
  feature 06 may still add zeroization for secrets.

## R11. Guardrails for the conventions

- **Decision:** Two new source rules in `cargo xtask check`, applied to library code only (files
  under `src/` of crates with a library target, excluding `src/main.rs`, `src/bin/`, and the
  `xtask` crate):
  - `untyped-error`: any path starting with `anyhow`, `eyre`, or `color_eyre`, and any `Box<dyn …
    Error …>`;
  - `direct-print`: the macros `print!`, `println!`, `eprint!`, `eprintln!`, and `dbg!`.

  Each finding names the file and line and points to `docs/contributing/observability.md`.
- **Rationale:** FR-002, FR-011, SC-004. Clippy's `print_stdout` and `print_stderr` lints would
  also fire in binaries, which the spec allows to print. A source rule reuses the existing `syn`
  walk and finding format.
- **Alternatives considered:** clippy restriction lints with item-scoped `#[expect]` in binaries
  (contradicts US5 scenario 2); a `cargo-deny` ban on `anyhow` with wrappers (names `Cargo.toml`,
  not the line).

## R12. Test collector

- **Decision:** `testkit::collector::TestCollector` is a small HTTP/1.1 server on a loopback port,
  on its own thread, using only `std::net`. It accepts `POST /v1/metrics` and `POST /v1/traces`,
  decodes the protobuf bodies with `opentelemetry-proto`, and returns what it received. It can
  instead accept connections and never answer, to test an unresponsive collector.
- **Rationale:** SC-007 and SC-008 need a real collector endpoint in tests on every platform,
  without Docker or network access.
- **Alternatives considered:** running the OpenTelemetry Collector in CI (not available on macOS
  and Windows runners without Docker); the SDK's in-memory exporter (does not test the wire
  protocol or the endpoint settings).
