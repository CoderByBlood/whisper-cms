//! Logs the path of each request.

use whispercms::{Host, RequestReceived};

fn on_request(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

whispercms::plugin! {
    request_received: on_request,
}
