//! Handles an event with another event's data.

use whispercms::{Host, SystemStarted};

fn on_request(started: &SystemStarted, host: &impl Host) {
    let _ = host.info(&started.commit);
}

whispercms::plugin! {
    request_received: on_request,
}
