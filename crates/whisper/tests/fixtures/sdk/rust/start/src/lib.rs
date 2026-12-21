//! Logs when the server starts.

use whispercms::Host;

fn on_start(host: &impl Host) {
    let _ = host.info("ready");
}

whispercms::plugin! {
    start: on_start,
}
