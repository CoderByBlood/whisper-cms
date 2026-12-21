//! Panics on every request.

use whispercms::{Host, RequestReceived};

fn on_request(request: &RequestReceived, _: &impl Host) {
    panic!("no handler for {}", request.path);
}

whispercms::plugin! {
    request_received: on_request,
}
