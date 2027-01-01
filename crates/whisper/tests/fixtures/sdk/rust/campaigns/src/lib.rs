//! Records from which campaign a visitor comes, as a plugin for marketing does, and adds its script to each page.

use whispercms::{Host, Insert, RequestReceived, Script};

fn asked(request: &RequestReceived, host: &impl Host) {
    let query = request.query.as_deref().unwrap_or_default();
    let named = |name: &str| {
        let parts = query.split('&').filter_map(|part| part.split_once('='));
        parts
            .filter(|(key, _)| *key == name)
            .map(|(_, value)| value.to_owned())
            .next()
    };
    let [source, medium, campaign] = ["utm_source", "utm_medium", "utm_campaign"].map(named);
    if let Some(source) = &source {
        let or = |value: Option<String>| value.unwrap_or_default();
        let _ = host.info(&format!("{source} {} {}", or(medium), or(campaign)));
    }
    let script = Script::new("https://ads.example/tag/tag.js").load_async();
    let _ = host.add_script(Insert::head_end(
        script.data("source", source.as_deref().unwrap_or("none")),
    ));
}

whispercms::plugin! {
    request_received: asked,
}
