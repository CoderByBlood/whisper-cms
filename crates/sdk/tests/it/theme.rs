//! `theme!`, and the call of its routes (specs/025-theme-runtime/contracts/sdk-rust.md).

use serde_json::{Value, json};
use whispercms::theme::{Answer, Found, Item, Request, Site, route, section, section_len};
use whispercms::{Host, Level, Recorder};

fn on_start(host: &impl Host) {
    let _ = host.info("start");
}

fn any(request: &Request, _: &impl Site) -> Answer {
    Answer::page("index").with("route", &request.route)
}

fn post(_: &Request, site: &impl Site) -> Answer {
    let title = site.found().item().map(|item| item.title);
    Answer::page("post").with("title", title)
}

fn broken(_: &Request, _: &impl Site) -> Answer {
    // JSON has only text as names.
    let unwritable = std::collections::BTreeMap::from([((1, 2), 3)]);
    Answer::page("x")
        .with("a", &unwritable)
        .with("b", unwritable)
}

whispercms::theme! {
    start: on_start,
    post: post,
    fallback: any,
    home: any,
    page: any,
    author_archive: any,
    date_archive: any,
    search: any,
    not_found: any,
    item("recipes"): any,
    listing("recipes"): any,
    archive("categories"): any,
    archive("tags"): broken,
    address("/projects/{name}/"): any,
    feed: any,
    feed("rss"): any,
    feed("atom", "/news/{name}/"): any,
}

/// Has the route `number` answered by a site that was asked for `/a/` and found a post.
fn answered(number: i32, length: i32) -> (bool, Recorder) {
    let item = Item {
        title: "Soup".to_owned(),
        ..Item::default()
    };
    let site = Recorder::new()
        .with_request(&Request::example("/a/"))
        .with_found(&Found::of_item("post", item));
    let result = route(&site, number, length, &__whispercms_routes());
    (result.is_ok(), site)
}

#[test]
fn each_route_calls_its_handler_by_its_number() {
    assert_eq!(__whispercms_routes::<Recorder>().len(), 16);
    let answer = |number, length| {
        let (good, site) = answered(number, length);
        assert!(good, "{:?}", site.lines());
        let answers = site.answers();
        serde_json::from_slice::<Value>(&answers.concat()).unwrap_or_default()
    };
    let expected = json!({"context": {"title": "Soup"}, "template": "post"});
    // Whatever length the host says that the request has.
    for length in [-1, 0, 10, 10_000] {
        assert_eq!(answer(0, length), expected);
    }
    let expected = json!({"context": {"route": "fallback"}, "template": "index"});
    assert_eq!(answer(1, 0), expected);
    assert_eq!(answer(12, 0), expected);
}

#[test]
fn what_cannot_be_answered_fails_and_says_why() {
    let told = |(good, site): (bool, Recorder)| {
        assert!(!good && site.answers().is_empty());
        let lines = site.lines();
        assert_eq!(lines.len(), 1);
        lines
            .into_iter()
            .map(|(level, text)| {
                assert_eq!(level, Level::Error);
                text
            })
            .collect::<String>()
    };
    for number in [-1, 16] {
        let expected = format!("route {number} could not be answered: the theme has no such route");
        assert_eq!(told(answered(number, 0)), expected);
    }
    let unwritten = told(answered(11, 0));
    assert!(unwritten.contains("`a` cannot be written"), "{unwritten}");
    assert!(unwritten.contains("; `b` cannot be written"), "{unwritten}");
    let site = Recorder::new();
    let good = route(&site, 0, 0, &__whispercms_routes()).is_ok();
    assert!(told((good, site)).ends_with("there is no event to read here"));
}

#[test]
fn start_is_called_with_the_host() {
    let host = Recorder::new();
    on_start(&host);
    assert_eq!(host.lines(), [(Level::Info, "start".to_owned())]);
}

#[test]
fn a_request_is_read_as_the_host_writes_it_and_what_is_not_known_is_ignored() {
    let data = br#"{"route":"post","method":"GET","path":"/2026/12/hello/","query":{"q":["boats","b"],
        "e":[]},"segments":{"name":"boat"},"headers":{"accept-language":"en","x-new":"1"},
        "cut":["query"],"moment":"2026-12-21T09:00:00Z","site":{"title":"Example",
        "address":"https://example.com/","home":"/","time_zone":"UTC","language":"pt-BR","search":"/busca/",
        "feeds":{"rss":"/feed/","atom":"/feed/atom/"},"more":1},"found":"post","new":{}}"#;
    let request: Request = serde_json::from_slice(data).unwrap();
    assert_eq!(
        (request.query("q"), request.query("e")),
        (Some("boats"), None)
    );
    assert_eq!(request.query("z"), None);
    let example = Request::example("/projects/raft/").with_segment("name", "raft");
    assert_eq!(example.segment("name"), Some("raft"));
    assert_eq!(request.segment("name"), Some("boat"));
    assert_eq!(request.headers.accept_language.as_deref(), Some("en"));
    assert_eq!(
        (request.site.title.as_str(), request.site.description),
        ("Example", None)
    );
    let (language, search) = (request.site.language, request.site.search);
    assert_eq!(language.as_deref(), Some("pt-BR"));
    assert_eq!(search.as_deref(), Some("/busca/"));
    assert_eq!(example.site.search, None);
    let feeds = request.site.feeds.unwrap();
    assert_eq!(
        (feeds.rss.as_str(), feeds.atom.as_str()),
        ("/feed/", "/feed/atom/")
    );
    assert_eq!(example.site.feeds, None);
    assert_eq!(
        (request.found.as_str(), request.cut),
        ("post", vec!["query".to_owned()])
    );
}

/// It is a whole request, as a handler may look at any of it.
#[test]
fn an_example_is_a_request_for_a_page_of_a_site() {
    let request = Request::example("/projects/boat/");
    assert_eq!(
        [
            &request.route,
            &request.method,
            &request.path,
            &request.moment
        ],
        ["fallback", "GET", "/projects/boat/", "2026-12-21T09:00:00Z"]
    );
    let site = request.site;
    assert_eq!(
        [&site.title, &site.address, &site.home, &site.time_zone],
        ["Example", "https://example.com/", "/", "UTC"]
    );
}

#[test]
fn the_section_has_the_routes_in_their_order() {
    const ROUTES: &[(&str, &str)] = &[
        ("author_archive", ""),
        ("fallback", ""),
        ("item", "recipes"),
        ("address", "/projects/{name}/"),
        ("feed", ""),
        ("feed", "rss /podcast/"),
    ];
    const LENGTH: usize = section_len(&[], ROUTES, &[]);
    assert_eq!(section_len(&[], std::hint::black_box(ROUTES), &[]), LENGTH);
    let written = section::<LENGTH>(&[], std::hint::black_box(ROUTES), &[]);
    assert_eq!(
        String::from_utf8_lossy(&written),
        "host-interface=^0.3.1\nkind=theme\nGET author-archive\nGET fallback\nGET item:recipes\n\
         GET /projects/{name}/\nGET feed\nGET feed:rss /podcast/\n"
    );
    assert_eq!(
        &section::<4>(&[], ROUTES, &[]),
        b"host",
        "a shorter section is cut"
    );
}
