# Data Model: Observability and Typed Errors

This feature stores nothing. Its entities are the values that flow through telemetry, the
settings that control it, and the rules that check it. Public signatures are in
[contracts/](contracts/).

## Sensitive value (`domain::Sensitive<T>`)

| Field | Type | Rule |
| ----- | ---- | ---- |
| value | `T` | Private. Read only with `expose()` or `into_exposed()`. |

- `Debug` and `Display` write exactly `[redacted]` (`REDACTED`), for any `T`.
- Implements `Clone` when `T` does. Does not implement `Serialize`, `PartialEq`, `Eq`, or `Hash`.

## Metric descriptors (`application::telemetry`)

| Entity | Fields | Rules |
| ------ | ------ | ----- |
| `Counter` | `name`, `unit`, `description`, `labels: &'static [&'static str]` | Value added is `u64`; only increases. |
| `Histogram` | same | Value recorded is `f64`, finite and ≥ 0. |
| `Gauge` | same | Value set is `f64`, finite; the last value wins. |
| `Label` | `key: &'static str`, `value: &'static str` | Key must be one of the descriptor's `labels`. Values come from small fixed sets. |
| `Unit` | `Seconds`, `Bytes`, `Count` | Written to exporters as UCUM `s`, `By`, `1`. |
| `Metric` | `Counter(&Counter)`, `Histogram(&Histogram)`, `Gauge(&Gauge)` | One entry per descriptor in `CATALOGUE`. |

**Name rules** (checked by `metric_name_findings` and a contract test over the whole catalogue):

- `whisper.` followed by one or more dot-separated segments;
- each segment is lowercase ASCII letters, digits, and `_`, starting with a letter;
- names are unique in the catalogue;
- the unit is not repeated in the name (no `_seconds`, `_bytes`, `_total`);
- label keys follow the segment rule and are unique within a descriptor.

**Catalogue in this feature:**

| Name | Kind | Unit | Labels | Meaning |
| ---- | ---- | ---- | ------ | ------- |
| `whisper.command.duration` | histogram | `s` | `command`, `outcome` | Wall time of one `whisper` command; `outcome` is `success` or the failure kind. |

## Recorded metric (`testkit::fakes::Recorded`)

| Field | Type |
| ----- | ---- |
| name | `&'static str` |
| kind | `MetricKind` (`Counter`, `Histogram`, `Gauge`) |
| value | `f64` |
| labels | `Vec<(&'static str, &'static str)>`, in the order given |

## Captured telemetry (`testkit::telemetry`)

| Entity | Fields |
| ------ | ------ |
| `CapturedSpan` | `name`, `parent: Option<String>` (the parent span's name), `fields: BTreeMap<String, String>` (values as their `Debug`/`Display` text, recorded at creation or later with `record`) |
| `CapturedEvent` | `level`, `target`, `message`, `fields: BTreeMap<String, String>`, `spans: Vec<String>` (enclosing span names, outermost first) |
| `Captured` | `spans`, `events`, `metrics: Vec<Recorded>`, all in emission order |

## Telemetry settings (`adapter_telemetry`)

| Entity | Fields | Validation |
| ------ | ------ | ---------- |
| `LogFilter` | directives: `Vec<(Option<target>, Level)>` | Grammar in research R6. Empty string is invalid. Error names the bad directive and the accepted levels. Default: `warn`. |
| `LogFormat` | `Human` \| `Json` | Parsed from `human` or `json`, case-sensitive. |
| `CollectorEndpoint` | base URL | `http://host[:port][/path]`. `https` is rejected (TLS unsupported, research R4). A host other than `localhost`, `127.0.0.0/8`, or `::1` needs `allow_insecure_remote`. Signal paths `/v1/metrics` and `/v1/traces` are appended. |
| `ExportSettings` | `endpoint`, `spans: bool` | Present only when an endpoint is configured. |
| `ServiceIdentity` | `name`, `version` | Sent as `service.name` and `service.version`, with `service.instance.id`: a random 128-bit hex id generated each time export starts, so once per process. |
| `TelemetrySettings` | `filter`, `format`, `color: bool`, `export: Option<ExportSettings>`, `service` | `color` is decided by the binary: standard error is a terminal and `NO_COLOR` is unset. |

## Telemetry lifecycle (`adapter_telemetry::Telemetry`)

```text
init(settings) ──> Ready ──(binary installs dispatch once)──> Running
Running ──shutdown(deadline)──> Finished(ShutdownOutcome)
```

| Outcome | Meaning |
| ------- | ------- |
| `Flushed` | Export disabled, or every provider shut down before the deadline. |
| `Failed(message)` | A provider reported an export or shutdown error before the deadline. |
| `TimedOut` | The deadline passed first; remaining telemetry is abandoned. |

The binary logs `Failed` and `TimedOut` as one warning each; none changes the exit status
(FR-013, FR-015).

## Exit status (`whisper`)

| Status | Variant | Meaning |
| ------ | ------- | ------- |
| 0 | `Success` | Command succeeded. |
| 1 | `Failure` | Internal or unclassified error. |
| 2 | `Usage` | Invalid options, arguments, or settings values. |
| 65 | `InvalidInput` | Input data is invalid. |
| 69 | `Unavailable` | An external resource is unavailable. |
| 78 | `InvalidConfiguration` | Configuration is invalid. |

Numbers never change meaning once released (FR-004).

## Error report (`whisper`)

```text
error: <Display of the top-level error>
caused by: <Display of source() #1>
caused by: <Display of source() #2>
…
```

One line each, outermost first. A multi-line `Display` keeps its line breaks, with continuation
lines indented by two spaces. No `caused by:` line when there is no source.

## Source rules (`xtask`)

| Rule | Applies to | Finding when |
| ---- | ---------- | ------------ |
| `untyped-error` | library code (research R11) | a path whose first segment is `anyhow`, `eyre`, or `color_eyre`; a `Box<dyn …>` whose trait bounds include a path ending in `Error` |
| `direct-print` | library code | a macro call to `print`, `println`, `eprint`, `eprintln`, or `dbg` |

## Banned core crates (`crates/xtask/banned-core-crates.toml`)

New category `telemetry-backend`: `tracing-subscriber`, `opentelemetry_sdk`, `opentelemetry-otlp`,
`tracing-opentelemetry`.
