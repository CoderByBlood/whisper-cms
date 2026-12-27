# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Public items this feature adds, per crate. Each item's rustdoc states its contract; the tests named
here verify it through the public API only (Principle XVI). Field rules are in
[data-model.md](../data-model.md).

## `domain`

```rust
pub const REDACTED: &str = "[redacted]";

pub struct Sensitive<T>(/* private */);
impl<T> Sensitive<T> {
    pub const fn new(value: T) -> Self;
    pub const fn expose(&self) -> &T;
    pub fn into_exposed(self) -> T;
}
impl<T> Debug for Sensitive<T>;      // writes REDACTED
impl<T> Display for Sensitive<T>;    // writes REDACTED
impl<T: Clone> Clone for Sensitive<T>;
impl<T> From<T> for Sensitive<T>;
```

Tests (`crates/domain/tests/it/sensitive.rs`): `{}`, `{:?}`, `{:#?}`, and padding/width forms are
exactly `[redacted]`; a struct deriving `Debug` that holds one shows `[redacted]`; an error whose
`Display` includes one shows `[redacted]`; `expose` and `into_exposed` return the value. A
compile-fail doctest shows that `Sensitive` cannot be serialized or compared.

## `application::telemetry`

```rust
pub enum Unit { Seconds, Bytes, Count }
impl Unit { pub const fn ucum(self) -> &'static str; }

pub trait Kind { const KIND: MetricKind; }        // implemented by the three marker types
pub struct CounterKind; pub struct HistogramKind; pub struct GaugeKind;
pub struct Descriptor<K> { /* name, unit, description, labels */ }
impl<K: Kind> Descriptor<K> {
    pub const fn new(name: &'static str, unit: Unit, description: &'static str,
                     labels: &'static [&'static str]) -> Self;
    // const accessors name(), unit(), description(), labels()
    pub const fn metric(&self) -> Metric;            // the untyped catalogue entry
}
pub type Counter = Descriptor<CounterKind>;
pub type Histogram = Descriptor<HistogramKind>;
pub type Gauge = Descriptor<GaugeKind>;

pub struct Label { /* key, value */ }
impl Label { pub const fn new(key: &'static str, value: &'static str) -> Self; /* key(), value() */ }

pub struct Metric { /* kind, name, unit, description, labels */ }
impl Metric { pub const fn name(&self) -> &'static str; /* unit(), description(), labels(), kind() */ }
pub enum MetricKind { Counter, Histogram, Gauge }    // Display: counter, histogram, gauge

pub trait Metrics {
    /// Adds `value` to `counter` for `labels`. Never fails; an implementation that cannot record
    /// drops the value.
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]);
    /// Records `value` in `histogram` for `labels`. Non-finite or negative values are dropped.
    fn record(&self, histogram: &Histogram, value: f64, labels: &[Label]);
    /// Sets `gauge` to `value` for `labels`. Non-finite values are dropped.
    fn set(&self, gauge: &Gauge, value: f64, labels: &[Label]);
}
impl<M: Metrics + ?Sized> Metrics for &M;

pub mod catalogue {
    pub const COMMAND_DURATION: Histogram;
    pub const CATALOGUE: &[Metric];
    /// Problems with a metric name or the catalogue, as messages naming the metric.
    pub fn catalogue_findings(catalogue: &[Metric]) -> Vec<String>;
}
```

Tests (`crates/application/tests/it/telemetry.rs`): descriptor accessors; `Unit::ucum`;
`catalogue_findings` reports each name rule in data-model.md (one case per rule) and is empty for
`CATALOGUE`; every catalogue entry appears in the metric table of `docs/contributing/observability.md`.

## `adapter-telemetry`

```rust
pub struct LogFilter { /* private */ }
impl FromStr for LogFilter { type Err = LogFilterError; }   // grammar: research R6
impl Default for LogFilter;                                  // "warn"
impl Display for LogFilter;                                  // canonical text

pub enum LogFormat { Human, Json }                           // Default: Human
impl FromStr for LogFormat { type Err = LogFormatError; }

/// Whether to colour diagnostics: on a terminal, and `NO_COLOR` unset or empty.
pub fn use_color(is_terminal: bool, no_color: Option<&OsStr>) -> bool;

pub struct CollectorEndpoint { /* private */ }
impl CollectorEndpoint {
    pub fn parse(url: &str, allow_insecure_remote: bool) -> Result<Self, EndpointError>;
    pub fn signal_url(&self, signal: Signal) -> String;      // …/v1/metrics, …/v1/traces
}
impl Display for CollectorEndpoint;                          // the address as given
pub enum Signal { Metrics, Traces }                          // Display: metrics, traces

pub struct ExportSettings { /* private */ }
impl ExportSettings {
    pub const fn new(endpoint: CollectorEndpoint, spans: bool) -> Self;  // endpoint(), spans()
}
pub struct ServiceIdentity { /* name, version */ }  // the instance id is generated per `init`
impl ServiceIdentity { pub const fn new(name: &'static str, version: &'static str) -> Self; }
pub struct TelemetrySettings { /* private */ }
impl TelemetrySettings {
    /// No export until `with_export`.
    pub const fn new(filter: LogFilter, format: LogFormat, color: bool,
                     service: ServiceIdentity) -> Self;
    pub fn with_color(self, color: bool) -> Self;
    pub fn with_export(self, export: Option<ExportSettings>) -> Self;
}

pub struct Telemetry { /* private */ }
impl Telemetry {
    /// Builds the subscriber and, when `settings.export` is set, the exporters. Writes
    /// diagnostics to `writer`. Installs nothing globally.
    pub fn init<W>(settings: TelemetrySettings, writer: W) -> Result<Self, TelemetryError>
    where W: for<'a> MakeWriter<'a> + Send + Sync + 'static;
    pub fn dispatch(&self) -> &tracing::Dispatch;
    pub fn metrics(&self) -> &OtelMetrics;
    /// Flushes and stops export, waiting at most `deadline`; writes one warning to the
    /// diagnostics when it failed or timed out.
    pub fn shutdown(self, deadline: Duration) -> ShutdownOutcome;
}
pub enum ShutdownOutcome { Flushed, Failed(String), TimedOut }

pub struct OtelMetrics { /* private */ }                   // Default: drops every value
impl OtelMetrics {
    /// Creates an instrument for each entry of `catalogue` on `provider`'s meter `whisper`.
    pub fn new(provider: &opentelemetry_sdk::metrics::SdkMeterProvider,
               catalogue: &[Metric]) -> Self;
}
impl Metrics for OtelMetrics;
/// Histogram bucket boundaries for `unit`.
pub const fn histogram_boundaries(unit: Unit) -> &'static [f64];

// thiserror enums, each variant's Display naming the bad value and the accepted ones:
pub enum LogFilterError { Empty, InvalidLevel { directive: String }, InvalidTarget { directive: String } }
pub enum LogFormatError { Unknown { value: String } }
pub enum EndpointError { Invalid { url: String, reason: &'static str }, Tls { url: String },
                         InsecureRemote { url: String } }
pub enum TelemetryError { Exporter { signal: Signal, url: String,
                                     #[source] source: opentelemetry_otlp::ExporterBuildError } }
```

Tests (`crates/adapter-telemetry/tests/`):

- `settings.rs`: every grammar rule of `LogFilter` and `LogFormat`, including unknown targets
  accepted and the error text; every `CollectorEndpoint` rule (loopback names and addresses,
  remote with and without the setting, `https`, invalid URLs, trailing slash and path handling).
- `subscriber.rs`: with a capturing writer, the default filter shows warnings and errors only;
  `debug` and per-target filters; human output contains message and fields; each JSON line parses
  and has `timestamp`, `level`, `target`, `fields.message`, and `spans`; a writer that always
  fails changes nothing returned (FR-013); a `Sensitive` field shows `[redacted]`; `init` without
  export takes under 10 ms (median of 11, SC-005).
- `export.rs`: against `TestCollector`, metrics arrive with service name, version, and instance;
  spans arrive only when `spans` is set, with parent links; a `Sensitive` span field arrives
  redacted; an unresponsive collector makes `shutdown` return `TimedOut` within the deadline plus
  250 ms; a refused connection returns `Failed` within the deadline and writes the warning once;
  an address the exporter rejects is `TelemetryError::Exporter` naming the signal and URL.
- `metrics_conformance.rs`: runs `testkit::conformance::metrics` against `OtelMetrics::new` on a
  provider with the SDK's in-memory exporter (`opentelemetry_sdk` `testing` feature, dev-only).

## `testkit`

```rust
pub mod fakes {
    pub struct FakeMetrics { /* private */ }            // impl Metrics, Default
    impl FakeMetrics {
        pub fn recorded(&self) -> Vec<Recorded>;
        pub fn observed(&self) -> Observed;           // aggregated, for the conformance suite
    }
    pub struct Recorded { pub name, pub kind: MetricKind, pub value: f64, pub labels: Vec<(&str, &str)> }
}
pub mod conformance::metrics {
    pub const REQUESTS: Counter; pub const LATENCY: Histogram; pub const QUEUE: Gauge;
    pub const CATALOGUE: &[Metric];                   // configure the implementation with these
    pub type Series = (String, Vec<(String, String)>);
    pub struct Observed { pub counters, pub histograms: /* (count, sum) */, pub gauges }
    impl Observed { pub fn from_recorded(recorded: &[Recorded]) -> Self; }
    pub fn series<'a>(name: &str, labels: impl IntoIterator<Item = (&'a str, &'a str)>) -> Series;
    /// Checks that `metrics` adds counters, keeps histogram values, keeps the last gauge value,
    /// keeps labels, and drops invalid values, reading back once through `observe`.
    pub fn check<M: Metrics>(metrics: &M, observe: impl Fn() -> Observed) -> Result<(), String>;
}
pub mod telemetry {
    /// Runs `f` with a capturing subscriber scoped to this thread and a fresh `FakeMetrics`.
    pub fn capture<R>(f: impl FnOnce(&FakeMetrics) -> R) -> (R, Captured);
    pub struct Captured { pub spans, pub events, pub metrics }
    pub struct CapturedSpan { pub name, pub parent, pub fields }
    pub struct CapturedEvent { pub level, pub target, pub message, pub fields, pub spans }
}
pub mod collector {
    pub struct TestCollector { /* private */ }
    impl TestCollector {
        pub fn start() -> io::Result<Self>;                 // answers 200 to OTLP posts
        pub fn start_unresponsive() -> io::Result<Self>;    // accepts, never answers
        pub fn endpoint(&self) -> String;                   // http://127.0.0.1:<port>
        pub fn received(&self) -> Received;                 // decoded metrics and spans so far
    }
    pub struct Received { pub metrics: Vec<ReceivedMetric>, pub spans: Vec<ReceivedSpan>,
                          pub resources: Vec<BTreeMap<String, String>> }
    pub struct ReceivedMetric { pub name, pub unit, pub description, pub points: Vec<ReceivedPoint> }
    pub struct ReceivedPoint { pub attributes, pub value: f64, pub count: Option<u64> }
    pub struct ReceivedSpan { pub name, pub trace_id, pub span_id, pub parent_span_id, pub attributes }
}
```

Tests (`crates/testkit/tests/`):

- `metrics_conformance.rs`: the conformance suite passes against `FakeMetrics`, and fails with a
  message for a deliberately wrong implementation of each rule.
- `telemetry.rs`: the sample instrumented operation from `docs/contributing/observability.md` (SC-002): span
  name, parent, fields, event level, message, fields, enclosing spans, and its metric; two threads
  capturing at once see only their own telemetry.
- `collector.rs`: decodes a metrics and a trace request built with `opentelemetry-proto`; answers
  404 to other paths and 400 to undecodable bodies; several requests on one connection; an
  incomplete request is ignored; the unresponsive mode never answers.
