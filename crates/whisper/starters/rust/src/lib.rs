//! {{name}}: logs the path of each request.

use whispercms::{Host, RequestReceived};

/// Logs the path of `request`. A line that the host does not write, as when the site does not
/// grant the log, is nothing to stop for.
fn on_request(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

whispercms::plugin! {
    request_received: on_request,
}
