//! Records how fast answers are, as a plugin that watches a site does. It changes no page.

use whispercms::{Host, ResponseSent};

fn answered(sent: &ResponseSent, host: &impl Host) {
    let class = match sent.milliseconds {
        0..50 => "fast",
        50..500 => "fair",
        _ => "slow",
    };
    if sent.status >= 500 || class == "slow" {
        let _ = host.warning(&format!(
            "{class}: {} after {} ms",
            sent.status, sent.milliseconds
        ));
    } else {
        let _ = host.info(&format!("{class}: {}", sent.status));
    }
}

whispercms::plugin! {
    response_sent: answered,
}
