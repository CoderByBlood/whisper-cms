//! Contract tests of the elements that plugins add to feeds (specs/031-feeds
//! contracts/host-interface.md, *Elements*).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use domain::feed::{ELEMENTS, Element, FeedFormat, FeedPlace, Writing};
use domain::proposal::{Inserted, Insertion, Place, Proposal, ProposalRefusal};
use domain::theme::PageKind;
use serde_json::{Value as Json, json};

use crate::proposal_insertion::parse;

/// The element `json`, whose fields a proposal has beside its place.
fn at(place: &str, json: &Json) -> Json {
    let mut json = json.clone();
    let fields = json.as_object_mut().unwrap();
    fields.insert("insert".to_owned(), place.into());
    json
}

fn written(element: &Element, format: FeedFormat, declared: bool) -> String {
    let writing = Writing {
        format,
        origin: "https://example.com",
        about: ("News & more", "https://example.com/blog/"),
    };
    element.xml(&writing, |_, _| declared)
}

/// `insertion` in a feed of each format that declares every namespace; nothing for one that it is not for.
fn both(insertion: &Insertion) -> [String; 2] {
    FeedFormat::ALL.map(|format| {
        let Inserted::Element(element) = insertion.inserted() else {
            panic!("{insertion:?}");
        };
        let here = insertion.applies_in_feed(format, None, "/blog/");
        if here {
            written(element, format, true)
        } else {
            String::new()
        }
    })
}

/// An element of the table: its places, whether there is one at most, what a plugin writes, and what each
/// format gets.
type Row = (&'static str, bool, Json, &'static str, &'static str);

fn words(name: &str) -> Json {
    json!({"element": name, "text": "a & b"})
}

fn text(name: &str, text: &str) -> Json {
    json!({"element": name, "text": text})
}

#[expect(clippy::too_many_lines, reason = "the whole table of the contract")]
fn rows() -> Vec<Row> {
    vec![
        (
            "FE",
            false,
            json!({"element": "link", "attributes": {"rel": "payment", "href": "/pay/", "type": "text/html", "title": "\"Pay\"", "hreflang": "de-AT"}}),
            r#"<atom:link rel="payment" href="https://example.com/pay/" type="text/html" title="&quot;Pay&quot;" hreflang="de-AT"/>"#,
            r#"<link rel="payment" href="https://example.com/pay/" type="text/html" title="&quot;Pay&quot;" hreflang="de-AT"/>"#,
        ),
        (
            "FE",
            false,
            words("category"),
            "<category>a &amp; b</category>",
            r#"<category term="a &amp; b"/>"#,
        ),
        (
            "F",
            true,
            words("copyright"),
            "<copyright>a &amp; b</copyright>",
            "<rights>a &amp; b</rights>",
        ),
        (
            "F",
            true,
            json!({"element": "image", "attributes": {"url": "/i.png"}}),
            "<image><url>https://example.com/i.png</url><title>News &amp; more</title><link>https://example.com/blog/</link></image>",
            "<logo>https://example.com/i.png</logo>",
        ),
        (
            "E",
            true,
            json!({"element": "enclosure", "attributes": {"type": "audio/mpeg", "length": "0", "url": "https://a.example/1.mp3"}}),
            r#"<enclosure url="https://a.example/1.mp3" length="0" type="audio/mpeg"/>"#,
            r#"<link rel="enclosure" href="https://a.example/1.mp3" length="0" type="audio/mpeg"/>"#,
        ),
        ("F", true, text("ttl", "60"), "<ttl>60</ttl>", ""),
        (
            "FE",
            false,
            words("dc:creator"),
            "<dc:creator>a &amp; b</dc:creator>",
            "<dc:creator>a &amp; b</dc:creator>",
        ),
        (
            "FE",
            false,
            words("dc:subject"),
            "<dc:subject>a &amp; b</dc:subject>",
            "<dc:subject>a &amp; b</dc:subject>",
        ),
        (
            "FE",
            false,
            words("dc:rights"),
            "<dc:rights>a &amp; b</dc:rights>",
            "<dc:rights>a &amp; b</dc:rights>",
        ),
        (
            "F",
            true,
            text("sy:updatePeriod", "weekly"),
            "<sy:updatePeriod>weekly</sy:updatePeriod>",
            "<sy:updatePeriod>weekly</sy:updatePeriod>",
        ),
        (
            "F",
            true,
            text("sy:updateFrequency", "2"),
            "<sy:updateFrequency>2</sy:updateFrequency>",
            "<sy:updateFrequency>2</sy:updateFrequency>",
        ),
        (
            "E",
            false,
            json!({"element": "media:content", "attributes": {"url": "/v.mp4", "type": "video/mp4", "medium": "video", "width": "640", "height": "480", "duration": "0"}}),
            r#"<media:content url="https://example.com/v.mp4" type="video/mp4" medium="video" width="640" height="480" duration="0"/>"#,
            r#"<media:content url="https://example.com/v.mp4" type="video/mp4" medium="video" width="640" height="480" duration="0"/>"#,
        ),
        (
            "E",
            false,
            json!({"element": "media:thumbnail", "attributes": {"url": "/i.png", "width": "1", "height": "1"}}),
            r#"<media:thumbnail url="https://example.com/i.png" width="1" height="1"/>"#,
            r#"<media:thumbnail url="https://example.com/i.png" width="1" height="1"/>"#,
        ),
        (
            "E",
            true,
            words("media:description"),
            "<media:description>a &amp; b</media:description>",
            "<media:description>a &amp; b</media:description>",
        ),
        (
            "E",
            true,
            words("media:credit"),
            "<media:credit>a &amp; b</media:credit>",
            "<media:credit>a &amp; b</media:credit>",
        ),
        (
            "FE",
            true,
            words("itunes:author"),
            "<itunes:author>a &amp; b</itunes:author>",
            "",
        ),
        (
            "FE",
            true,
            words("itunes:title"),
            "<itunes:title>a &amp; b</itunes:title>",
            "",
        ),
        (
            "FE",
            true,
            words("itunes:subtitle"),
            "<itunes:subtitle>a &amp; b</itunes:subtitle>",
            "",
        ),
        (
            "FE",
            true,
            words("itunes:summary"),
            "<itunes:summary>a &amp; b</itunes:summary>",
            "",
        ),
        (
            "FE",
            true,
            json!({"element": "itunes:image", "attributes": {"href": "/i.png"}}),
            r#"<itunes:image href="https://example.com/i.png"/>"#,
            "",
        ),
        (
            "F",
            false,
            json!({"element": "itunes:category", "attributes": {"text": "Leisure"}, "children": [{"element": "itunes:category", "attributes": {"text": "Crafts"}}]}),
            r#"<itunes:category text="Leisure"><itunes:category text="Crafts"/></itunes:category>"#,
            "",
        ),
        (
            "FE",
            true,
            text("itunes:explicit", "false"),
            "<itunes:explicit>false</itunes:explicit>",
            "",
        ),
        (
            "F",
            true,
            text("itunes:type", "serial"),
            "<itunes:type>serial</itunes:type>",
            "",
        ),
        (
            "F",
            true,
            text("itunes:new-feed-url", "/new/feed/"),
            "<itunes:new-feed-url>https://example.com/new/feed/</itunes:new-feed-url>",
            "",
        ),
        (
            "FE",
            true,
            text("itunes:block", "Yes"),
            "<itunes:block>Yes</itunes:block>",
            "",
        ),
        (
            "F",
            true,
            text("itunes:complete", "Yes"),
            "<itunes:complete>Yes</itunes:complete>",
            "",
        ),
        (
            "E",
            true,
            text("itunes:duration", "1:02:03"),
            "<itunes:duration>1:02:03</itunes:duration>",
            "",
        ),
        (
            "E",
            true,
            text("itunes:episode", "1"),
            "<itunes:episode>1</itunes:episode>",
            "",
        ),
        (
            "E",
            true,
            text("itunes:season", "1"),
            "<itunes:season>1</itunes:season>",
            "",
        ),
        (
            "E",
            true,
            text("itunes:episodeType", "bonus"),
            "<itunes:episodeType>bonus</itunes:episodeType>",
            "",
        ),
        (
            "F",
            true,
            text("podcast:guid", "917393e3-1b1e-5cef-ace4-edaa54e1f810"),
            "<podcast:guid>917393e3-1b1e-5cef-ace4-edaa54e1f810</podcast:guid>",
            "",
        ),
        (
            "F",
            true,
            text("podcast:locked", "no"),
            "<podcast:locked>no</podcast:locked>",
            "",
        ),
        (
            "F",
            true,
            text("podcast:medium", "course"),
            "<podcast:medium>course</podcast:medium>",
            "",
        ),
        (
            "FE",
            false,
            json!({"element": "podcast:funding", "text": "Help", "attributes": {"url": "/help/"}}),
            r#"<podcast:funding url="https://example.com/help/">Help</podcast:funding>"#,
            "",
        ),
        (
            "FE",
            false,
            json!({"element": "podcast:person", "text": "Ada", "attributes": {"role": "host", "group": "cast", "img": "/a.png", "href": "/ada/"}}),
            r#"<podcast:person role="host" group="cast" img="https://example.com/a.png" href="https://example.com/ada/">Ada</podcast:person>"#,
            "",
        ),
        (
            "FE",
            false,
            json!({"element": "podcast:location", "text": "Graz", "attributes": {"rel": "subject", "geo": "geo:47,15", "osm": "R1", "country": "AT"}}),
            r#"<podcast:location rel="subject" geo="geo:47,15" osm="R1" country="AT">Graz</podcast:location>"#,
            "",
        ),
        (
            "FE",
            true,
            json!({"element": "podcast:license", "text": "cc-by-4.0", "attributes": {"url": "/license/"}}),
            r#"<podcast:license url="https://example.com/license/">cc-by-4.0</podcast:license>"#,
            "",
        ),
        (
            "FE",
            false,
            json!({"element": "podcast:txt", "text": "abc", "attributes": {"purpose": "verify"}}),
            r#"<podcast:txt purpose="verify">abc</podcast:txt>"#,
            "",
        ),
        (
            "E",
            false,
            json!({"element": "podcast:transcript", "attributes": {"url": "/1.vtt", "type": "text/vtt", "language": "en", "rel": "captions"}}),
            r#"<podcast:transcript url="https://example.com/1.vtt" type="text/vtt" language="en" rel="captions"/>"#,
            "",
        ),
        (
            "E",
            true,
            json!({"element": "podcast:chapters", "attributes": {"url": "/1.json", "type": "application/json+chapters"}}),
            r#"<podcast:chapters url="https://example.com/1.json" type="application/json+chapters"/>"#,
            "",
        ),
        (
            "E",
            true,
            json!({"element": "podcast:season", "text": "0", "attributes": {"name": "Pilot"}}),
            r#"<podcast:season name="Pilot">0</podcast:season>"#,
            "",
        ),
        (
            "E",
            true,
            json!({"element": "podcast:episode", "text": "1.5", "attributes": {"display": "One and a half"}}),
            r#"<podcast:episode display="One and a half">1.5</podcast:episode>"#,
            "",
        ),
    ]
}

#[test]
fn every_element_has_its_places_and_what_each_format_gets() {
    let rows = rows();
    let mut names: Vec<_> = ELEMENTS.iter().map(|rule| rule.name).collect();
    names.dedup();
    let listed: Vec<_> = rows
        .iter()
        .map(|(_, _, json, ..)| json["element"].as_str().unwrap())
        .collect();
    assert_eq!(names, listed);
    for (places, once, json, rss, atom) in &rows {
        for (place, letter) in [("feed", 'F'), ("entry", 'E')] {
            let read = parse(&at(place, json));
            if !places.contains(letter) {
                assert_eq!(read, Err(ProposalRefusal::Place), "{json}");
                continue;
            }
            let read = read.unwrap_or_else(|refusal| panic!("{json}: {refusal}"));
            assert_eq!(both(&read), [*rss, *atom]);
            let Inserted::Element(element) = read.inserted() else {
                panic!("{json}");
            };
            assert_eq!(element.rule().once, *once, "{json}");
            // The same is read again from what a report has.
            let again = Proposal::Insertion(read.clone()).to_json();
            assert_eq!(again, at(place, json));
        }
        for text in ["entry-text-start", "entry-text-end", "head-end", "body-end"] {
            assert_eq!(
                parse(&at(text, json)),
                Err(ProposalRefusal::Place),
                "{json}"
            );
        }
    }
}

#[test]
fn an_element_without_what_it_needs_is_refused() {
    for (places, _, json, ..) in rows() {
        let place = if places.starts_with('F') {
            "feed"
        } else {
            "entry"
        };
        let name = json["element"].as_str().unwrap().to_owned();
        let rules = ELEMENTS.iter().find(|rule| rule.name == name).unwrap();
        let wrong = Err(ProposalRefusal::Value);
        let mut other = json.clone();
        other["attributes"]["xmlns"] = "a".into();
        assert_eq!(parse(&at(place, &other)), wrong, "{other}");
        // With a text where there is none, and without one where there is.
        let mut other = json.clone();
        if rules.text.is_some() {
            other.as_object_mut().unwrap().remove("text");
        } else {
            other["text"] = "a".into();
        }
        assert_eq!(parse(&at(place, &other)), wrong, "{other}");
        for attribute in rules.attributes {
            let mut other = json.clone();
            let attributes = other["attributes"].as_object_mut().unwrap();
            attributes.remove(attribute.name).unwrap();
            assert_eq!(
                parse(&at(place, &other)).is_err(),
                attribute.needed,
                "{other}"
            );
        }
        let mut other = json.clone();
        other["children"] = json!([{"element": "category", "text": "a"}]);
        assert_eq!(parse(&at(place, &other)), wrong, "{other}");
    }
    let nested = |children: Json| json!({"insert": "feed", "element": "itunes:category", "attributes": {"text": "a"}, "children": children});
    let one = json!({"element": "itunes:category", "attributes": {"text": "b"}});
    assert!(parse(&nested(json!([]))).is_ok());
    assert_eq!(
        parse(&nested(json!([one, one]))),
        Err(ProposalRefusal::Value)
    );
    let bad = json!({"element": "itunes:category", "attributes": {}});
    assert_eq!(parse(&nested(json!([bad]))), Err(ProposalRefusal::Value));
    assert_eq!(
        parse(&nested(json!([
            {"element": "itunes:category", "attributes": {"text": "b"}, "children": []}
        ]))),
        Err(ProposalRefusal::Malformed)
    );
}

#[test]
fn each_value_is_of_its_sort() {
    let text = |name: &str, text: String| json!({"element": name, "text": text});
    let long = |count| "ä".repeat(count);
    let check = |place: &str, json: Json, good| {
        let read = parse(&at(place, &json));
        assert_eq!(read.map(drop), good, "{json}");
    };
    let value = Err(ProposalRefusal::Value);
    let address = Err(ProposalRefusal::Address);
    for (written, good) in [
        ("line\nand\tmore".to_owned(), Ok(())),
        (long(4_000), Ok(())),
        (long(4_001), value),
        (" \n".to_owned(), value),
        (String::new(), value),
        ("\u{8}".to_owned(), value),
        ("\u{ffff}".to_owned(), value),
        ("\r".to_owned(), value),
    ] {
        check("feed", text("dc:rights", written), good);
    }
    for (written, good) in [
        (long(128), Ok(())),
        (long(129), value),
        ("a\nb".to_owned(), value),
        ("\u{fffe}".to_owned(), value),
        (" ".to_owned(), value),
    ] {
        check("feed", text("podcast:location", written), good);
    }
    for (name, good, bad) in [
        ("ttl", "1", ["0", "+1", "1.5", ""].as_slice()),
        ("itunes:new-feed-url", "https://a.example/feed/", &[]),
        ("itunes:explicit", "true", &["yes", "True"]),
        (
            "podcast:guid",
            "917393E3-1b1e-5cef-ace4-edaa54e1f810",
            &[
                "917393e31b1e5ceface4edaa54e1f810",
                "917393g3-1b1e-5cef-ace4-edaa54e1f810",
            ],
        ),
    ] {
        check("feed", text(name, good.to_owned()), Ok(()));
        for bad in bad {
            check("feed", text(name, (*bad).to_owned()), value);
        }
    }
    for (name, good, bad) in [
        (
            "itunes:duration",
            ["0", "5400", "90:00", "1:00:59"].as_slice(),
            ["1:2", "1:60", "1:00:00:00", ":10", "a", "1:-1"].as_slice(),
        ),
        (
            "podcast:episode",
            &["1", "315.5"],
            &["1.", ".5", "1.2.3", "-1"],
        ),
        ("podcast:season", &["0", "12"], &["1234567890123456789"]),
    ] {
        for good in good {
            check("entry", text(name, (*good).to_owned()), Ok(()));
        }
        for bad in bad {
            check("entry", text(name, (*bad).to_owned()), value);
        }
    }
    for (attribute, written, good) in [
        ("href", "https://a.example/ä", Ok(())),
        ("href", "http://a.example/", address),
        ("href", "//a.example/", address),
        ("href", "a.html", address),
        ("href", "#a", address),
        ("href", "", address),
        ("href", "/a b", address),
        ("href", "javascript:alert(1)", address),
        ("href", "data:text/html,a", address),
        ("type", "text", value),
        ("type", "text/", value),
        ("type", "text/a b", value),
        ("hreflang", "de_AT", value),
        ("hreflang", "abcdefghi", value),
        ("hreflang", "", value),
        ("rel", "stylesheet", value),
        ("rel", "self", value),
        ("title", "a\nb", value),
    ] {
        let mut json = json!({"element": "link", "attributes": {"rel": "via", "href": "/"}});
        json["attributes"][attribute] = written.into();
        check("feed", json, good);
    }
    let hub =
        json!({"element": "link", "attributes": {"rel": "hub", "href": "https://a.example/"}});
    check("feed", hub.clone(), Ok(()));
    check("entry", hub, value);
}

#[test]
fn a_prefix_that_is_not_declared_is_declared_by_the_element() {
    let read = |place, json: &Json| match parse(&at(place, json)).unwrap().inserted() {
        Inserted::Element(element) => element.clone(),
        other => panic!("{other:?}"),
    };
    let link = json!({"element": "link", "attributes": {"rel": "hub", "href": "/"}});
    let link = read("feed", &link);
    for (format, start) in [
        (
            FeedFormat::Rss,
            r#"<atom:link xmlns:atom="http://www.w3.org/2005/Atom" rel="hub""#,
        ),
        (
            FeedFormat::Atom,
            r#"<link xmlns="http://www.w3.org/2005/Atom" rel="hub""#,
        ),
    ] {
        let xml = written(&link, format, false);
        assert!(xml.starts_with(start), "{xml}");
    }
    for (name, space) in [
        ("dc:creator", "http://purl.org/dc/elements/1.1/"),
        ("media:credit", "http://search.yahoo.com/mrss/"),
        (
            "itunes:author",
            "http://www.itunes.com/dtds/podcast-1.0.dtd",
        ),
        ("podcast:txt", "https://podcastindex.org/namespace/1.0"),
    ] {
        let prefix = name.split(':').next().unwrap();
        let xml = written(&read("entry", &words(name)), FeedFormat::Rss, false);
        assert!(
            xml.starts_with(&format!("<{name} xmlns:{prefix}=\"{space}\">")),
            "{xml}"
        );
    }
    let period = read("feed", &text("sy:updatePeriod", "daily"));
    let xml = written(&period, FeedFormat::Atom, false);
    assert!(xml.contains(r#"xmlns:sy="http://purl.org/rss/1.0/modules/syndication/""#));
    // What is inside needs no declaration of its own.
    let category = json!({"element": "itunes:category", "attributes": {"text": "a"}, "children": [{"element": "itunes:category", "attributes": {"text": "b"}}]});
    let xml = written(&read("feed", &category), FeedFormat::Rss, false);
    assert_eq!(xml.matches("xmlns").count(), 1, "{xml}");
    // An element of RSS is in no namespace, which it says where the feed has one.
    let category = read("feed", &words("category"));
    let xml = written(&category, FeedFormat::Rss, false);
    assert_eq!(xml, "<category xmlns=\"\">a &amp; b</category>");
}

#[test]
fn what_an_element_is_says_what_is_there_already() {
    let is = |json: &Json, format| match parse(&at("entry", json)).unwrap().inserted() {
        Inserted::Element(element) => {
            let (space, name, rel) = element.is(format);
            (space, name, rel.map(str::to_owned))
        }
        other => panic!("{other:?}"),
    };
    let atom = "http://www.w3.org/2005/Atom";
    let enclosure = json!({"element": "enclosure", "attributes": {"url": "/a", "length": "1", "type": "audio/mpeg"}});
    let related = Some("enclosure".to_owned());
    assert_eq!(is(&enclosure, FeedFormat::Rss), ("", "enclosure", None));
    assert_eq!(is(&enclosure, FeedFormat::Atom), (atom, "link", related));
    let link = json!({"element": "link", "attributes": {"href": "/", "rel": "via"}});
    let via = Some("via".to_owned());
    assert_eq!(is(&link, FeedFormat::Rss), (atom, "link", via));
}

#[test]
fn insertions_of_feeds_have_their_conditions() {
    let element = json!({"insert": "entry", "element": "category", "text": "a"});
    let with = |when: Json| {
        let mut json = element.clone();
        json["when"] = when;
        parse(&json)
    };
    let applies = |one: &Insertion, format, kind: &str| {
        one.applies_in_feed(format, PageKind::parse(kind).as_ref(), "/blog/a/")
    };
    let all = parse(&element).unwrap();
    assert_eq!(all.place(), Place::Feed(FeedPlace::Entry));
    assert!(applies(&all, FeedFormat::Rss, "post") && applies(&all, FeedFormat::Atom, "home"));
    assert!(all.applies_in_feed(FeedFormat::Rss, None, "/x/"));
    assert!(!all.applies(Some(&PageKind::Post), "/blog/a/"));
    let atom = with(json!({"format": "atom"})).unwrap();
    assert!(applies(&atom, FeedFormat::Atom, "post") && !applies(&atom, FeedFormat::Rss, "post"));
    let recipes = with(json!({"kinds": ["item:recipes"], "path": "/blog/a/"})).unwrap();
    assert!(applies(&recipes, FeedFormat::Rss, "item:recipes"));
    assert!(!applies(&recipes, FeedFormat::Rss, "post"));
    assert!(!recipes.applies_in_feed(FeedFormat::Rss, None, "/blog/a/"));
    assert!(!recipes.applies_in_feed(
        FeedFormat::Rss,
        PageKind::parse("item:recipes").as_ref(),
        "/blog/b/"
    ));
    assert_eq!(with(json!({"format": "json"})), Err(ProposalRefusal::Value));
    assert_eq!(with(json!({"format": 1})), Err(ProposalRefusal::Malformed));
    let page = json!({"insert": "body-end", "html": "a", "when": {"format": "rss"}});
    assert_eq!(parse(&page), Err(ProposalRefusal::Malformed));
    let page = json!({"insert": "body-end", "html": "a"});
    let page = parse(&page).unwrap();
    assert!(!page.applies_in_feed(FeedFormat::Rss, None, "/"));
}

#[test]
fn texts_take_html_and_nothing_takes_what_is_not_for_it() {
    for place in ["entry-text-start", "entry-text-end"] {
        let html = json!({"insert": place, "html": "<p>a</p>", "when": {"format": "rss"}});
        let read = parse(&html).unwrap();
        // What cleans the HTML of these tests marks it.
        let clean = "<p>a</p><!---->";
        assert_eq!((read.html(), read.place().as_str()), (clean, place));
        assert!(read.applies_in_feed(FeedFormat::Rss, None, "/"));
        let again = Proposal::Insertion(read).to_json();
        assert_eq!(
            (&again["html"], &again["when"]),
            (&clean.into(), &html["when"])
        );
        let bad = json!({"insert": place, "html": "<bad>"});
        assert_eq!(parse(&bad), Err(ProposalRefusal::Markup));
    }
    let meta = json!({"name": "a", "content": "b"});
    let link = json!({"rel": "me", "href": "/"});
    for place in FeedPlace::ALL {
        let name = place.as_str();
        for other in [
            json!({"insert": name, "meta": meta}),
            json!({"insert": name, "link": link}),
        ] {
            assert_eq!(parse(&other), Err(ProposalRefusal::Place), "{other}");
        }
        if !place.is_text() {
            let html = json!({"insert": name, "html": "a"});
            assert_eq!(parse(&html), Err(ProposalRefusal::Place));
        }
    }
}

#[test]
fn what_is_no_element_is_refused() {
    let wrong = ProposalRefusal::Malformed;
    let huge = "&".repeat(4_000);
    for (json, refusal) in [
        (
            json!({"element": "script", "text": "a"}),
            ProposalRefusal::Entry,
        ),
        (
            json!({"element": "guid", "text": "a"}),
            ProposalRefusal::Entry,
        ),
        (json!({"element": 1}), wrong),
        (json!({"element": "category", "text": 1}), wrong),
        (
            json!({"element": "category", "text": "a", "attributes": []}),
            wrong,
        ),
        (
            json!({"element": "category", "text": "a", "children": {}}),
            wrong,
        ),
        (
            json!({"element": "category", "text": "a", "children": [1]}),
            wrong,
        ),
        (
            json!({"element": "category", "text": "a", "html": "b"}),
            wrong,
        ),
        (
            json!({"element": "category", "text": "a", "children": [{"text": "a"}]}),
            wrong,
        ),
        (
            json!({"element": "dc:rights", "text": huge}),
            ProposalRefusal::TooLarge,
        ),
    ] {
        assert_eq!(parse(&at("feed", &json)), Err(refusal), "{json}");
    }
    let nowhere = json!({"insert": "nowhere", "element": "category", "text": "a"});
    assert!(parse(&nowhere).is_err());
}
