//! Reading feeds as a feed reader does, for the process tests of specs/031-feeds.

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use testkit::http::Reply;
use testkit::xml::{Xml, read};

use crate::site_repository::{ONE, Site, site_toml};

pub const ATOM: &str = "http://www.w3.org/2005/Atom";
const CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";

/// The address of the sites of these tests.
pub const BASE: &str = "http://localhost:8080";

/// One entry, or the feed itself, as a reader shows it. What is missing is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    pub address: String,
    /// `guid`, or `id`; for the feed itself, only Atom has one.
    pub identity: String,
    pub updated: String,
    /// `description`, `summary`, or `subtitle`.
    pub summary: String,
    pub body: String,
}

/// A feed, and its entries in their order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscribed {
    pub about: Shown,
    pub entries: Vec<Shown>,
}

impl Subscribed {
    /// The titles of the entries.
    pub fn titles(&self) -> Vec<&str> {
        self.entries.iter().map(|one| one.title.as_str()).collect()
    }
}

/// What a reader makes of `reply`, which is a feed in RSS or Atom, as its type says.
pub fn subscribed(reply: &Reply) -> Subscribed {
    assert_eq!(reply.status, 200, "{}", reply.text());
    let kind = reply.header("content-type").unwrap_or_default();
    let xml = read(&reply.text()).unwrap_or_else(|at| panic!("{at:?}: {}", reply.text()));
    let text = |at: usize, space: &str, name: &str| {
        let found = xml.inside(at, space, name).next();
        found
            .and_then(|(_, element)| xml.text(element))
            .unwrap_or_default()
    };
    match kind {
        "application/rss+xml; charset=utf-8" => {
            let (channel, _) = xml.inside(0, "", "channel").next().unwrap();
            let shown = |at| Shown {
                title: text(at, "", "title"),
                address: text(at, "", "link"),
                identity: text(at, "", "guid"),
                updated: text(at, "", "lastBuildDate") + &text(at, "", "pubDate"),
                summary: text(at, "", "description"),
                body: text(at, CONTENT, "encoded"),
            };
            Subscribed {
                about: shown(channel),
                entries: xml
                    .inside(channel, "", "item")
                    .map(|(at, _)| shown(at))
                    .collect(),
            }
        }
        "application/atom+xml; charset=utf-8" => {
            let shown = |at| Shown {
                title: text(at, ATOM, "title"),
                address: alternate(&xml, at),
                identity: text(at, ATOM, "id"),
                updated: text(at, ATOM, "updated"),
                summary: text(at, ATOM, "summary") + &text(at, ATOM, "subtitle"),
                body: text(at, ATOM, "content"),
            };
            Subscribed {
                about: shown(0),
                entries: xml
                    .inside(0, ATOM, "entry")
                    .map(|(at, _)| shown(at))
                    .collect(),
            }
        }
        other => panic!("{other} is no feed"),
    }
}

/// Where the page of the element at `at` is, in Atom.
fn alternate(xml: &Xml, at: usize) -> String {
    let mut links = xml.inside(at, ATOM, "link").map(|(_, link)| link);
    let page = links.find(|link| link.attribute("rel") == Some("alternate"));
    page.and_then(|link| link.attribute("href"))
        .unwrap_or_default()
        .to_owned()
}

/// The feeds that `page` names in its head: the type, the title, and the address of each.
pub fn named(page: &Reply) -> Vec<[String; 3]> {
    let text = page.text();
    let links = text.split("<link rel=\"alternate\" ").skip(1);
    let parts = links.map(|rest| {
        ["type=\"", "title=\"", "href=\""].map(|name| {
            let (_, value) = rest.split_once(name).unwrap();
            value.split_once('"').unwrap().0.to_owned()
        })
    });
    parts.collect()
}

/// A post of `day` December 2025 with `title`, `fields`, a line each, and `body`.
pub fn post(day: u8, title: &str, fields: &str, body: &str) -> String {
    crate::searching::post(day, title, fields, body)
}

/// A site whose `site.toml` has `first` in its first table and ends with `last`, with `files`.
pub fn feeding(first: &str, last: &str, files: &[(&str, &str)]) -> Site {
    let site = Site::new(ONE);
    let toml = site_toml(ONE).replace("[site]\n", &format!("[site]\n{first}")) + last;
    let mut all = vec![("site.toml", toml.as_bytes())];
    all.extend(files.iter().map(|(path, text)| (*path, text.as_bytes())));
    site.commit("main", &all);
    site
}
