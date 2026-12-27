//! Looks up published content in every phase that can, and says what it got. The AssemblyScript fixture of the
//! same name does the same (specs/038-sitemaps-discovery contracts/sdk.md).

use serde::Serialize;
use whispercms::site::{Items, LookupError, Test};
use whispercms::{
    Answer, ContentResolved, EndpointRequest, Host, Insert, Meta, RequestReceived, ResponseAnswering,
};

whispercms::endpoint! {
    /// Answers with what a lookup gave.
    Ask = GET "ask" at "ask/{what}" {}
}

/// Says in the page what it shows.
fn describe(name: &str, host: &impl Host) {
    let told = match host.site().shown_text() {
        Ok(Some(item)) => format!("{}: {}", item.title, item.text.unwrap_or_default()),
        Ok(None) => "nothing".to_owned(),
        Err(error) => error.to_string(),
    };
    let _ = host.propose(Insert::head_end(Meta::name(name, &told)));
}

fn on_request(_: &RequestReceived, host: &impl Host) {
    describe("received", host);
}

fn on_content(_: &ContentResolved, host: &impl Host) {
    describe("resolved", host);
}

fn on_answer(_: &ResponseAnswering, host: &impl Host) {
    describe("answering", host);
}

/// What was looked up, as JSON.
fn told<T: Serialize>(found: Result<T, LookupError>) -> Answer {
    let json = match found {
        Ok(found) => serde_json::to_string(&found),
        Err(error) => serde_json::to_string(&error.to_string()),
    };
    Answer::json(&json.unwrap_or_default())
}

fn ask(request: &EndpointRequest, host: &impl Host) -> Answer {
    let site = host.site();
    match request.segment("what").unwrap_or_default() {
        "item" => told(site.item("/recipes/soup/")),
        "text" => told(site.item_text("/recipes/soup/")),
        "missing" => told(site.item("/no/")),
        "hidden" => told(site.item("/2026/12/later/")),
        "posts" => told(site.items(&Items::of("post").per_page(2).page(2).with_text())),
        "recipes" => {
            let many = Items::of("recipes").field("servings", Test::AtLeast, 4);
            told(site.items(&many.descending("price")))
        }
        "words" => told(site.items(&Items::all().words("hot").newest())),
        "pages" => told(site.items(&Items::of("page").below("/"))),
        "around" => told(site.around("/2026/12/second/")),
        "listings" => told(site.listings()),
        "shown" => told(site.shown()),
        "often" => {
            let mut last = site.listings();
            for _ in 0..20 {
                last = site.listings();
            }
            told(last)
        }
        "body" => told(site.items(&Items::of("post").with_bodies())),
        _ => Answer::status(404),
    }
}

whispercms::plugin! {
    request_received: on_request,
    content_resolved: on_content,
    response_answering: on_answer,
    endpoints: [Ask => ask],
}
