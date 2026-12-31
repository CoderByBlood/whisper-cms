//! Greets each visitor in the language that their browser prefers, and says something else to who comes from within the
//! site. What it adds depends on the visitor, so no two of them need to get the same page.

use whispercms::{Header, Host, Html, Insert, RequestReceived};

fn greet(request: &RequestReceived, host: &impl Host) {
    if request.feed.is_some() {
        return;
    }
    let headers = &request.headers;
    let language = headers.accept_language.as_deref().unwrap_or("en");
    let back = headers
        .referer
        .as_deref()
        .is_some_and(|from| from.starts_with("https://example.com/"));
    let words = match (language.get(..2).unwrap_or("en"), back) {
        ("de", false) => "Willkommen!",
        ("de", true) => "Schön, dass Sie weiterlesen.",
        ("fr", false) => "Bienvenue !",
        ("fr", true) => "Merci de continuer à lire.",
        (_, false) => "Welcome!",
        (_, true) => "Good to see you again.",
    };
    let _ = host.propose(Header::new("vary", "accept-language, referer"));
    let _ = host.propose(Insert::body_start(Html::new(format!("<p>{words}</p>"))));
}

whispercms::plugin! {
    request_received: greet,
}
