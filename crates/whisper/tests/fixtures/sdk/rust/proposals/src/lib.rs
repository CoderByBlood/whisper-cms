//! Proposes everything that a plugin can, and logs what the host says to each proposal as
//! `name=number`: 0 when it was taken. The AssemblyScript fixture of the same name does the same
//! (specs/026-plugin-response-proposals SC-008).

use whispercms::{
    ContentResolved, Header, Host, Html, Insert, Link, MenuItem, Meta, ProposeError, Redirect,
    RequestReceived, ResponseAnswering, Script, Status, Widget,
};

const SCRIPT: &str = "https://stats.example/js/s.js";

/// What came of the proposal `name`.
fn told(name: &str, result: Result<(), ProposeError>) -> String {
    let number = match result {
        Ok(()) => 0,
        Err(ProposeError::OutOfPhase) => -1,
        Err(ProposeError::Denied) => -2,
        Err(ProposeError::Refused(refusal)) => refusal.number(),
    };
    format!("{name}={number}")
}

/// Logs what came of the proposal `name`.
fn tell(host: &impl Host, name: &str, result: Result<(), ProposeError>) {
    let _ = host.info(&told(name, result));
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
        "/menu/" => menu(host),
        "/refused/" => refused(host),
        "/widget/" => widget(host),
        _ => {}
    }
}

/// Entries for a menu, and those that are refused.
fn menu(host: &impl Host) {
    let boats = MenuItem::new("Boats", "/shop/boats/");
    let more = MenuItem::heading("More").below(MenuItem::new("Mail", "mailto:shop@example.com"));
    let shop = MenuItem::new("Shop & \"more\"", "/shop/")
        .below(boats)
        .below(more);
    let cart = || MenuItem::new("Cart", "/shop/cart/");
    let deep = (0..5).fold(cart(), |below, _| MenuItem::heading("a").below(below));
    let many = (0..16).fold(cart(), |all, _| all.below(cart()));
    let results = [
        ("shop", host.propose(shop.at_start("primary"))),
        (
            "cart",
            host.propose(
                cart()
                    .at_end("primary")
                    .on_kind("home")
                    .on_kind("not-found")
                    .below_path("/menu/"),
            ),
        ),
        ("bad address", host.propose(MenuItem::new("a", "javascript:a()").at_end("primary"))),
        ("bad label", host.propose(MenuItem::new("", "/").at_end("primary"))),
        ("bad heading", host.propose(MenuItem::heading("a").at_end("primary"))),
        ("too deep", host.propose(deep.at_end("primary"))),
        ("too many entries", host.propose(many.at_end("primary"))),
    ];
    for (name, result) in results {
        tell(host, name, result);
    }
}

/// What a widget shows, and what is refused of widgets, on one line: a plugin may log 100 a minute.
fn widget(host: &impl Host) {
    let rope = Widget::new("offers", "<p>\"Rope\" &amp; more</p>").title("Offers & \"more\"");
    let results = [
        ("widget", host.propose(rope.clone())),
        ("again", host.propose(rope.on_kind("home").on_kind("not-found").below("/widget/"))),
        ("nothing", host.propose(Widget::new("offers", ""))),
        ("undeclared", host.propose(Widget::new("lost", "a"))),
        ("bad title", host.propose(Widget::new("offers", "a").title(""))),
        ("an id", host.propose(Widget::new("offers", "<p id=\"a\">a</p>"))),
        ("too large", host.propose(Widget::new("offers", "a".repeat(16 * 1024 + 1)))),
    ];
    let results = results.map(|(name, result)| told(name, result));
    let _ = host.info(&results.join(" "));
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
        ("late entry", host.propose(MenuItem::new("a", "/").at_end("primary"))),
        ("late widget", host.propose(Widget::new("offers", "a"))),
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
