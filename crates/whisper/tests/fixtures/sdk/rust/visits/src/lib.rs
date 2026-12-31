//! Counts visits, as a plugin for statistics does: it records every request and its answer, and adds a script to
//! each page. Until plugins can keep data, a record is a line of the log, of which the host takes only some.

use whispercms::{Host, Insert, RequestReceived, ResponseSent, Script};

fn asked(request: &RequestReceived, host: &impl Host) {
    let or = |value: &Option<String>| value.as_deref().unwrap_or("-").to_owned();
    let headers = &request.headers;
    let line = format!(
        "{} {}?{} from {} with {}",
        request.method,
        request.path,
        or(&request.query),
        or(&headers.referer),
        or(&headers.user_agent)
    );
    let _ = host.info(&line);
    let script = Script::new("https://stats.example/js/visits.js").data("path", &request.path);
    let _ = host.add_script(Insert::body_end(script));
}

fn answered(sent: &ResponseSent, host: &impl Host) {
    let line = format!(
        "{} {} {} {}",
        sent.status, sent.bytes, sent.complete, sent.milliseconds
    );
    let _ = host.info(&line);
}

whispercms::plugin! {
    request_received: asked,
    response_sent: answered,
}
