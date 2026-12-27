//! What a handler answers and asks, in the JSON of the host interface (specs/025-theme-runtime
//! contracts/host-interface.md). That the host reads it, the parity fixtures of `whisper` show.

use std::cell::RefCell;

use whispercms::theme::{Answer, Html, Items, LookupError, Request, Site, Test, route};
use whispercms::{Host, Level, Recorder};

/// `text` as JSON, in which the order of the keys says nothing.
fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_default()
}

thread_local!(static ANSWER: RefCell<Option<Answer>> = const { RefCell::new(None) });
fn handler(_: &Request, _: &Recorder) -> Answer {
    ANSWER.with_borrow(|answer| answer.clone().unwrap_or_else(|| Answer::page("none")))
}

/// The answer `answer` as the host gets it.
fn given(answer: &Answer) -> serde_json::Value {
    ANSWER.set(Some(answer.clone()));
    let site = Recorder::new().with_request(&Request::example("/"));
    assert!(route(&site, 0, 0, &[handler]).is_ok());
    json(&String::from_utf8_lossy(&site.answers().concat()))
}

#[test]
fn a_page_is_what_the_host_reads() {
    let body = Html::example("found.item.body");
    let answer = Answer::page("post")
        .with("title", "Soup")
        .with("count", 3)
        .with("tags", ["a", "b"])
        .with("body", &body)
        .value("related", "lookup.1.items")
        .status(404)
        .header("cache-control", "max-age=300")
        .header("x-robots-tag", "noindex");
    let given = given(&answer);
    assert_eq!(
        given,
        json(concat!(
            r#"{"context":{"body":{"$value":"found.item.body"},"count":3,"#,
            r#""related":{"$value":"lookup.1.items"},"tags":["a","b"],"title":"Soup"},"#,
            r#""headers":[["cache-control","max-age=300"],["x-robots-tag","noindex"]],"#,
            r#""status":404,"template":"post"}"#
        ))
    );
    assert_eq!(json(&format!("{answer:?}")), given);
}

/// The sort of the template says what is answered, so a mistake shows in a native test already.
#[test]
fn a_feed_is_answered_with_a_template_of_xml_and_a_page_with_none() {
    let feed = Answer::feed("feed.xml").value("feed", "found");
    let expected = r#"{"context":{"feed":{"$value":"found"}},"template":"feed.xml"}"#;
    assert_eq!(given(&feed), json(expected));
    for (answer, why) in [
        (Answer::feed("feed"), "does not end in `.xml`"),
        (Answer::page("feed.xml"), "answer with `Answer::feed`"),
    ] {
        ANSWER.set(Some(answer.clone()));
        let site = Recorder::new().with_request(&Request::example("/"));
        assert!(route(&site, 0, 0, &[handler]).is_err());
        assert_eq!(site.answers().len(), 0);
        let (_, line) = site.lines().remove(0);
        assert!(line.contains(why), "{line}");
        assert!(format!("{answer:?}").contains(why));
    }
}

#[test]
fn a_redirect_is_what_the_host_reads() {
    let moved = Answer::redirect("/projects/");
    assert_eq!(given(&moved), json(r#"{"redirect":"/projects/"}"#));
    let expected = r#"{"permanent":true,"redirect":"/projects/"}"#;
    assert_eq!(given(&moved.permanent()), json(expected));
}

#[test]
fn a_value_that_cannot_be_written_is_shown() {
    let unwritable = std::collections::BTreeMap::from([((1, 2), 3)]);
    let answer = format!("{:?}", Answer::page("a").with("b", unwritable));
    assert!(
        answer.starts_with(r#"{"template":"a"} (`b` cannot be written: "#),
        "{answer}"
    );
}

/// A site that keeps what it is asked.
struct Asked(RefCell<Vec<u8>>, i32);

impl Host for Asked {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }
    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }
    fn write_lookup(&self, lookup: &[u8]) -> i32 {
        self.0.replace(lookup.to_vec());
        self.1
    }
    fn read_lookup(&self, _: &mut [u8]) -> i32 {
        -1
    }
}

impl Site for Asked {
    fn read_request(&self, _: &mut [u8]) -> i32 {
        -1
    }
    fn read_found(&self, _: &mut [u8]) -> i32 {
        -1
    }
    fn read_asset(&self, _: &str, into: &mut [u8]) -> i32 {
        into.fill(0xff);
        1
    }
    fn answer(&self, _: &[u8]) -> i32 {
        0
    }
}

/// The question `items` as the host gets it.
fn asked(items: &Items) -> String {
    let site = Asked(RefCell::default(), 4);
    assert_eq!(site.items(items).map(|list| list.total), Ok(0));
    String::from_utf8_lossy(&site.0.take()).into_owned()
}

#[test]
fn a_lookup_is_what_the_host_reads() {
    let posts = || Items::of("post");
    for (items, expected) in [
        (posts(), r#"{"items":"post","bodies":false}"#),
        (
            posts()
                .term("categories", "guides/rust")
                .page(2)
                .per_page(5),
            r#"{"items":"post","term":"categories:guides/rust","page":2,"per_page":5,"bodies":false}"#,
        ),
        (
            posts().author("ana").with_bodies(),
            r#"{"items":"post","author":"ana","bodies":true}"#,
        ),
        (
            posts().date("2026-12"),
            r#"{"items":"post","date":"2026-12","bodies":false}"#,
        ),
        (
            posts()
                .field("price", Test::AtMost, 20)
                .field("price", Test::AtLeast, 1.5)
                .field("kind", Test::Is, "thai")
                .field("with", Test::Contains, true)
                .field("size", Test::Is, 7_i64)
                .ascending("price"),
            concat!(
                r#"{"items":"post","fields":[["price","<=",20],["price",">=",1.5],"#,
                r#"["kind","=","thai"],["with","contains",true],["size","=",7]],"#,
                r#""order":["price","ascending"],"bodies":false}"#
            ),
        ),
        (
            posts().descending("price"),
            r#"{"items":"post","order":["price","descending"],"bodies":false}"#,
        ),
        (
            posts().words("a \"b\"").author("ana"),
            r#"{"items":"post","words":"a \"b\"","author":"ana","bodies":false}"#,
        ),
        (
            Items::all().words("boats").newest(),
            r#"{"words":"boats","order":"date","bodies":false}"#,
        ),
    ] {
        assert_eq!(asked(&items), expected);
    }
    let site = Asked(RefCell::default(), 4);
    assert_eq!(site.item("/about/"), Ok(None));
    let item = site.0.take();
    assert_eq!(item, br#"{"item":"/about/","body":true}"#);
    // An address of an asset that is no text is none.
    assert_eq!(site.asset("a.css"), None);
}

#[test]
fn a_refused_lookup_says_why() {
    for (code, error) in [
        (-1, LookupError::NotHere),
        (-2, LookupError::Denied),
        (-3, LookupError::TooMany),
        (-4, LookupError::NoSearch),
        (-5, LookupError::Busy),
    ] {
        let site = Asked(RefCell::default(), code);
        assert_eq!(site.items(&Items::of("post")), Err(error));
        assert_eq!(site.item("/"), Err(error));
        assert_ne!(error.to_string(), "");
    }
}
