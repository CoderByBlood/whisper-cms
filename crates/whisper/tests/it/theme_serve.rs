//! Process tests of a site that is shown through its theme (specs/025-theme-runtime US1, FR-005,
//! FR-023, SC-006).

use testkit::http::ask;
use testkit::packages::modules;

use crate::events::{CTRL_C, by_whom, listener, serving};
use crate::extension_load::told;
use crate::extensions::acme;
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::themes::{ADDRESSES, ROUTES, THEME, answering, everything, logging, shown, theme};

/// What every page of the theme is sent with.
const POLICY: &str = "base-uri 'none'; object-src 'none'; frame-ancestors 'self'";

#[test]
fn every_kind_of_page_is_shown_through_its_route() {
    let theme = answering();
    let site = shown(Some(THEME), &[(THEME, &theme)]);
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    let told = server.report.get("theme").unwrap();
    assert_eq!(told["state"], "active");
    assert_eq!(told["id"], THEME);
    assert_eq!(told["version"], "1.0.0");
    assert_eq!(told["routes"], serde_json::json!(ROUTES));
    for (address, status, route, title) in ADDRESSES {
        let reply = server.get(address);
        assert_eq!(reply.status, status, "{address}");
        let text = reply.text();
        assert!(text.contains(&format!("<p>{}, ", ROUTES[route])), "{text}");
        assert!(text.contains(title), "{address}: {text}");
        assert_eq!(reply.header("cache-control"), Some("no-cache"));
        assert_eq!(reply.header("content-security-policy"), Some(POLICY));
        assert!(reply.header("etag").is_some(), "{address}");
    }
    // A draft is no different from nothing (US1 scenario 4).
    assert_eq!(server.get("/draft/").body, server.get("/nothing/").body);
}

/// SC-006: these bytes are written here, so that every platform gives the same.
#[test]
fn two_servers_answer_with_the_same_bytes() {
    let theme = answering();
    let post = "<!DOCTYPE html>\n<title>Pulled</title>\n<p>GET post, post</p>\n<h1>First</h1>\n\
                <p>The <em>first</em> one</p>\n";
    let page = "<!DOCTYPE html>\n<title>Pulled</title>\n<p>GET page, page</p>\n\
                <h1>About &lt;us&gt;</h1>\n<p>Who we are</p>\n";
    let home = "<!DOCTYPE html>\n<title>Pulled</title>\n<p>GET home, home</p>\n\
                <a href=\"/2025/12/18/second/\">Second</a>\n";
    let sites = [(); 2].map(|()| shown(Some(THEME), &[(THEME, &theme)]));
    let servers = sites.each_ref().map(|site| Serving::start(site, &[]));
    for (address, right) in [("/2025/12/17/first/", post), ("/about/", page), ("/", home)] {
        let [first, second] = servers.each_ref().map(|server| server.get(address));
        assert_eq!(first.text().trim_end(), right.trim_end(), "{address}");
        assert_eq!(first.body, second.body);
        assert_eq!(first.header("etag"), second.header("etag"));
    }
}

/// US1 scenario 3.
#[test]
fn a_kind_without_a_route_is_answered_by_the_fallback() {
    let routes = ["GET post", "GET fallback"];
    let answers = routes.map(everything);
    let module = modules::answering(&[], &answers.each_ref().map(String::as_str));
    let theme = theme(&routes, &module).signed(&acme()).unwrap();
    let site = shown(Some(THEME), &[(THEME, &theme)]);
    let server = Serving::start(&site, &[]);
    let told = |address: &str| server.get(address).text();
    assert!(told("/2025/12/17/first/").contains("<p>GET post, post</p>"));
    assert!(told("/category/guides/").contains("<p>GET fallback, archive</p>"));
    assert!(told("/nothing/").contains("<p>GET fallback, not-found</p>"));
}

/// FR-023, and US1 scenario 5. The plugin and the theme write what they are asked to the same log.
#[test]
fn a_page_causes_each_event_once_around_the_handler_and_other_answers_call_none() {
    let answer = everything("GET fallback");
    let data = answer.replace('\\', "\\\\").replace('"', "\\22");
    let module = modules::text(&format!(
        "(module
            (import \"whispercms:log\" \"write\" (func $write (param i32 i32 i32) (result i32)))
            (import \"whispercms:theme\" \"answer\" (func $answer (param i32 i32) (result i32)))
            (memory (export \"memory\") 1)
            (data (i32.const 0) \"handler{data}\")
            (func (export \"whispercms_route\") (param i32 i32)
                (drop (call $write (i32.const 1) (i32.const 0) (i32.const 7)))
                (drop (call $answer (i32.const 7) (i32.const {})))))",
        answer.len()
    ));
    let theme = logging(theme(&["GET fallback"], &module));
    let theme = theme.signed(&acme()).unwrap();
    let events = [
        "request.received",
        "content.resolved",
        "response.answering",
        "response.sent",
    ];
    let packages = [
        (THEME, &theme),
        ("acme/all", &listener("acme/all", &events)),
    ];
    let site = shown(Some(THEME), &packages);
    let (mut terminal, address) = serving(&site);
    for (target, status, sent) in [
        ("/about/", 200, 1),
        ("/old/", 301, 1),
        ("/media/a.txt", 200, 2),
    ] {
        assert_eq!(ask(address, "GET", target, &[]).unwrap().status, status);
        // What was sent is heard after the answer, so the next request waits for it.
        terminal.wait_for_times(
            &format!(r#"\"status\":{status},\"feed\":null,\"bytes\""#),
            sent,
        );
    }
    terminal.type_keys(CTRL_C);
    let (_, shown) = terminal.finish();
    // What it said before the server listened was for the sample pages, of which no plugin hears.
    let (before, shown) = shown.split_once("http://127.0.0.1:").unwrap();
    assert!(
        by_whom(before).iter().all(|(id, _)| id == THEME),
        "{before}"
    );
    let said: Vec<_> = by_whom(shown)
        .into_iter()
        .map(|(_, text)| {
            let starts = [
                ("handler", "handler"),
                ("{\"method\"", "received"),
                ("{\"kind\"", "resolved"),
            ];
            let known = starts.iter().find(|(start, _)| text.starts_with(start));
            let sent = text.contains("\"bytes\"");
            known.map_or(if sent { "sent" } else { "answering" }, |(_, name)| *name)
        })
        .collect();
    let page = ["received", "resolved", "handler", "answering", "sent"];
    let other = ["received", "answering", "sent"];
    assert_eq!(said, [&page[..], &other, &other].concat(), "{shown}");
}

#[test]
fn a_visitor_who_has_the_page_and_one_who_only_asks_for_the_head_are_not_sent_it() {
    let theme = answering();
    let site = shown(Some(THEME), &[(THEME, &theme)]);
    let server = Serving::start(&site, &[]);
    let whole = server.get("/about/");
    let tag = whole.header("etag").unwrap().to_owned();
    let has = format!("If-None-Match: {tag}");
    let again = ask(server.address, "GET", "/about/", &[&has]).unwrap();
    assert_eq!((again.status, again.body.len()), (304, 0));
    let head = ask(server.address, "HEAD", "/about/", &[]).unwrap();
    assert_eq!(
        (head.status, head.header("etag")),
        (200, Some(tag.as_str()))
    );
    let post = ask(server.address, "POST", "/about/", &[]).unwrap();
    assert_eq!(post.status, 405);
}

/// contracts/whisper-cli.md, the row of `whisper serve`.
#[test]
fn a_start_says_which_theme_shows_the_site() {
    let theme = answering();
    let (output, errors) = told(&shown(Some(THEME), &[(THEME, &theme)]));
    let line = "\ntheme       acme/plain 1.0.0; routes 11; assets 1\n";
    assert!(output.contains(line), "{output}{errors}");
}

#[test]
fn a_theme_sets_status_and_headers_and_sends_visitors_elsewhere() {
    let answers = [
        r#"{"template":"page","status":203,"headers":[["Content-Language","de"],["Link","</a>; rel=next"]]}"#,
        r#"{"redirect":"/about/?from=post"}"#,
    ];
    let module = modules::answering(&[], &answers);
    let routes = ["GET fallback", "GET post"];
    let theme = theme(&routes, &module).signed(&acme()).unwrap();
    let site = shown(Some(THEME), &[(THEME, &theme)]);
    let server = Serving::start(&site, &[]);
    let page = server.get("/about/");
    assert_eq!(
        (page.status, page.header("content-language")),
        (203, Some("de"))
    );
    let post = server.get("/2025/12/17/first/");
    let to = post.header("location").map(str::to_owned);
    assert_eq!(
        (post.status, to.as_deref()),
        (302, Some("/about/?from=post"))
    );
}
