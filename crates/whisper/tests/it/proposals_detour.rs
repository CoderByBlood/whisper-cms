//! Process tests of plugins that suggest another answer (specs/026-plugin-response-proposals US4).

use testkit::http::ask;
use testkit::packages::modules;

use crate::proposals::{
    ContentResolved, RequestReceived, insert, page_theme, plugin, site, site_of, themed,
};
use crate::serving::Serving;
use crate::themes::{ADDRESSES, everything, only};

/// What a theme shows for what is not there, told that a plugin proposed its status.
const GONE: &str = r#"{"template":"page","status":404,"headers":[["X-Robots-Tag","none"]],"context":{"found":{"$value":"found"}}}"#;

/// Scenario 1, for each status of the list, and `HEAD`.
#[test]
fn a_status_shows_the_theme_s_page_for_what_is_not_there() {
    let theme = themed(&[&everything("page"), &everything("post"), GONE], "");
    for status in [403, 404, 410, 451, 503] {
        let proposal = format!(r#"{{"status":{status}}}"#);
        let plugin = plugin("acme/gone", &[(ContentResolved, &proposal)]);
        let site = site_of(&theme, &[("acme/gone", &plugin)]);
        let server = Serving::start(&site, &[]);
        for address in ["/2025/12/17/first/", "/about/"] {
            let reply = server.get(address);
            assert_eq!(reply.status, status, "{address}");
            assert_eq!(reply.header("x-robots-tag"), Some("none"));
            let text = reply.text();
            assert!(text.contains("<title>not-found</title>"), "{text}");
            for hidden in ["First", "first", "About", "Who we are"] {
                assert!(!text.contains(hidden), "{hidden}: {text}");
            }
            let head = ask(server.address, "HEAD", address, &[]).unwrap();
            assert_eq!((head.status, head.body.len()), (status, 0));
            assert_eq!(head.header("etag"), reply.header("etag"));
        }
        // Another page is as always.
        assert_eq!(server.get("/category/guides/").status, 200);
    }
}

/// Scenario 2, and contracts/http.md.
#[test]
fn a_redirect_leads_to_another_address_of_the_site() {
    let kept = [
        ("", 302, "no-cache"),
        (r#","permanent":true"#, 301, "max-age=3600"),
    ];
    for (permanent, status, caching) in kept {
        let proposal = format!(r#"{{"redirect":"/about/?from=plugin"{permanent}}}"#);
        let plugin = plugin("acme/moves", &[(RequestReceived, &proposal)]);
        let site = site(&[("acme/moves", &plugin)]);
        let server = Serving::start(&site, &[]);
        for (address, ..) in ADDRESSES {
            let reply = server.get(address);
            if address == "/about/" {
                // Nobody is sent to where they are.
                assert_eq!(reply.status, 200);
                continue;
            }
            assert_eq!(reply.status, status, "{address}");
            assert_eq!(reply.header("location"), Some("/about/?from=plugin"));
            assert_eq!(reply.header("cache-control"), Some(caching), "{address}");
        }
        // The site's own, which nobody changes, is kept as long as one that is as permanent.
        let of_the_site = server.get("/old/");
        assert_eq!(of_the_site.header("location"), Some("/about/"));
        assert_eq!(of_the_site.header("cache-control"), Some("max-age=3600"));
    }
}

/// A redirect needs no page, so it is followed also while the theme fails; a status is not.
#[test]
fn a_theme_that_fails_leaves_the_redirect_and_the_page_of_the_site() {
    let theme = only(&modules::answering(&[], &[""]));
    let status = r#"{"status":410}"#;
    let notice = insert("body-end", r#""html":"<p>Never</p>""#);
    let gone = plugin(
        "acme/gone",
        &[(ContentResolved, status), (ContentResolved, &notice)],
    );
    let server = Serving::start(&site_of(&theme, &[("acme/gone", &gone)]), &[]);
    let reply = server.get("/about/");
    assert_eq!(reply.status, 200);
    let text = reply.text();
    assert!(
        text.contains("Who we are") && !text.contains("Never"),
        "{text}"
    );
    let moves = plugin("acme/moves", &[(ContentResolved, r#"{"redirect":"/"}"#)]);
    let server = Serving::start(&site_of(&theme, &[("acme/moves", &moves)]), &[]);
    // Also in quarantine.
    for _ in 0..7 {
        assert_eq!(server.get("/2025/12/17/first/").status, 302);
        assert_eq!(server.get("/").status, 200);
    }
}

/// The first in the order of the plugins counts, whatever the kinds are, and other proposals are on the
/// page that it leads to.
#[test]
fn the_first_of_several_suggestions_counts() {
    let notice = insert("body-end", r#""html":"<p>Notice</p>""#);
    let first = plugin("acme/a", &[(ContentResolved, r#"{"status":410}"#)]);
    let second = plugin(
        "acme/b",
        &[
            (RequestReceived, r#"{"redirect":"/"}"#),
            (RequestReceived, &notice),
        ],
    );
    let site = site_of(&page_theme(""), &[("acme/a", &first), ("acme/b", &second)]);
    let server = Serving::start(&site, &[]);
    let reply = server.get("/about/");
    assert_eq!(reply.status, 410);
    assert!(
        reply.text().contains("<p>Notice</p></body>"),
        "{}",
        reply.text()
    );
    // Where the first says nothing, the second does.
    assert_eq!(server.get("/category/guides/").status, 302);
}

/// Scenario 3.
#[test]
fn a_redirect_to_another_website_is_refused() {
    let all = [
        "https://evil.example/",
        "//evil.example/",
        "/\\\\evil.example/",
        "/%5cevil/../../\\\\x",
    ];
    let all = all.map(|to| format!(r#"{{"redirect":"{to}"}}"#));
    let all: Vec<_> = all
        .iter()
        .map(|one| (RequestReceived, one.as_str()))
        .collect();
    let plugin = plugin("acme/moves", &all);
    let server = Serving::start(&site(&[("acme/moves", &plugin)]), &[]);
    let reply = server.get("/about/");
    assert_eq!((reply.status, reply.header("location")), (200, None));
}
