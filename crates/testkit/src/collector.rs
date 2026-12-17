//! A loopback OTLP/HTTP collector for export tests (research R12 of feature 03). It runs on its own
//! threads, using only `std::net`, and decodes what it receives with `opentelemetry-proto`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;
use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
use opentelemetry_proto::tonic::common::v1::{KeyValue, any_value};
use opentelemetry_proto::tonic::metrics::v1::{NumberDataPoint, metric, number_data_point};
use opentelemetry_proto::tonic::resource::v1::Resource;
use prost::Message;

/// One data point of a received metric.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReceivedPoint {
    /// The point's attributes as text.
    pub attributes: BTreeMap<String, String>,
    /// A sum's or gauge's value, or a histogram's sum.
    pub value: f64,
    /// A histogram's count of values; `None` for sums and gauges.
    pub count: Option<u64>,
}

/// A received metric.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReceivedMetric {
    /// The metric's name.
    pub name: String,
    /// Its unit.
    pub unit: String,
    /// Its description.
    pub description: String,
    /// Its data points; empty for kinds the collector does not decode.
    pub points: Vec<ReceivedPoint>,
}

/// A received span. Identifiers are lowercase hexadecimal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReceivedSpan {
    /// The span's name.
    pub name: String,
    /// Its trace's identifier.
    pub trace_id: String,
    /// Its own identifier.
    pub span_id: String,
    /// Its parent's identifier, if it has a parent.
    pub parent_span_id: Option<String>,
    /// Its attributes as text.
    pub attributes: BTreeMap<String, String>,
}

/// Everything the collector has received, in arrival order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Received {
    /// Every metric of every request.
    pub metrics: Vec<ReceivedMetric>,
    /// Every span of every request.
    pub spans: Vec<ReceivedSpan>,
    /// The resource attributes of every resource in every request.
    pub resources: Vec<BTreeMap<String, String>>,
}

/// An OTLP/HTTP collector listening on a loopback port. Its threads run until the test process
/// ends.
pub struct TestCollector {
    endpoint: String,
    received: Arc<Mutex<Received>>,
}

impl TestCollector {
    /// Starts a collector that answers `200 OK` to valid `POST /v1/metrics` and
    /// `POST /v1/traces` requests, `400` to bodies it cannot decode, and `404` to other paths.
    ///
    /// # Errors
    ///
    /// Binding a loopback port fails.
    pub fn start() -> io::Result<Self> {
        listen().map(|(listener, endpoint)| {
            let received = Arc::new(Mutex::new(Received::default()));
            let shared = Arc::clone(&received);
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let received = Arc::clone(&shared);
                    thread::spawn(move || serve(&stream, &received));
                }
            });
            Self { endpoint, received }
        })
    }

    /// Starts a collector that accepts connections and never answers, like an overloaded or
    /// stuck collector.
    ///
    /// # Errors
    ///
    /// Binding a loopback port fails.
    pub fn start_unresponsive() -> io::Result<Self> {
        listen().map(|(listener, endpoint)| {
            // Keeping every accepted connection open, unanswered, until the process ends.
            thread::spawn(move || listener.incoming().collect::<Vec<_>>());
            Self {
                endpoint,
                received: Arc::default(),
            }
        })
    }

    /// The collector's base URL, `http://127.0.0.1:<port>`.
    #[must_use]
    pub fn endpoint(&self) -> String {
        self.endpoint.clone()
    }

    /// Everything received so far.
    #[must_use]
    pub fn received(&self) -> Received {
        self.received
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A listener on a free loopback port, and its URL.
fn listen() -> io::Result<(TcpListener, String)> {
    TcpListener::bind("127.0.0.1:0").and_then(|listener| {
        listener
            .local_addr()
            .map(|address| (listener, format!("http://{address}")))
    })
}

/// Answers every request on `stream` until it closes or sends an incomplete request.
fn serve(stream: &TcpStream, received: &Mutex<Received>) {
    let mut reader = BufReader::new(stream);
    while let Some((path, body)) = read_request(&mut reader) {
        let status = handle(&path, &body, received);
        let response = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
        let mut writer = stream;
        let _ = writer.write_all(response.as_bytes());
    }
}

/// The path and body of the next request, or `None` when the connection ends first.
fn read_request(reader: &mut impl BufRead) -> Option<(String, Vec<u8>)> {
    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .ok()
        .filter(|n| *n > 0)?;
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_owned();
    let mut length = 0;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok().filter(|n| *n > 0)?;
        if header.trim().is_empty() {
            break;
        }
        length = content_length(&header).unwrap_or(length);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok().map(|()| (path, body))
}

/// The value of a `Content-Length` header line.
fn content_length(header: &str) -> Option<usize> {
    let (name, value) = header.split_once(':')?;
    name.trim()
        .eq_ignore_ascii_case("content-length")
        .then(|| value.trim().parse().ok())
        .flatten()
}

/// Decodes and keeps one request; returns the response status.
fn handle(path: &str, body: &[u8], received: &Mutex<Received>) -> &'static str {
    let mut received = received.lock().unwrap_or_else(PoisonError::into_inner);
    match path {
        "/v1/metrics" => ExportMetricsServiceRequest::decode(body).map_or("400 Bad Request", |r| {
            keep_metrics(r, &mut received);
            "200 OK"
        }),
        "/v1/traces" => ExportTraceServiceRequest::decode(body).map_or("400 Bad Request", |r| {
            keep_spans(r, &mut received);
            "200 OK"
        }),
        _ => "404 Not Found",
    }
}

fn keep_metrics(request: ExportMetricsServiceRequest, received: &mut Received) {
    for resource_metrics in request.resource_metrics {
        received.resources.push(resource(resource_metrics.resource));
        let metrics = resource_metrics
            .scope_metrics
            .into_iter()
            .flat_map(|scope| scope.metrics);
        received.metrics.extend(metrics.map(|m| ReceivedMetric {
            points: points(m.data),
            name: m.name,
            unit: m.unit,
            description: m.description,
        }));
    }
}

/// The data points of a sum, gauge, or histogram; none for other kinds.
fn points(data: Option<metric::Data>) -> Vec<ReceivedPoint> {
    match data {
        Some(metric::Data::Sum(sum)) => sum.data_points.iter().map(number).collect(),
        Some(metric::Data::Gauge(gauge)) => gauge.data_points.iter().map(number).collect(),
        Some(metric::Data::Histogram(histogram)) => histogram
            .data_points
            .into_iter()
            .map(|p| ReceivedPoint {
                attributes: attributes(&p.attributes),
                value: p.sum.unwrap_or_default(),
                count: Some(p.count),
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn number(point: &NumberDataPoint) -> ReceivedPoint {
    #[expect(
        clippy::cast_precision_loss,
        reason = "test values are small; exact above 2^53 is not needed"
    )]
    let value = point.value.as_ref().map_or(0.0, |value| match *value {
        number_data_point::Value::AsInt(int) => int as f64,
        number_data_point::Value::AsDouble(double) => double,
    });
    ReceivedPoint {
        attributes: attributes(&point.attributes),
        value,
        count: None,
    }
}

fn keep_spans(request: ExportTraceServiceRequest, received: &mut Received) {
    for resource_spans in request.resource_spans {
        received.resources.push(resource(resource_spans.resource));
        let spans = resource_spans
            .scope_spans
            .into_iter()
            .flat_map(|scope| scope.spans);
        received.spans.extend(spans.map(|s| ReceivedSpan {
            trace_id: hex(&s.trace_id),
            span_id: hex(&s.span_id),
            parent_span_id: (!s.parent_span_id.is_empty()).then(|| hex(&s.parent_span_id)),
            attributes: attributes(&s.attributes),
            name: s.name,
        }));
    }
}

fn resource(resource: Option<Resource>) -> BTreeMap<String, String> {
    resource.map_or_else(BTreeMap::new, |r| attributes(&r.attributes))
}

/// Attributes as text: strings as they are, numbers and booleans formatted, other values through
/// `Debug`, and a missing value as an empty string.
fn attributes(attributes: &[KeyValue]) -> BTreeMap<String, String> {
    attributes
        .iter()
        .map(|kv| {
            let value = kv
                .value
                .as_ref()
                .and_then(|v| v.value.as_ref())
                .map_or_else(String::new, |value| match value {
                    any_value::Value::StringValue(text) => text.clone(),
                    any_value::Value::IntValue(int) => int.to_string(),
                    any_value::Value::BoolValue(flag) => flag.to_string(),
                    any_value::Value::DoubleValue(double) => double.to_string(),
                    other => format!("{other:?}"),
                });
            (kv.key.clone(), value)
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}
