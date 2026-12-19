//! Contract tests for `TestCollector`, the loopback OTLP/HTTP receiver used by export tests
//! (contracts/library-api.md; research R12).

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::Duration;

use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;
use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue, any_value};
use opentelemetry_proto::tonic::metrics::v1::{
    Gauge, Histogram, HistogramDataPoint, Metric, NumberDataPoint, ResourceMetrics, ScopeMetrics,
    Sum, metric, number_data_point,
};
use opentelemetry_proto::tonic::resource::v1::Resource;
use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span};
use prost::Message;
use testkit::collector::TestCollector;

/// Reads what `stream` has, trying again when a signal interrupts the wait: these tests share a
/// process with tests that start child processes.
fn read_some(stream: &mut TcpStream, buffer: &mut [u8]) -> std::io::Result<usize> {
    loop {
        match stream.read(buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            other => return other,
        }
    }
}

fn attribute(key: &str, value: any_value::Value) -> KeyValue {
    KeyValue {
        key: key.into(),
        value: Some(AnyValue { value: Some(value) }),
        ..KeyValue::default()
    }
}

fn text(key: &str, value: &str) -> KeyValue {
    attribute(key, any_value::Value::StringValue(value.into()))
}

/// Posts `body` to `path` on `endpoint` and returns the response's status line.
fn post(endpoint: &str, path: &str, body: &[u8]) -> Result<String, String> {
    let address = endpoint.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/x-protobuf\r\n\
         Content-Length: {}\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())?;
    let mut response = [0_u8; 256];
    let read = read_some(&mut stream, &mut response).map_err(|e| e.to_string())?;
    let response = String::from_utf8_lossy(response.get(..read).unwrap_or_default()).into_owned();
    Ok(response.lines().next().unwrap_or_default().to_owned())
}

fn metrics_request() -> Vec<u8> {
    let point = |value| NumberDataPoint {
        attributes: vec![text("outcome", "ok")],
        value: Some(number_data_point::Value::AsInt(value)),
        ..NumberDataPoint::default()
    };
    let metrics = vec![
        Metric {
            name: "whisper.a".into(),
            unit: "1".into(),
            description: "A sum.".into(),
            data: Some(metric::Data::Sum(Sum {
                data_points: vec![point(3)],
                ..Sum::default()
            })),
            ..Metric::default()
        },
        Metric {
            name: "whisper.b".into(),
            unit: "s".into(),
            data: Some(metric::Data::Histogram(Histogram {
                data_points: vec![HistogramDataPoint {
                    count: 2,
                    sum: Some(1.5),
                    ..HistogramDataPoint::default()
                }],
                ..Histogram::default()
            })),
            ..Metric::default()
        },
        Metric {
            name: "whisper.c".into(),
            data: Some(metric::Data::Gauge(Gauge {
                data_points: vec![NumberDataPoint {
                    value: Some(number_data_point::Value::AsDouble(0.5)),
                    ..NumberDataPoint::default()
                }],
            })),
            ..Metric::default()
        },
        Metric {
            name: "whisper.d".into(),
            ..Metric::default()
        },
    ];
    ExportMetricsServiceRequest {
        resource_metrics: vec![ResourceMetrics {
            resource: Some(Resource {
                attributes: vec![
                    text("service.name", "whisper"),
                    attribute("count", any_value::Value::IntValue(4)),
                    attribute("ok", any_value::Value::BoolValue(true)),
                    attribute("ratio", any_value::Value::DoubleValue(0.25)),
                    attribute("raw", any_value::Value::BytesValue(vec![1, 2])),
                    KeyValue {
                        key: "empty".into(),
                        ..KeyValue::default()
                    },
                ],
                ..Resource::default()
            }),
            scope_metrics: vec![ScopeMetrics {
                metrics,
                ..ScopeMetrics::default()
            }],
            ..ResourceMetrics::default()
        }],
    }
    .encode_to_vec()
}

fn trace_request() -> Vec<u8> {
    let span = |name: &str, id: u8, parent: Option<u8>| Span {
        name: name.into(),
        trace_id: vec![9; 16],
        span_id: vec![id; 8],
        parent_span_id: parent.map_or_default(|p| vec![p; 8]),
        attributes: vec![text("secret", "[redacted]")],
        ..Span::default()
    };
    ExportTraceServiceRequest {
        resource_spans: vec![ResourceSpans {
            resource: Some(Resource {
                attributes: vec![text("service.name", "whisper")],
                ..Resource::default()
            }),
            scope_spans: vec![ScopeSpans {
                spans: vec![span("outer", 1, None), span("inner", 2, Some(1))],
                ..ScopeSpans::default()
            }],
            ..ResourceSpans::default()
        }],
    }
    .encode_to_vec()
}

#[test]
fn the_endpoint_is_a_loopback_http_url() -> Result<(), String> {
    let collector = TestCollector::start().map_err(|e| e.to_string())?;
    assert!(collector.endpoint().starts_with("http://127.0.0.1:"));
    Ok(())
}

#[test]
fn metrics_requests_are_decoded() -> Result<(), String> {
    let collector = TestCollector::start().map_err(|e| e.to_string())?;
    let status = post(&collector.endpoint(), "/v1/metrics", &metrics_request())?;
    assert_eq!(status, "HTTP/1.1 200 OK");
    let received = collector.received();
    let names: Vec<&str> = received.metrics.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["whisper.a", "whisper.b", "whisper.c", "whisper.d"]);
    assert_eq!(received.metrics.get(3).map(|m| m.points.len()), Some(0));
    let sum = received.metrics.first();
    assert_eq!(sum.map(|m| m.unit.as_str()), Some("1"));
    assert_eq!(sum.map(|m| m.description.as_str()), Some("A sum."));
    let point = sum.and_then(|m| m.points.first());
    assert_eq!(point.map(|p| p.value), Some(3.0));
    assert_eq!(
        point
            .and_then(|p| p.attributes.get("outcome"))
            .map(String::as_str),
        Some("ok")
    );
    let histogram = received.metrics.get(1).and_then(|m| m.points.first());
    assert_eq!(histogram.map(|p| (p.count, p.value)), Some((Some(2), 1.5)));
    let gauge = received.metrics.get(2).and_then(|m| m.points.first());
    assert_eq!(gauge.map(|p| p.value), Some(0.5));
    let resource = received.resources.first().cloned().unwrap_or_default();
    for (key, value) in [
        ("service.name", "whisper"),
        ("count", "4"),
        ("ok", "true"),
        ("ratio", "0.25"),
        ("empty", ""),
    ] {
        assert_eq!(resource.get(key).map(String::as_str), Some(value), "{key}");
    }
    assert!(
        resource.get("raw").is_some_and(|v| v.contains('1')),
        "{resource:?}"
    );
    Ok(())
}

#[test]
fn trace_requests_are_decoded_with_their_links() -> Result<(), String> {
    let collector = TestCollector::start().map_err(|e| e.to_string())?;
    let status = post(&collector.endpoint(), "/v1/traces", &trace_request())?;
    assert_eq!(status, "HTTP/1.1 200 OK");
    let received = collector.received();
    let inner = received.spans.iter().find(|s| s.name == "inner");
    let outer = received.spans.iter().find(|s| s.name == "outer");
    assert_eq!(
        inner.and_then(|s| s.parent_span_id.clone()),
        outer.map(|s| s.span_id.clone())
    );
    assert_eq!(outer.and_then(|s| s.parent_span_id.clone()), None);
    assert_eq!(outer.map(|s| s.span_id.as_str()), Some("0101010101010101"));
    assert_eq!(
        inner
            .and_then(|s| s.attributes.get("secret"))
            .map(String::as_str),
        Some("[redacted]")
    );
    assert_eq!(received.resources.len(), 1);
    Ok(())
}

#[test]
fn other_paths_and_undecodable_bodies_are_rejected() -> Result<(), String> {
    let collector = TestCollector::start().map_err(|e| e.to_string())?;
    assert_eq!(
        post(&collector.endpoint(), "/v1/logs", b"")?,
        "HTTP/1.1 404 Not Found"
    );
    assert_eq!(
        post(&collector.endpoint(), "/v1/metrics", b"\xff\xff\xff")?,
        "HTTP/1.1 400 Bad Request"
    );
    assert_eq!(
        post(&collector.endpoint(), "/v1/traces", b"\xff\xff\xff")?,
        "HTTP/1.1 400 Bad Request"
    );
    assert_eq!(
        collector.received(),
        testkit::collector::Received::default()
    );
    Ok(())
}

#[test]
fn several_requests_on_one_connection_are_all_received() -> Result<(), String> {
    let collector = TestCollector::start().map_err(|e| e.to_string())?;
    let endpoint = collector.endpoint();
    let address = endpoint.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    let body = metrics_request();
    let request = format!(
        "POST /v1/metrics HTTP/1.1\r\nHost: x\r\nNot a header\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    for _ in 0..2 {
        stream
            .write_all(request.as_bytes())
            .map_err(|e| e.to_string())?;
        stream.write_all(&body).map_err(|e| e.to_string())?;
        let mut response = [0_u8; 64];
        let _ = read_some(&mut stream, &mut response).map_err(|e| e.to_string())?;
    }
    assert_eq!(collector.received().metrics.len(), 8);
    Ok(())
}

/// Ends what is sent on `stream`, then waits until the collector has read it and closes the
/// connection without an answer. Without the wait, the test could end before it is read.
fn closed_unanswered(mut stream: TcpStream) -> Result<(), String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .and_then(|()| stream.shutdown(Shutdown::Write))
        .map_err(|e| e.to_string())?;
    let read = read_some(&mut stream, &mut [0_u8; 16]).map_err(|e| e.to_string())?;
    assert_eq!(read, 0);
    Ok(())
}

#[test]
fn a_request_without_a_complete_head_is_ignored() -> Result<(), String> {
    let collector = TestCollector::start().map_err(|e| e.to_string())?;
    let endpoint = collector.endpoint();
    let mut stream =
        TcpStream::connect(endpoint.trim_start_matches("http://")).map_err(|e| e.to_string())?;
    stream
        .write_all(b"POST /v1/metrics HTTP/1.1\r\n")
        .map_err(|e| e.to_string())?;
    closed_unanswered(stream)?;
    let mut short =
        TcpStream::connect(endpoint.trim_start_matches("http://")).map_err(|e| e.to_string())?;
    short
        .write_all(b"POST /v1/metrics HTTP/1.1\r\nContent-Length: 10\r\n\r\nabc")
        .map_err(|e| e.to_string())?;
    closed_unanswered(short)?;
    let status = post(&endpoint, "/v1/metrics", &metrics_request())?;
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert_eq!(collector.received().metrics.len(), 4);
    Ok(())
}

#[test]
fn an_unresponsive_collector_accepts_but_never_answers() -> Result<(), String> {
    let collector = TestCollector::start_unresponsive().map_err(|e| e.to_string())?;
    let endpoint = collector.endpoint();
    let mut stream =
        TcpStream::connect(endpoint.trim_start_matches("http://")).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_millis(300)))
        .map_err(|e| e.to_string())?;
    stream
        .write_all(b"POST /v1/metrics HTTP/1.1\r\nContent-Length: 0\r\n\r\n")
        .map_err(|e| e.to_string())?;
    let mut response = [0_u8; 16];
    assert!(stream.read(&mut response).is_err());
    Ok(())
}
