//! Has two handlers for one event.

use whispercms::{Host, RequestReceived};

fn first(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

fn second(request: &RequestReceived, host: &impl Host) {
    let _ = host.debug(&request.path);
}

whispercms::plugin! {
    request_received: first,
    request_received: second,
}
