# Quickstart: Validate Observability and Typed Errors

Run from the repository root on macOS, Linux, or Windows (Git Bash for the shell lines). Contracts:
[library-api.md](contracts/library-api.md), [whisper-cli.md](contracts/whisper-cli.md),
[xtask-rules.md](contracts/xtask-rules.md).

## 1. Everything passes

```sh
cargo xtask check
```

Expected: every guardrail passes, including the new `untyped-error` and `direct-print` source
rules and the `telemetry-backend` category of `dependency-graph`; coverage is 100 %.

## 2. Error reports and exit statuses (US1, US2)

```sh
cargo run -q -p whisper -- self-test --fail unavailable; echo "exit $?"
```

Expected on standard error:

```text
error: self-test failed (unavailable)
caused by: …
caused by: …
```

and `exit 69`. Repeat with `input` (65), `configuration` (78), `internal` (1); without `--fail`,
`self-test passed` on standard output and `exit 0`.

## 3. Levels, filters, and formats (US1)

```sh
cargo run -q -p whisper -- self-test                         # warn and error lines only
cargo run -q -p whisper -- --log debug self-test             # debug and above
WHISPER_LOG=trace cargo run -q -p whisper -- --log error self-test   # the option wins: error only
cargo run -q -p whisper -- --log-format json --log trace self-test 2>&1 >/dev/null | head -3
cargo run -q -p whisper -- --log loud self-test; echo "exit $?"     # usage error, exit 2
```

Expected: JSON lines each hold `timestamp`, `level`, `target`, `fields.message`, and `spans`; every
`secret` field reads `[redacted]` and `self-test-secret` appears nowhere (US4).

## 4. Export to a collector (US6)

With an OpenTelemetry Collector or any OTLP/HTTP receiver listening on `localhost:4318`:

```sh
cargo run -q -p whisper -- --otlp-endpoint http://localhost:4318 --otlp-spans self-test
```

Expected: the collector receives `whisper.command.duration` and the spans `whisper.self_test` and
`whisper.self_test.step`, with `service.name = whisper`. With the collector stopped, the command
still exits 0, warns that telemetry was lost (the exporter's own warnings and one from
`adapter-telemetry`, never one per record), and finishes within 2 s of the run without export.

```sh
cargo run -q -p whisper -- --otlp-endpoint http://203.0.113.5:4318 self-test; echo "exit $?"
```

Expected: usage error, exit 2, asking for `--otlp-allow-insecure-remote`.

## 5. The guardrails catch the forbidden patterns (US2, US5)

Temporarily add to `crates/application/src/lib.rs`:

```rust
/// Demo.
pub fn demo() -> anyhow::Result<()> { println!("hi"); Ok(()) }
```

```sh
cargo xtask check --only source-rules
```

Expected: two findings, `untyped-error` and `direct-print`, each with
`crates/application/src/lib.rs:<line>`. Remove the lines again.

## 6. Instrumenting new code (US3)

Follow the "Instrumenting a use case" section of `docs/contributing/observability.md`; its sample is the test
`crates/testkit/tests/telemetry.rs`, which runs with `cargo test -p testkit --test telemetry`.
