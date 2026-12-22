//! Process tests of what plugins add to the pages of a theme (specs/026-plugin-response-proposals
//! US1, FR-016).

use testkit::http::ask;

use crate::proposals::{
    ContentResolved, PAGE, RequestReceived, ResponseAnswering, insert, plugin, script, site,
    site_of,
};
use crate::serving::Serving;
use crate::themes::{ADDRESSES, SCRIPTS, shown};

const DESCRIPTION: &str = "<meta name=\"description\" content=\"Boats &amp; rivers\">";
const NOTICE: &str = "<p>Closed on <strong>Monday</strong>.</p>";

fn description() -> String {
    insert(
        "head-end",
        r#""meta":{"name":"description","content":"Boats & rivers"}"#,
    )
}

fn notice(when: &str) -> String {
    let html = format!(r#""html":"{NOTICE}"{when}"#);
    insert("body-end", &html)
}

/// Scenarios 1, 2, and 4: both insertions are once in place, whatever looks like it, and every other
/// byte is as without the plugin.
#[test]
fn a_plugin_adds_to_the_head_and_the_end_of_each_page() {
    let (description, notice) = (description(), notice(""));
    let header = r#"{"header":["x-robots-tag","noindex"]}"#;
    let plugin = plugin(
        "acme/adds",
        &[
            (RequestReceived, &description),
            (ContentResolved, header),
            (ResponseAnswering, &notice),
        ],
    );
    let (with, without) = (site(&[("acme/adds", &plugin)]), site(&[]));
    let servers = [&with, &without].map(|site| Serving::start(site, &[]));
    for (address, status, ..) in ADDRESSES {
        let [added, plain] = servers.each_ref().map(|server| server.get(address));
        assert_eq!((added.status, plain.status), (status, status), "{address}");
        let text = added.text();
        assert!(text.contains(&format!("{DESCRIPTION}</head>\n")), "{text}");
        assert!(
            text.contains(&format!("</textarea>{NOTICE}</body>")),
            "{text}"
        );
        let same = text.replacen(DESCRIPTION, "", 1).replacen(NOTICE, "", 1);
        assert_eq!(same, plain.text(), "{address}");
        // `content.resolved` is only for one item.
        let item = ["/2025/12/17/first/", "/about/", "/recipes/soup/"].contains(&address);
        assert_eq!(added.header("x-robots-tag"), item.then_some("noindex"));
        assert_eq!(plain.header("x-robots-tag"), None);
        assert_ne!(added.header("etag"), plain.header("etag"), "{address}");
        assert!(added.header("etag").is_some());
    }
}

/// FR-017: a visitor's copy is compared with the page as it is sent.
#[test]
fn a_visitor_who_has_the_changed_page_is_not_sent_it_again() {
    let notice = notice("");
    let plugin = plugin("acme/adds", &[(RequestReceived, &notice)]);
    let site = site(&[("acme/adds", &plugin)]);
    let server = Serving::start(&site, &[]);
    let whole = server.get("/about/");
    let tag = whole.header("etag").unwrap().to_owned();
    let has = format!("If-None-Match: {tag}");
    let again = ask(server.address, "GET", "/about/", &[&has]).unwrap();
    assert_eq!((again.status, again.body.len()), (304, 0));
    let head = ask(server.address, "HEAD", "/about/", &[]).unwrap();
    assert_eq!((head.status, head.body.len()), (200, 0));
    for name in ["etag", "content-length", "cache-control"] {
        assert_eq!(head.header(name), whole.header(name), "{name}");
    }
}

/// Scenario 3.
#[test]
fn an_insertion_with_a_condition_is_only_on_the_pages_it_is_for() {
    let posts = notice(r#","when":{"kinds":["post"]}"#);
    let below = insert(
        "body-start",
        r#""html":"<p>Below</p>","when":{"path":"/category/"}"#,
    );
    let plugin = plugin(
        "acme/adds",
        &[(RequestReceived, &posts), (ResponseAnswering, &below)],
    );
    let site = site(&[("acme/adds", &plugin)]);
    let server = Serving::start(&site, &[]);
    for (address, ..) in ADDRESSES {
        let text = server.get(address).text();
        let post = address.ends_with("/first/");
        assert_eq!(text.contains(NOTICE), post, "{address}");
        let category = address.starts_with("/category/");
        assert_eq!(text.contains("<p>Below</p>"), category, "{address}");
    }
}

/// Scenario 5, and a script from a granted address.
#[test]
fn two_plugins_at_one_place_are_in_the_order_of_their_names() {
    let (first, second) = (notice(""), insert("body-end", r#""html":"<p>Two</p>""#));
    let script = script();
    let a = plugin("acme/a", &[(ResponseAnswering, &first)]);
    let b = plugin(
        "acme/b",
        &[(RequestReceived, &second), (RequestReceived, &script)],
    );
    let site = site(&[("acme/b", &b), ("acme/a", &a)]);
    let server = Serving::start(&site, &[]);
    let text = server.get("/about/").text();
    let end = format!("{NOTICE}<p>Two</p><script src=\"{SCRIPTS}s.js\" defer></script></body>");
    assert!(text.contains(&end), "{text}");
}

/// FR-016: what WhisperCMS answers itself is as without the plugin.
#[test]
fn only_pages_of_the_theme_are_changed() {
    let (description, notice, script) = (description(), notice(""), script());
    let all = [
        r#"{"header":["x-robots-tag","noindex"]}"#,
        r#"{"status":410}"#,
        &description,
        &notice,
        &script,
    ];
    let all = all.map(|one| (RequestReceived, one));
    let plugin = plugin("acme/adds", &all);
    let sites = [site(&[("acme/adds", &plugin)]), site(&[])];
    let servers = sites.each_ref().map(|site| Serving::start(site, &[]));
    for target in [
        "/media/a.txt",
        "/old/",
        "/_whisper/health",
        "/assets/css/site.css",
        "/a//b",
    ] {
        let [with, without] = servers.each_ref().map(|server| server.get(target));
        assert_eq!(with.status, without.status, "{target}");
        assert_eq!(with.body, without.body, "{target}");
        let names = |headers: &[(String, String)]| {
            let headers = headers.iter().filter(|(name, _)| name != "date");
            headers.cloned().collect::<Vec<_>>()
        };
        assert_eq!(names(&with.headers), names(&without.headers), "{target}");
    }
    // Without a theme there are only built-in pages.
    let sites = [shown(None, &[("acme/adds", &plugin)]), shown(None, &[])];
    let servers = sites.each_ref().map(|site| Serving::start(site, &[]));
    for (address, status, ..) in ADDRESSES {
        let [with, without] = servers.each_ref().map(|server| server.get(address));
        assert_eq!(
            (with.status, &with.body),
            (status, &without.body),
            "{address}"
        );
        assert_eq!(with.header("x-robots-tag"), None, "{address}");
    }
}

/// A page without a head has no place for what belongs there.
#[test]
fn what_has_no_place_on_a_page_is_left_out() {
    let (description, notice) = (description(), notice(""));
    let plugin = plugin(
        "acme/adds",
        &[(RequestReceived, &description), (RequestReceived, &notice)],
    );
    assert!(PAGE.contains("<head>"));
    let site = site_of(&crate::themes::answering(), &[("acme/adds", &plugin)]);
    let server = Serving::start(&site, &[]);
    let reply = server.get("/about/");
    let text = reply.text();
    assert_eq!(reply.status, 200);
    assert!(
        !text.contains(DESCRIPTION) && !text.contains(NOTICE),
        "{text}"
    );
}
