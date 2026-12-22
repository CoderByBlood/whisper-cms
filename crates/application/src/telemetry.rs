//! Metrics: typed descriptors, the `Metrics` port, and the catalogue of every metric
//! (docs/contributing/observability.md "Metrics"; research R3 of feature 03).
//!
//! Spans and events use the `tracing` crate directly; metrics go through the [`Metrics`] port so
//! that use cases stay free of side effects (Principle XV.2). Every metric is declared once, in
//! [`catalogue`].

pub mod catalogue;

use std::fmt;
use std::marker::PhantomData;

use domain::certificate::CertificateFacts;

/// The unit a metric is measured in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Seconds of elapsed time.
    Seconds,
    /// Bytes.
    Bytes,
    /// A plain count of things.
    Count,
}

impl Unit {
    /// The unit in UCUM notation, as exporters send it: `s`, `By`, or `1`.
    #[must_use]
    pub const fn ucum(self) -> &'static str {
        match self {
            Self::Seconds => "s",
            Self::Bytes => "By",
            Self::Count => "1",
        }
    }
}

/// The three kinds of metric.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetricKind {
    /// A total that only increases.
    Counter,
    /// A distribution of recorded values.
    Histogram,
    /// A current value that is set, the last value winning.
    Gauge,
}

impl fmt::Display for MetricKind {
    /// `counter`, `histogram`, or `gauge`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Counter => "counter",
            Self::Histogram => "histogram",
            Self::Gauge => "gauge",
        })
    }
}

/// The kind marker of a [`Descriptor`]: [`CounterKind`], [`HistogramKind`], or [`GaugeKind`].
pub trait Kind {
    /// The kind this marker stands for.
    const KIND: MetricKind;
}

/// Marks a counter descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CounterKind;
/// Marks a histogram descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistogramKind;
/// Marks a gauge descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GaugeKind;

impl Kind for CounterKind {
    const KIND: MetricKind = MetricKind::Counter;
}
impl Kind for HistogramKind {
    const KIND: MetricKind = MetricKind::Histogram;
}
impl Kind for GaugeKind {
    const KIND: MetricKind = MetricKind::Gauge;
}

/// A metric's declaration: its name, unit, description, and label keys. Declared as constants in
/// [`catalogue`] and passed to the [`Metrics`] port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Descriptor<K> {
    name: &'static str,
    unit: Unit,
    description: &'static str,
    labels: &'static [&'static str],
    kind: PhantomData<K>,
}

/// A counter: a total that only increases.
pub type Counter = Descriptor<CounterKind>;
/// A histogram: a distribution of non-negative values.
pub type Histogram = Descriptor<HistogramKind>;
/// A gauge: a current value, the last one set winning.
pub type Gauge = Descriptor<GaugeKind>;

impl<K: Kind> Descriptor<K> {
    /// Declares a metric. The name and label keys must follow the rules that
    /// [`catalogue::catalogue_findings`] checks.
    #[must_use]
    pub const fn new(
        name: &'static str,
        unit: Unit,
        description: &'static str,
        labels: &'static [&'static str],
    ) -> Self {
        Self {
            name,
            unit,
            description,
            labels,
            kind: PhantomData,
        }
    }

    /// The metric's name, such as `whisper.command.duration`.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The unit its values are in.
    #[must_use]
    pub const fn unit(&self) -> Unit {
        self.unit
    }

    /// What it measures, in one sentence.
    #[must_use]
    pub const fn description(&self) -> &'static str {
        self.description
    }

    /// The label keys its values may carry.
    #[must_use]
    pub const fn labels(&self) -> &'static [&'static str] {
        self.labels
    }

    /// This descriptor as a catalogue entry.
    #[must_use]
    pub const fn metric(&self) -> Metric {
        Metric {
            kind: K::KIND,
            name: self.name,
            unit: self.unit,
            description: self.description,
            labels: self.labels,
        }
    }
}

/// A catalogue entry: any descriptor, with its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metric {
    kind: MetricKind,
    name: &'static str,
    unit: Unit,
    description: &'static str,
    labels: &'static [&'static str],
}

impl Metric {
    /// Counter, histogram, or gauge.
    #[must_use]
    pub const fn kind(&self) -> MetricKind {
        self.kind
    }

    /// The metric's name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The unit its values are in.
    #[must_use]
    pub const fn unit(&self) -> Unit {
        self.unit
    }

    /// What it measures.
    #[must_use]
    pub const fn description(&self) -> &'static str {
        self.description
    }

    /// The label keys its values may carry.
    #[must_use]
    pub const fn labels(&self) -> &'static [&'static str] {
        self.labels
    }
}

/// A label on a recorded value. Keys and values are `'static` text, so values come from small,
/// fixed sets: a page path or a user name cannot be a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    key: &'static str,
    value: &'static str,
}

impl Label {
    /// The label `key = value`. The key must be one of the descriptor's label keys.
    #[must_use]
    pub const fn new(key: &'static str, value: &'static str) -> Self {
        Self { key, value }
    }

    /// The label's key.
    #[must_use]
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// The label's value.
    #[must_use]
    pub const fn value(&self) -> &'static str {
        self.value
    }
}

/// The port through which use cases record metrics. Recording never fails and never blocks on
/// I/O: an implementation that cannot record a value drops it.
pub trait Metrics {
    /// Adds `value` to `counter` for `labels`.
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]);

    /// Records `value` in `histogram` for `labels`. Values that are negative or not finite are
    /// dropped.
    fn record(&self, histogram: &Histogram, value: f64, labels: &[Label]);

    /// Sets `gauge` to `value` for `labels`. Values that are not finite are dropped.
    fn set(&self, gauge: &Gauge, value: f64, labels: &[Label]);

    /// Sets `gauge` to `value` for `certificate`: label `names` has its names, with `,` between
    /// them, and label `issuer` its issuer. Values that are not finite are dropped.
    ///
    /// These are the only labels that are not fixed text. A server shows its certificate to
    /// everyone who connects, so none of this can be a secret, and it has one at a time.
    fn set_certificate(&self, gauge: &Gauge, value: f64, certificate: &CertificateFacts);
}

impl<M: Metrics + ?Sized> Metrics for &M {
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]) {
        (**self).add(counter, value, labels);
    }

    fn record(&self, histogram: &Histogram, value: f64, labels: &[Label]) {
        (**self).record(histogram, value, labels);
    }

    fn set(&self, gauge: &Gauge, value: f64, labels: &[Label]) {
        (**self).set(gauge, value, labels);
    }

    fn set_certificate(&self, gauge: &Gauge, value: f64, certificate: &CertificateFacts) {
        (**self).set_certificate(gauge, value, certificate);
    }
}
