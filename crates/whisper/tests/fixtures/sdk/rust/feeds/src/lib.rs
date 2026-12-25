//! Adds to feeds whatever a plugin can, and logs which feed each event is about. At `/every/<n>/` it proposes the
//! sixteen elements after `n` times sixteen, of all that there are. The AssemblyScript fixture of the same name
//! does the same (specs/031-feeds US9).

use whispercms::feed::Format;
use whispercms::{
    Anywhere, Element, Header, Host, Html, InEntry, InFeed, Insert, RequestReceived,
    ResponseAnswering, ResponseSent,
};

/// The most proposals of one handler.
const MOST: usize = 16;

fn of_feeds() -> Vec<Element<InFeed>> {
    vec![
        Element::hub("https://hub.example/"),
        Element::copyright("copyright"),
        Element::image("/x/a"),
        Element::ttl(60),
        Element::update_period("daily"),
        Element::update_frequency(2),
        Element::itunes_category("itunes category"),
        Element::itunes_type("serial"),
        Element::itunes_new_feed_url("https://example.com/new/"),
        Element::podcast_guid("917393e3-1b1e-5cef-ace4-edaa54e1f810"),
        Element::podcast_medium("podcast"),
        Element::itunes_subcategory("Leisure", "Hobbies"),
        Element::itunes_complete(),
        Element::podcast_locked(true),
        Element::podcast_locked(false),
    ]
}

fn of_entries() -> Vec<Element<InEntry>> {
    vec![
        Element::enclosure("/x/a", 1_234, "audio/mpeg"),
        Element::media_content("/x/a")
            .attribute("type", "image/png")
            .attribute("medium", "image")
            .attribute("width", "2")
            .attribute("height", "1")
            .attribute("duration", "3"),
        Element::media_thumbnail("/x/a")
            .attribute("width", "2")
            .attribute("height", "1"),
        Element::media_description("media description"),
        Element::media_credit("media credit"),
        Element::itunes_duration("1:02:03"),
        Element::itunes_episode(3),
        Element::itunes_season(3),
        Element::itunes_episode_type("bonus"),
        Element::podcast_transcript("/x/a", "application/json")
            .attribute("language", "de")
            .attribute("rel", "captions"),
        Element::podcast_chapters("/x/a", "application/json"),
        Element::podcast_season(3).attribute("name", "One"),
        Element::podcast_episode("3.5").attribute("display", "3b"),
    ]
}

fn of_both() -> Vec<Element<Anywhere>> {
    vec![
        Element::link("related", "/x/a")
            .attribute("type", "text/html")
            .attribute("title", "More")
            .attribute("hreflang", "de"),
        Element::category("category"),
        Element::creator("creator"),
        Element::subject("subject"),
        Element::rights("rights"),
        Element::itunes_author("itunes author"),
        Element::itunes_title("itunes title"),
        Element::itunes_subtitle("itunes subtitle"),
        Element::itunes_summary("itunes summary"),
        Element::itunes_image("/x/a"),
        Element::itunes_explicit(true),
        Element::podcast_funding("podcast funding", "/x/a"),
        Element::podcast_person("podcast person")
            .attribute("role", "guest")
            .attribute("group", "cast")
            .attribute("img", "/x/p.png")
            .attribute("href", "https://a.example/"),
        Element::podcast_location("podcast location")
            .attribute("rel", "subject")
            .attribute("geo", "geo:1,2")
            .attribute("osm", "R1")
            .attribute("country", "DE"),
        Element::podcast_license("podcast license").attribute("url", "https://a.example/"),
        Element::podcast_txt("podcast txt").attribute("purpose", "verify"),
        Element::itunes_block(),
    ]
}

/// Proposes the elements of the part `number` of all.
fn every(number: usize, host: &impl Host) {
    let mut at = 0;
    let mut mine = || {
        at += 1;
        (at - 1) / MOST == number
    };
    for one in of_feeds() {
        if mine() {
            let _ = host.propose(Insert::feed(one));
        }
    }
    for one in of_both() {
        if mine() {
            let _ = host.propose(Insert::feed(one));
        }
    }
    for one in of_entries() {
        if mine() {
            let _ = host.propose(Insert::entry(one));
        }
    }
    for one in of_both() {
        if mine() {
            let _ = host.propose(Insert::entry(one));
        }
    }
}

fn tell(host: &impl Host, event: &str, feed: Option<Format>) {
    let _ = host.info(&format!("{event}={}", feed.map_or("null", Format::as_str)));
}

fn on_request(request: &RequestReceived, host: &impl Host) {
    tell(host, "request", request.feed);
    if let Some(number) = request.path.strip_prefix("/every/") {
        every(number.trim_end_matches('/').parse().unwrap_or(MOST), host);
        return;
    }
    if request.feed.is_none() {
        return;
    }
    let thanks = Html::new("<p>Thank you, <a href=\"/about/\">all</a></p>");
    let added = [
        host.propose(Insert::feed(Element::category("everything"))),
        host.propose(Insert::feed(Element::ttl(60)).only(Format::Rss)),
        host.propose(Insert::entry(Element::creator("Ada"))),
        host.propose(Insert::entry(Element::category("a post")).on_kind("post")),
        host.propose(Insert::entry(Element::category("a page")).on_kind("page")),
        host.propose(Insert::entry_text_start(Html::new("<p>Hello</p>")).only(Format::Atom)),
        host.propose(Insert::entry_text_end(thanks)),
        host.propose(Header::new("x-robots-tag", "noindex")),
    ];
    if added.iter().any(Result::is_err) {
        let _ = host.error("an addition is refused");
    }
    let address = Element::itunes_image("http://example.com/a.png");
    if let Err(error) = host.propose(Insert::entry(address)) {
        let _ = host.info(&error.to_string());
    }
    if request.query.as_deref() == Some("do=trap") {
        panic!("told to");
    }
}

fn on_answering(answer: &ResponseAnswering, host: &impl Host) {
    tell(host, "answering", answer.feed);
}

fn on_sent(sent: &ResponseSent, host: &impl Host) {
    tell(host, "sent", sent.feed);
}

whispercms::plugin! {
    request_received: on_request,
    response_answering: on_answering,
    response_sent: on_sent,
}
