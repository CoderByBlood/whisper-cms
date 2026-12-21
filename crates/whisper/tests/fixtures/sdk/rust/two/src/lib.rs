//! Logs requests, and the start of the server.

use whispercms::{Host, RequestReceived, SystemStarted};

fn on_request(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

fn on_started(started: &SystemStarted, host: &impl Host) {
    let _ = host.info(&started.commit);
}

whispercms::plugin! {
    request_received: on_request,
    system_started: on_started,
}
