//! Reads an event where there is none.

use whispercms::{Host, RequestReceived};

fn on_start(host: &impl Host) {
    if let Err(error) = host.event::<RequestReceived>() {
        let _ = host.warning(&error.to_string());
    }
}

fn on_request(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

whispercms::plugin! {
    start: on_start,
    request_received: on_request,
}
