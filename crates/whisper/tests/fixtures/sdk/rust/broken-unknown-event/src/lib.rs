//! Names an event that does not exist.

use whispercms::{Host, RequestReceived};

fn on_request(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

whispercms::plugin! {
    request_recieved: on_request,
}
