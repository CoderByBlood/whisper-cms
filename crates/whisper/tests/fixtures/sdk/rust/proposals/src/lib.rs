//! Proposes everything that a plugin can, and logs what the host says to each proposal as
//! `name=number`: 0 when it was taken. The AssemblyScript fixture of the same name does the same
//! (specs/026-plugin-response-proposals SC-008).

use whispercms::{
    ContentResolved, Header, Host, Html, Insert, Link, Meta, ProposeError, Redirect,
    RequestReceived, ResponseAnswering, Script, Status,
};

const SCRIPT: &str = "https://stats.example/js/s.js";

/// Logs what came of the proposal `name`.
fn tell(host: &impl Host, name: &str, result: Result<(), ProposeError>) {
    let number = match result {
        Ok(()) => 0,
        Err(ProposeError::OutOfPhase) => -1,
        Err(ProposeError::Denied) => -2,
        Err(ProposeError::Refused(refusal)) => refusal.number(),
    };
    let _ = host.info(&format!("{name}={number}"));
}

fn start(host: &impl Host) {
    tell(host, "start", host.propose(Status::GONE));
}

/// Another answer for the addresses that say so.
fn on_request(request: &RequestReceived, host: &impl Host) {
    match request.path.as_str() {
        "/gone/" => tell(host, "gone", host.propose(Status::GONE)),
        "/moved/" => tell(host, "moved", host.propose(Redirect::to("/about/"))),
        "/moved-for-good/" => {
            let redirect = Redirect::to("/about/").permanent();
            tell(host, "moved for good", host.propose(redirect));
        }
        "/refused/" => refused(host),
        _ => {}
    }
}

/// Everything that is refused at once.
fn refused(host: &impl Host) {
    let refused = [
        ("status", host.propose(Status::new(200))),
        (
            "address",
            host.propose(Redirect::to("https://other.example/")),
        ),
        ("header", host.propose(Header::new("set-cookie", "a=b"))),
        ("value", host.propose(Header::new("x-robots-tag", "a\nb"))),
        (
            "entry",
            host.propose(Insert::head_end(Meta::name("viewport", "width=1"))),
        ),
        (
            "markup",
            host.propose(Insert::body_end(Html::new("<iframe></iframe>"))),
        ),
        (
            "source",
            host.add_script(Insert::body_end(Script::new("https://other.example/s.js"))),
        ),
        (
            "too large",
            host.propose(Insert::body_end(Html::new("a".repeat(16 * 1024 + 1)))),
        ),
    ];
    for (name, result) in refused {
        tell(host, name, result);
    }
    let last = (0..17)
        .map(|_| host.propose(Header::new("x-robots-tag", "noindex")))
        .last();
    tell(host, "too many", last.unwrap_or(Ok(())));
}

/// Everything about one item.
fn on_content(content: &ContentResolved, host: &impl Host) {
    let address = format!("https://example.com{}", content.address);
    let german = Link::new("alternate", "https://example.com/de/").hreflang("de");
    let feed = Link::new("alternate", "/feed/")
        .title("News")
        .media_type("application/rss+xml");
    let results = [
        (
            "robots",
            host.propose(Header::new("x-robots-tag", "noindex")),
        ),
        (
            "description",
            host.propose(Insert::head_start(Meta::name(
                "description",
                "Boats & \"rivers\"",
            ))),
        ),
        (
            "title",
            host.propose(Insert::head_end(Meta::property("og:title", "Boats"))),
        ),
        (
            "canonical",
            host.propose(Insert::head_end(Link::new("canonical", &address))),
        ),
        ("german", host.propose(Insert::head_end(german))),
        ("feed", host.propose(Insert::head_end(feed))),
        (
            "top",
            host.propose(Insert::body_start(Html::new("<p>Top</p>"))),
        ),
    ];
    for (name, result) in results {
        tell(host, name, result);
    }
}

/// What is for some pages, and scripts of each way of loading.
fn on_answering(_: &ResponseAnswering, host: &impl Host) {
    let posts = Insert::body_end(Html::new("<p>A post</p>"))
        .on_kind("post")
        .on_kind("home");
    let below = Insert::body_end(Html::new("<p>Below</p>")).below("/about/");
    let plain = Script::new(SCRIPT).data("domain", "example.com");
    let whole = Script::new(SCRIPT).load_async().integrity(
        "sha384-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
    );
    let results = [
        ("late", host.propose(Status::GONE)),
        ("posts", host.propose(posts)),
        ("below", host.propose(below)),
        ("deferred", host.add_script(Insert::body_end(plain))),
        ("async", host.add_script(Insert::head_end(whole))),
        (
            "module",
            host.add_script(Insert::head_end(Script::new(SCRIPT).module()).on_kind("page")),
        ),
    ];
    for (name, result) in results {
        tell(host, name, result);
    }
}

whispercms::plugin! {
    start: start,
    request_received: on_request,
    content_resolved: on_content,
    response_answering: on_answering,
}
