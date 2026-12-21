//! Never ends handling a request.

use whispercms::{Host, RequestReceived};

fn on_request(_: &RequestReceived, _: &impl Host) {
    loop {
        std::hint::black_box(());
    }
}

whispercms::plugin! {
    request_received: on_request,
}
