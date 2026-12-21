//! Takes more memory than it may.

use whispercms::{Host, RequestReceived};

fn on_request(request: &RequestReceived, host: &impl Host) {
    let large = vec![1_u8; 128 << 20];
    let _ = host.info(&format!("{} {}", request.path, std::hint::black_box(large).len()));
}

whispercms::plugin! {
    request_received: on_request,
}
