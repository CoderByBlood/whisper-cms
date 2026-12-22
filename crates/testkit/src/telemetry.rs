//! Capturing the spans, events, and metrics an operation emits, so contract tests can assert on
//! them (docs/contributing/observability.md "Instrumenting a use case").

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;

use crate::fakes::{FakeMetrics, Recorded};

/// A span the operation opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedSpan {
    /// The span's name.
    pub name: String,
    /// The name of its parent span, if it has one.
    pub parent: Option<String>,
    /// Its fields as text, including those recorded after it was created.
    pub fields: BTreeMap<String, String>,
}

/// An event the operation emitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedEvent {
    /// The event's level.
    pub level: Level,
    /// The event's target (by default its module path).
    pub target: String,
    /// The event's message.
    pub message: String,
    /// Its other fields as text.
    pub fields: BTreeMap<String, String>,
    /// The names of the spans it occurred in, outermost first.
    pub spans: Vec<String>,
}

/// Everything an operation emitted, in emission order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Captured {
    /// The spans opened, in order of creation.
    pub spans: Vec<CapturedSpan>,
    /// The events emitted.
    pub events: Vec<CapturedEvent>,
    /// The metric values recorded through the provided `FakeMetrics`.
    pub metrics: Vec<Recorded>,
}

/// Runs `f` with a capturing subscriber, for this thread only, and a fresh [`FakeMetrics`] to pass
/// to the code under test. Returns `f`'s result and what was captured. Telemetry from other
/// threads, including other tests running at the same time, is not captured.
pub fn capture<R>(f: impl FnOnce(&FakeMetrics) -> R) -> (R, Captured) {
    let state = Arc::new(Mutex::new(Captured::default()));
    let subscriber = tracing_subscriber::registry().with(Capture {
        state: Arc::clone(&state),
    });
    let metrics = FakeMetrics::default();
    let result = tracing::subscriber::with_default(subscriber, || f(&metrics));
    let mut captured = state.lock().unwrap_or_else(PoisonError::into_inner).clone();
    captured.metrics = metrics.recorded();
    (result, captured)
}

/// Captures the spans and events of every thread of this process from now on, for code that works
/// on threads of its own. For a test binary with one test: what is captured first stays in charge, so
/// a second call captures nothing.
pub fn capture_process() -> impl Fn() -> Captured {
    let state = Arc::new(Mutex::new(Captured::default()));
    let subscriber = tracing_subscriber::registry().with(Capture {
        state: Arc::clone(&state),
    });
    let _ = tracing::subscriber::set_global_default(subscriber);
    move || state.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The capturing layer. Its state is shared with `capture` through a `Mutex` (interior
/// mutability: layers are called through `&self`).
struct Capture {
    state: Arc<Mutex<Captured>>,
}

/// The position of a span in `Captured::spans`, kept in the span's extensions.
#[derive(Clone, Copy)]
struct Index(usize);

impl<S> Layer<S> for Capture
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        attrs.record(&mut fields);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let index = Index(state.spans.len());
        let parent = ctx.span(id).and_then(|span| {
            span.extensions_mut().insert(index);
            span.parent().map(|p| p.name().to_owned())
        });
        state.spans.push(CapturedSpan {
            name: attrs.metadata().name().to_owned(),
            parent,
            fields: fields.0,
        });
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        values.record(&mut fields);
        let index = ctx
            .span(id)
            .and_then(|span| span.extensions().get::<Index>().map(|i| i.0));
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        index
            .and_then(|i| state.spans.get_mut(i))
            .into_iter()
            .for_each(|span| span.fields.extend(std::mem::take(&mut fields.0)));
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        let message = fields.0.remove("message").unwrap_or_default();
        let spans = ctx.event_scope(event).map_or_else(Vec::new, |scope| {
            scope.from_root().map(|s| s.name().to_owned()).collect()
        });
        let metadata = event.metadata();
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .events
            .push(CapturedEvent {
                level: *metadata.level(),
                target: metadata.target().to_owned(),
                message,
                fields: fields.0,
                spans,
            });
    }
}

/// Field values as text: strings as they are, everything else through `Debug`.
#[derive(Default)]
struct Fields(BTreeMap<String, String>);

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}
