//! The proposals of plugins as the host gets them, and what it says to them
//! (specs/026-plugin-response-proposals/contracts/sdk.md, host-interface.md).

use std::cell::RefCell;

use serde_json::{Value, json};
use whispercms::feed::Format;
use whispercms::theme::Request;
use whispercms::{
    Element, Header, Host, Html, Insert, Level, Link, MenuItem, Meta, Proposal, ProposeError,
    Recorder, Redirect, Refusal, Script, Status, Widget,
};

/// Answers every proposal with a number, and keeps which function got what.
struct Numbered(i32, RefCell<Vec<(&'static str, Value)>>);

impl Numbered {
    fn new(number: i32) -> Self {
        Self(number, RefCell::default())
    }

    fn keep(&self, function: &'static str, proposal: &[u8]) -> i32 {
        let read = serde_json::from_slice(proposal).unwrap_or_default();
        self.1.borrow_mut().push((function, read));
        self.0
    }
}

impl Host for Numbered {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }

    fn write_proposal(&self, proposal: &[u8]) -> i32 {
        self.keep("response", proposal)
    }

    fn write_script(&self, proposal: &[u8]) -> i32 {
        self.keep("script", proposal)
    }
}

/// A host of before there were proposals.
struct Older;

impl Host for Older {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }
}

#[test]
fn each_kind_is_written_as_the_host_interface_has_it() {
    let host = Numbered::new(0);
    let results = [
        host.propose(Status::GONE),
        host.propose(Redirect::to("/new/")),
        host.propose(Redirect::to("/new/").permanent()),
        host.propose(Header::new("x-robots-tag", "noindex")),
        host.propose(Insert::head_start(Meta::name("description", "Boats"))),
        host.propose(Insert::head_end(Meta::property("og:title", "Boats"))),
        host.propose(Insert::head_end(Link::new(
            "canonical",
            "https://example.com/",
        ))),
        host.propose(Insert::head_end(
            Link::new("alternate", "/de/")
                .hreflang("de")
                .title("Boote")
                .media_type("text/html"),
        )),
        host.propose(Insert::body_start(Html::new("<p>\"Now\"</p>"))),
        host.propose(
            Insert::body_end(Html::new("<p>Closed.</p>"))
                .on_kind("post")
                .on_kind("page")
                .below("/blog/"),
        ),
        host.add_script(Insert::head_end(Script::new("https://a.example/s.js"))),
        host.add_script(
            Insert::body_end(
                Script::new("https://a.example/s.js")
                    .load_async()
                    .integrity("sha384-abc")
                    .data("domain", "example.com"),
            )
            .on_kind("post"),
        ),
        host.add_script(Insert::body_end(
            Script::new("https://a.example/s.js").module(),
        )),
    ];
    assert!(results.iter().all(Result::is_ok));
    let expected = [
        ("response", json!({"status": 410})),
        ("response", json!({"redirect": "/new/", "permanent": false})),
        ("response", json!({"redirect": "/new/", "permanent": true})),
        ("response", json!({"header": ["x-robots-tag", "noindex"]})),
        (
            "response",
            json!({"insert": "head-start", "meta": {"name": "description", "content": "Boats"}}),
        ),
        (
            "response",
            json!({"insert": "head-end", "meta": {"property": "og:title", "content": "Boats"}}),
        ),
        (
            "response",
            json!({"insert": "head-end", "link": {"rel": "canonical", "href": "https://example.com/"}}),
        ),
        (
            "response",
            json!({"insert": "head-end", "link": {
                "rel": "alternate", "href": "/de/", "hreflang": "de", "title": "Boote",
                "type": "text/html",
            }}),
        ),
        (
            "response",
            json!({"insert": "body-start", "html": "<p>\"Now\"</p>"}),
        ),
        (
            "response",
            json!({"insert": "body-end", "html": "<p>Closed.</p>",
                "when": {"kinds": ["post", "page"], "path": "/blog/"}}),
        ),
        (
            "script",
            json!({"insert": "head-end", "script": "https://a.example/s.js", "load": "defer"}),
        ),
        (
            "script",
            json!({"insert": "body-end", "script": "https://a.example/s.js", "load": "async",
                "integrity": "sha384-abc", "data": {"domain": "example.com"},
                "when": {"kinds": ["post"]}}),
        ),
        (
            "script",
            json!({"insert": "body-end", "script": "https://a.example/s.js", "load": "module"}),
        ),
    ];
    assert_eq!(*host.1.borrow(), expected);
}

/// Every element, which the host's own tests check too (specs/031-feeds/contracts/sdk.md).
#[test]
#[expect(clippy::too_many_lines, reason = "a list of all")]
fn each_element_of_a_feed_is_written_as_the_host_interface_has_it() {
    let made: Vec<Proposal> = vec![
        Insert::feed(Element::hub("https://hub.example/")).into(),
        Insert::feed(Element::copyright("copyright")).into(),
        Insert::feed(Element::image("/x/a")).into(),
        Insert::feed(Element::ttl(60)).into(),
        Insert::feed(Element::update_period("daily")).into(),
        Insert::feed(Element::update_frequency(2)).into(),
        Insert::feed(Element::itunes_category("itunes category")).into(),
        Insert::feed(Element::itunes_type("serial")).into(),
        Insert::feed(Element::itunes_new_feed_url("https://example.com/new/")).into(),
        Insert::feed(Element::podcast_guid(
            "917393e3-1b1e-5cef-ace4-edaa54e1f810",
        ))
        .into(),
        Insert::feed(Element::podcast_medium("podcast")).into(),
        Insert::feed(Element::itunes_subcategory("Leisure", "Hobbies")).into(),
        Insert::feed(Element::itunes_complete()).into(),
        Insert::feed(Element::podcast_locked(true)).into(),
        Insert::feed(Element::podcast_locked(false)).into(),
        Insert::feed(
            Element::link("related", "/x/a")
                .attribute("type", "text/html")
                .attribute("title", "More")
                .attribute("hreflang", "de"),
        )
        .into(),
        Insert::feed(Element::category("category")).into(),
        Insert::feed(Element::creator("creator")).into(),
        Insert::feed(Element::subject("subject")).into(),
        Insert::feed(Element::rights("rights")).into(),
        Insert::feed(Element::itunes_author("itunes author")).into(),
        Insert::feed(Element::itunes_title("itunes title")).into(),
        Insert::feed(Element::itunes_subtitle("itunes subtitle")).into(),
        Insert::feed(Element::itunes_summary("itunes summary")).into(),
        Insert::feed(Element::itunes_image("/x/a")).into(),
        Insert::feed(Element::itunes_explicit(true)).into(),
        Insert::feed(Element::podcast_funding("podcast funding", "/x/a")).into(),
        Insert::feed(
            Element::podcast_person("podcast person")
                .attribute("role", "guest")
                .attribute("group", "cast")
                .attribute("img", "/x/p.png")
                .attribute("href", "https://a.example/"),
        )
        .into(),
        Insert::feed(
            Element::podcast_location("podcast location")
                .attribute("rel", "subject")
                .attribute("geo", "geo:1,2")
                .attribute("osm", "R1")
                .attribute("country", "DE"),
        )
        .into(),
        Insert::feed(
            Element::podcast_license("podcast license").attribute("url", "https://a.example/"),
        )
        .into(),
        Insert::feed(Element::podcast_txt("podcast txt").attribute("purpose", "verify")).into(),
        Insert::feed(Element::itunes_block()).into(),
        Insert::entry(Element::enclosure("/x/a", 1_234, "audio/mpeg")).into(),
        Insert::entry(
            Element::media_content("/x/a")
                .attribute("type", "image/png")
                .attribute("medium", "image")
                .attribute("width", "2")
                .attribute("height", "1")
                .attribute("duration", "3"),
        )
        .into(),
        Insert::entry(
            Element::media_thumbnail("/x/a")
                .attribute("width", "2")
                .attribute("height", "1"),
        )
        .into(),
        Insert::entry(Element::media_description("media description")).into(),
        Insert::entry(Element::media_credit("media credit")).into(),
        Insert::entry(Element::itunes_duration("1:02:03")).into(),
        Insert::entry(Element::itunes_episode(3)).into(),
        Insert::entry(Element::itunes_season(3)).into(),
        Insert::entry(Element::itunes_episode_type("bonus")).into(),
        Insert::entry(
            Element::podcast_transcript("/x/a", "application/json")
                .attribute("language", "de")
                .attribute("rel", "captions"),
        )
        .into(),
        Insert::entry(Element::podcast_chapters("/x/a", "application/json")).into(),
        Insert::entry(Element::podcast_season(3).attribute("name", "One")).into(),
        Insert::entry(Element::podcast_episode("3.5").attribute("display", "3b")).into(),
        Insert::entry(
            Element::link("related", "/x/a")
                .attribute("type", "text/html")
                .attribute("title", "More")
                .attribute("hreflang", "de"),
        )
        .into(),
        Insert::entry(Element::category("category")).into(),
        Insert::entry(Element::creator("creator")).into(),
        Insert::entry(Element::subject("subject")).into(),
        Insert::entry(Element::rights("rights")).into(),
        Insert::entry(Element::itunes_author("itunes author")).into(),
        Insert::entry(Element::itunes_title("itunes title")).into(),
        Insert::entry(Element::itunes_subtitle("itunes subtitle")).into(),
        Insert::entry(Element::itunes_summary("itunes summary")).into(),
        Insert::entry(Element::itunes_image("/x/a")).into(),
        Insert::entry(Element::itunes_explicit(true)).into(),
        Insert::entry(Element::podcast_funding("podcast funding", "/x/a")).into(),
        Insert::entry(
            Element::podcast_person("podcast person")
                .attribute("role", "guest")
                .attribute("group", "cast")
                .attribute("img", "/x/p.png")
                .attribute("href", "https://a.example/"),
        )
        .into(),
        Insert::entry(
            Element::podcast_location("podcast location")
                .attribute("rel", "subject")
                .attribute("geo", "geo:1,2")
                .attribute("osm", "R1")
                .attribute("country", "DE"),
        )
        .into(),
        Insert::entry(
            Element::podcast_license("podcast license").attribute("url", "https://a.example/"),
        )
        .into(),
        Insert::entry(Element::podcast_txt("podcast txt").attribute("purpose", "verify")).into(),
        Insert::entry(Element::itunes_block()).into(),
    ];
    let expected = [
        json!({"insert": "feed", "element": "link", "attributes": {"rel": "hub", "href": "https://hub.example/"}}),
        json!({"insert": "feed", "element": "copyright", "text": "copyright"}),
        json!({"insert": "feed", "element": "image", "attributes": {"url": "/x/a"}}),
        json!({"insert": "feed", "element": "ttl", "text": "60"}),
        json!({"insert": "feed", "element": "sy:updatePeriod", "text": "daily"}),
        json!({"insert": "feed", "element": "sy:updateFrequency", "text": "2"}),
        json!({"insert": "feed", "element": "itunes:category", "attributes": {"text": "itunes category"}}),
        json!({"insert": "feed", "element": "itunes:type", "text": "serial"}),
        json!({"insert": "feed", "element": "itunes:new-feed-url", "text": "https://example.com/new/"}),
        json!({"insert": "feed", "element": "podcast:guid", "text": "917393e3-1b1e-5cef-ace4-edaa54e1f810"}),
        json!({"insert": "feed", "element": "podcast:medium", "text": "podcast"}),
        json!({"insert": "feed", "element": "itunes:category", "attributes": {"text": "Leisure"}, "children": [{"element": "itunes:category", "attributes": {"text": "Hobbies"}}]}),
        json!({"insert": "feed", "element": "itunes:complete", "text": "Yes"}),
        json!({"insert": "feed", "element": "podcast:locked", "text": "yes"}),
        json!({"insert": "feed", "element": "podcast:locked", "text": "no"}),
        json!({"insert": "feed", "element": "link", "attributes": {"rel": "related", "href": "/x/a", "type": "text/html", "title": "More", "hreflang": "de"}}),
        json!({"insert": "feed", "element": "category", "text": "category"}),
        json!({"insert": "feed", "element": "dc:creator", "text": "creator"}),
        json!({"insert": "feed", "element": "dc:subject", "text": "subject"}),
        json!({"insert": "feed", "element": "dc:rights", "text": "rights"}),
        json!({"insert": "feed", "element": "itunes:author", "text": "itunes author"}),
        json!({"insert": "feed", "element": "itunes:title", "text": "itunes title"}),
        json!({"insert": "feed", "element": "itunes:subtitle", "text": "itunes subtitle"}),
        json!({"insert": "feed", "element": "itunes:summary", "text": "itunes summary"}),
        json!({"insert": "feed", "element": "itunes:image", "attributes": {"href": "/x/a"}}),
        json!({"insert": "feed", "element": "itunes:explicit", "text": "true"}),
        json!({"insert": "feed", "element": "podcast:funding", "text": "podcast funding", "attributes": {"url": "/x/a"}}),
        json!({"insert": "feed", "element": "podcast:person", "text": "podcast person", "attributes": {"role": "guest", "group": "cast", "img": "/x/p.png", "href": "https://a.example/"}}),
        json!({"insert": "feed", "element": "podcast:location", "text": "podcast location", "attributes": {"rel": "subject", "geo": "geo:1,2", "osm": "R1", "country": "DE"}}),
        json!({"insert": "feed", "element": "podcast:license", "text": "podcast license", "attributes": {"url": "https://a.example/"}}),
        json!({"insert": "feed", "element": "podcast:txt", "text": "podcast txt", "attributes": {"purpose": "verify"}}),
        json!({"insert": "feed", "element": "itunes:block", "text": "Yes"}),
        json!({"insert": "entry", "element": "enclosure", "attributes": {"url": "/x/a", "length": "1234", "type": "audio/mpeg"}}),
        json!({"insert": "entry", "element": "media:content", "attributes": {"url": "/x/a", "type": "image/png", "medium": "image", "width": "2", "height": "1", "duration": "3"}}),
        json!({"insert": "entry", "element": "media:thumbnail", "attributes": {"url": "/x/a", "width": "2", "height": "1"}}),
        json!({"insert": "entry", "element": "media:description", "text": "media description"}),
        json!({"insert": "entry", "element": "media:credit", "text": "media credit"}),
        json!({"insert": "entry", "element": "itunes:duration", "text": "1:02:03"}),
        json!({"insert": "entry", "element": "itunes:episode", "text": "3"}),
        json!({"insert": "entry", "element": "itunes:season", "text": "3"}),
        json!({"insert": "entry", "element": "itunes:episodeType", "text": "bonus"}),
        json!({"insert": "entry", "element": "podcast:transcript", "attributes": {"url": "/x/a", "type": "application/json", "language": "de", "rel": "captions"}}),
        json!({"insert": "entry", "element": "podcast:chapters", "attributes": {"url": "/x/a", "type": "application/json"}}),
        json!({"insert": "entry", "element": "podcast:season", "text": "3", "attributes": {"name": "One"}}),
        json!({"insert": "entry", "element": "podcast:episode", "text": "3.5", "attributes": {"display": "3b"}}),
        json!({"insert": "entry", "element": "link", "attributes": {"rel": "related", "href": "/x/a", "type": "text/html", "title": "More", "hreflang": "de"}}),
        json!({"insert": "entry", "element": "category", "text": "category"}),
        json!({"insert": "entry", "element": "dc:creator", "text": "creator"}),
        json!({"insert": "entry", "element": "dc:subject", "text": "subject"}),
        json!({"insert": "entry", "element": "dc:rights", "text": "rights"}),
        json!({"insert": "entry", "element": "itunes:author", "text": "itunes author"}),
        json!({"insert": "entry", "element": "itunes:title", "text": "itunes title"}),
        json!({"insert": "entry", "element": "itunes:subtitle", "text": "itunes subtitle"}),
        json!({"insert": "entry", "element": "itunes:summary", "text": "itunes summary"}),
        json!({"insert": "entry", "element": "itunes:image", "attributes": {"href": "/x/a"}}),
        json!({"insert": "entry", "element": "itunes:explicit", "text": "true"}),
        json!({"insert": "entry", "element": "podcast:funding", "text": "podcast funding", "attributes": {"url": "/x/a"}}),
        json!({"insert": "entry", "element": "podcast:person", "text": "podcast person", "attributes": {"role": "guest", "group": "cast", "img": "/x/p.png", "href": "https://a.example/"}}),
        json!({"insert": "entry", "element": "podcast:location", "text": "podcast location", "attributes": {"rel": "subject", "geo": "geo:1,2", "osm": "R1", "country": "DE"}}),
        json!({"insert": "entry", "element": "podcast:license", "text": "podcast license", "attributes": {"url": "https://a.example/"}}),
        json!({"insert": "entry", "element": "podcast:txt", "text": "podcast txt", "attributes": {"purpose": "verify"}}),
        json!({"insert": "entry", "element": "itunes:block", "text": "Yes"}),
    ];
    let made: Vec<Value> = { made.iter() }
        .map(|one| serde_json::from_str(&one.to_string()).unwrap_or_default())
        .collect();
    assert_eq!(made, expected);
}

#[test]
fn what_is_for_feeds_has_its_conditions() {
    let host = Recorder::new();
    let html = || Html::new("<p>a</p>");
    let start = Insert::entry_text_start(html()).only(Format::Atom);
    let end = Insert::entry_text_end(html()).on_kind("post").below("/a/");
    assert_eq!(host.propose(start.clone()), Ok(()));
    assert_eq!(host.propose(end.clone()), Ok(()));
    assert_eq!(host.proposals(), [start.into(), end.into()]);
    let proposals = host.proposals();
    let written: Vec<Value> = { proposals.iter() }
        .map(|one| serde_json::from_str(&one.to_string()).unwrap_or_default())
        .collect();
    assert_eq!(
        written,
        [
            json!({"insert": "entry-text-start", "html": "<p>a</p>", "when": {"format": "atom"}}),
            json!({"insert": "entry-text-end", "html": "<p>a</p>", "when": {"kinds": ["post"], "path": "/a/"}}),
        ]
    );
}

#[test]
fn every_status_has_its_number() {
    let statuses = [
        (Status::FORBIDDEN, 403),
        (Status::NOT_FOUND, 404),
        (Status::GONE, 410),
        (Status::UNAVAILABLE_FOR_LEGAL_REASONS, 451),
        (Status::SERVICE_UNAVAILABLE, 503),
        (Status::new(418), 418),
    ];
    for (status, number) in statuses {
        let written = Proposal::from(status).to_string();
        assert_eq!(written, format!("{{\"status\":{number}}}"));
    }
}

#[test]
fn each_result_is_typed_and_says_why() {
    let refused = [
        (1, Refusal::Malformed, "not written as"),
        (2, Refusal::TooMany, "as many as it may"),
        (3, Refusal::TooLarge, "too large"),
        (4, Refusal::TooLate, "made already"),
        (5, Refusal::Status, "this status"),
        (6, Refusal::Address, "another address"),
        (7, Refusal::Header, "this header"),
        (8, Refusal::Value, "one of its values"),
        (9, Refusal::Place, "at this place"),
        (10, Refusal::Entry, "relation, or element"),
        (11, Refusal::Markup, "HTML"),
        (12, Refusal::Source, "scripts from this address"),
        (13, Refusal::Other(13), "the number 13"),
        (-3, Refusal::Other(-3), "the number -3"),
    ];
    for (number, refusal, text) in refused {
        let host = Numbered::new(number);
        let error = ProposeError::Refused(refusal);
        assert_eq!(host.propose(Status::GONE), Err(error));
        let script = Insert::body_end(Script::new("https://a.example/s.js"));
        assert_eq!(host.add_script(script), Err(error));
        assert_eq!(refusal.number(), number);
        assert!(error.to_string().contains(text), "{error}");
    }
    for (number, error, text) in [
        (-1, ProposeError::OutOfPhase, "nothing can be proposed here"),
        (-2, ProposeError::Denied, "does not grant"),
    ] {
        assert_eq!(Numbered::new(number).propose(Status::GONE), Err(error));
        assert!(error.to_string().contains(text), "{error}");
    }
}

#[test]
fn a_host_of_before_grants_no_proposal() {
    assert_eq!(Older.propose(Status::GONE), Err(ProposeError::Denied));
    let script = Insert::body_end(Script::new("https://a.example/s.js"));
    assert_eq!(Older.add_script(script), Err(ProposeError::Denied));
}

#[test]
fn a_recorder_keeps_what_was_proposed_in_order() {
    let host = Recorder::new();
    let script = Insert::body_end(Script::new("https://a.example/s.js"));
    assert_eq!(host.propose(Status::GONE), Ok(()));
    assert_eq!(host.add_script(script.clone()), Ok(()));
    let made: [Proposal; 2] = [Status::GONE.into(), script.into()];
    assert_eq!(host.proposals(), made);
}

#[test]
fn a_recorder_refuses_as_it_is_told() {
    for error in [
        ProposeError::Refused(Refusal::TooLate),
        ProposeError::Refused(Refusal::Other(40)),
        ProposeError::Denied,
        ProposeError::OutOfPhase,
    ] {
        let host = Recorder::new().refusing_proposals(error);
        assert_eq!(host.propose(Status::GONE), Err(error));
        let script = Insert::body_end(Script::new("https://a.example/s.js"));
        assert_eq!(host.add_script(script), Err(error));
        assert_eq!(host.proposals(), []);
    }
}

#[test]
fn a_theme_reads_the_status_that_its_page_will_have() {
    let read = |json: &str| serde_json::from_str::<Request>(json).map(|request| request.status());
    assert_eq!(read(r#"{"status": 410}"#).ok(), Some(Some(410)));
    assert_eq!(read("{}").ok(), Some(None));
}

/// specs/034-navigation-menus/contracts/sdk.md.
#[test]
fn an_entry_of_a_menu_is_written_as_the_host_reads_it() {
    let boats = MenuItem::new("Boats", "/shop/boats/");
    let more = MenuItem::heading("More").below(MenuItem::new("Mail", "mailto:a@example.com"));
    let shop = MenuItem::new("Shop", "/shop/")
        .below(boats.clone())
        .below(more);
    let cases = [
        (
            Proposal::from(shop.at_start("primary")),
            json!({"menu": "primary", "at": "start", "entry": {
                "label": "Shop", "address": "/shop/", "below": [
                    {"label": "Boats", "address": "/shop/boats/"},
                    {"label": "More", "below": [
                        {"label": "Mail", "address": "mailto:a@example.com"},
                    ]},
                ],
            }}),
        ),
        (
            boats
                .at_end("footer")
                .on_kind("home")
                .on_kind("page")
                .below_path("/shop/")
                .into(),
            json!({
                "menu": "footer",
                "at": "end",
                "entry": {"label": "Boats", "address": "/shop/boats/"},
                "when": {"kinds": ["home", "page"], "path": "/shop/"},
            }),
        ),
    ];
    for (proposal, expected) in cases {
        let read = serde_json::from_str::<Value>(&proposal.to_string()).unwrap();
        assert_eq!(read, expected);
    }
}

/// specs/035-theme-regions-widgets/contracts/sdk.md.
#[test]
fn a_widget_is_written_as_the_host_reads_it() {
    let html = "<ul><li>\"Rope\"</li></ul>";
    let plain = Widget::new("offers", html);
    let whole = plain.clone().title("Offers");
    let whole = whole.on_kind("home").on_kind("page").below("/shop/");
    let cases = [
        (plain, json!({"widget": "offers", "html": html})),
        (
            whole,
            json!({
                "widget": "offers",
                "title": "Offers",
                "html": html,
                "when": {"kinds": ["home", "page"], "path": "/shop/"},
            }),
        ),
    ];
    for (widget, expected) in cases {
        let host = Recorder::new();
        assert_eq!(host.propose(widget.clone()), Ok(()));
        assert_eq!(host.proposals(), [Proposal::from(widget.clone())]);
        let read = serde_json::from_str::<Value>(&Proposal::from(widget).to_string()).unwrap();
        assert_eq!(read, expected);
    }
}
