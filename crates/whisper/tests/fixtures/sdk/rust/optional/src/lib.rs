//! Logs the path of each request, when it may.

use whispercms::{Host, LogError, RequestReceived};

fn on_request(request: &RequestReceived, host: &impl Host) {
    if host.info(&request.path) == Err(LogError::Denied) {
        // Without the log, there is nothing else to do.
    }
}

whispercms::plugin! {
    request_received: on_request,
}
