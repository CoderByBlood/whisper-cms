//! Process tests of the one address of each page (specs/038-sitemaps-discovery US4, FR-022, SC-006).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::thread;

use testkit::http::Reply;
use testkit::packages::{Package, modules};
use testkit::random_answers::{below, one};

use crate::extensions::acme;
use crate::proposals::{RequestReceived, insert, plugin, site_of};
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::themes::{everything, shown, theme};

const BASE: &str = "http://localhost:8080";

/// Pages of [`shown`], each with whether it has an address of its own, and what is not there.
const PAGES: [(&str, bool); 8] = [
    ("/", true),
    ("/about/", true),
    ("/2025/12/17/first/", true),
    ("/2025/", true),
    ("/2025/12/", true),
    ("/search/", false),
    ("/nothing/", false),
    ("/page/9/", false),
];

/// What `reply` says that the address of its page is, in its head and in its headers.
fn canonical(reply: &Reply) -> Vec<String> {
    let text = reply.text();
    let links = text.split("<link rel=\"canonical\" href=\"").skip(1);
    let links = links.map(|rest| rest.split_once('"').unwrap().0.to_owned());
    let headers = reply.headers.iter();
    let headers =
        headers.filter(|(name, value)| name == "link" && value.ends_with("rel=canonical"));
    let headers = headers.map(|(_, value)| value.split(['<', '>']).nth(1).unwrap().to_owned());
    links.chain(headers).collect()
}

/// The theme whose template has `head` in its head.
fn with_head(head: &str) -> Package {
    let page = format!(
        "<!DOCTYPE html><html lang=\"en\"><head><title>a</title>{head}</head><body>b</body></html>"
    );
    let theme = theme(
        &["GET fallback"],
        &modules::answering(&[], &[&everything("page")]),
    );
    let theme = theme.with("templates/page.html", page.as_bytes());
    theme.signed(&acme()).unwrap()
}

fn link(address: &str) -> String {
    insert(
        "head-end",
        &format!(r#""link":{{"rel":"canonical","href":"{address}"}}"#),
    )
}

const LINE: &str = "{{ discovery.head }}";

#[test]
fn every_page_says_its_address_once() {
    let line = with_head(LINE);
    let sites = [shown(None, &[]), site_of(&line, &[])];
    for site in sites {
        let server = Serving::start(&site, &[]);
        for (page, has) in PAGES {
            let found = canonical(&server.get(&format!("{page}?q=1&utm=%22x")));
            let expected = has.then(|| format!("{BASE}{page}"));
            assert_eq!(found, expected.into_iter().collect::<Vec<_>>(), "{page}");
        }
        let text = server.get("/about/").text();
        let large = "<meta name=\"robots\" content=\"max-image-preview:large\">";
        assert!(text.contains(large), "{text}");
    }
}

#[test]
fn a_theme_from_before_is_as_it_was() {
    for (head, own) in [
        ("", vec![]),
        ("<link rel=\"canonical\" href=\"/mine/\">", vec!["/mine/"]),
    ] {
        let server = Serving::start(&site_of(&with_head(head), &[]), &[]);
        let reply = server.get("/about/");
        assert_eq!(canonical(&reply), own);
        assert!(!reply.text().contains("robots"));
    }
}

#[test]
fn the_first_accepted_proposal_takes_the_place_of_the_address() {
    let first = plugin(
        "acme/first",
        &[(RequestReceived, &link("https://a.example/1"))],
    );
    let second = plugin(
        "acme/second",
        &[(RequestReceived, &link("https://a.example/2"))],
    );
    let both = [("acme/first", &first), ("acme/second", &second)];
    let own = "<link rel=\"canonical\" href=\"/mine/\">";
    for head in [LINE, own, ""] {
        let server = Serving::start(&site_of(&with_head(head), &both), &["--development"]);
        let reply = server.get("/about/");
        assert_eq!(canonical(&reply), ["https://a.example/1"], "{head}");
        let trace: Vec<_> = { reply.headers.iter() }
            .filter(|(name, value)| name == "x-whisper-proposals" && value.contains("conflict"))
            .collect();
        assert_eq!(trace.len(), 1, "{:?}", reply.headers);
    }
    let refusing = with_head(LINE);
    let manifest = refusing.text("extension.toml") + "\n[accepts]\nhead_end = false\n";
    let refusing = refusing.with("extension.toml", manifest.as_bytes());
    let refusing = refusing.signed(&acme()).unwrap();
    let server = Serving::start(&site_of(&refusing, &both), &[]);
    let expected = format!("{BASE}/about/");
    assert_eq!(canonical(&server.get("/about/")), [expected]);
}

/// A thousand pages with random queries, of random sites with random plugins (SC-006).
#[test]
fn no_page_has_two_addresses_or_one_that_nobody_gave() {
    let theirs = ["https://a.example/1", "https://b.example/2"];
    let sites: Vec<Site> = (0..8_u64)
        .map(|seed| {
            let mut seed = seed + 38;
            let head = one(
                &mut seed,
                &[LINE, "", "<link rel=\"canonical\" href=\"/mine/\">", LINE],
            );
            let proposals = theirs.map(|address| {
                let header = format!(r#"{{"header":["link","<{address}>; rel=canonical"]}}"#);
                let start = link(address).replace("head-end", "head-start");
                one(&mut seed, &[&link(address), &header, &start]).to_owned()
            });
            let ids = ["acme/first", "acme/second"];
            let all = [0, 1].map(|at| plugin(ids[at], &[(RequestReceived, &proposals[at])]));
            let count = below(&mut seed, 3);
            let plugins: Vec<_> = ids.into_iter().zip(&all).take(count).collect();
            site_of(&with_head(head), &plugins)
        })
        .collect();
    thread::scope(|scope| {
        for (number, site) in sites.iter().enumerate() {
            let theirs = &theirs;
            scope.spawn(move || {
                let server = Serving::start(site, &[]);
                let mut seed = number as u64;
                for _ in 0..125 {
                    let page = one(&mut seed, &PAGES.map(|(page, _)| page));
                    let query = one(
                        &mut seed,
                        &["", "?a=https://evil.example/", "?utm=%22%3E", "?q=a"],
                    );
                    let found = canonical(&server.get(&format!("{page}{query}")));
                    let own = [format!("{BASE}{page}"), "/mine/".to_owned()];
                    let good = |one: &String| own.contains(one) || theirs.contains(&one.as_str());
                    assert!(
                        found.len() <= 1 && found.iter().all(good),
                        "{page}{query}: {found:?}"
                    );
                }
            });
        }
    });
}
