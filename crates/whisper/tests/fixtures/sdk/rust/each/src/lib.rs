//! Logs one value of each event of a request and of the system, and what the host cut of it.

use whispercms::{
    ContentResolved, Host, RequestReceived, ResponseAnswering, ResponseSent, SystemStarted,
    SystemStopping,
};

fn say(host: &impl Host, event: &str, value: &str, cut: &[String]) {
    let _ = host.info(&format!("{event} {value} cut=[{}]", cut.join(",")));
}

fn on_request(event: &RequestReceived, host: &impl Host) {
    say(host, "request.received", &event.path, &event.cut);
}

fn on_resolved(event: &ContentResolved, host: &impl Host) {
    say(host, "content.resolved", &event.address, &event.cut);
}

fn on_answering(event: &ResponseAnswering, host: &impl Host) {
    say(host, "response.answering", &event.status.to_string(), &event.cut);
}

fn on_sent(event: &ResponseSent, host: &impl Host) {
    say(host, "response.sent", &event.status.to_string(), &event.cut);
}

fn on_started(event: &SystemStarted, host: &impl Host) {
    say(host, "system.started", &event.commit, &event.cut);
}

fn on_stopping(event: &SystemStopping, host: &impl Host) {
    say(host, "system.stopping", &event.commit, &event.cut);
}

whispercms::plugin! {
    request_received: on_request,
    content_resolved: on_resolved,
    response_answering: on_answering,
    response_sent: on_sent,
    system_started: on_started,
    system_stopping: on_stopping,
}
