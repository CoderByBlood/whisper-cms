//! Process tests of plugins that do harm (specs/026-plugin-response-proposals US2).

use domain::extension::EventName;
use testkit::http::Reply;

use crate::proposals::{
    ContentResolved, RequestReceived, ResponseAnswering, ending, insert, plugin, script, site,
};
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::themes::SCRIPTS;

/// What every page is without a plugin.
fn plain(address: &str) -> Reply {
    Serving::start(&site(&[]), &[]).get(address)
}

/// The answer of `site` to `/about/`, which is the same as without a plugin, and the log once `parts`
/// are in it.
fn unchanged(site: &Site, parts: &[&str]) -> String {
    let server = Serving::start(site, &[]);
    let (reply, plain) = (server.get("/about/"), plain("/about/"));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.text(), plain.text());
    assert_eq!(reply.header("etag"), plain.header("etag"));
    server.log_with(parts)
}

/// Scenario 1: each is refused, the log says why, and the request goes on.
#[test]
fn what_is_not_permitted_is_refused_and_logged() {
    let much = format!(r#""html":"<p>{}</p>""#, "x".repeat(17_000));
    let much = insert("body-end", &much);
    let html = insert("body-end", r#""html":"<p onclick=\"x()\">a</p>""#);
    let inline = insert("body-end", r#""html":"<script>steal()</script>""#);
    let style = insert(
        "head-end",
        r#""link":{"rel":"stylesheet","href":"https://x.example/"}"#,
    );
    let refused = [
        ("no JSON", "malformed"),
        (r#"{"status":200}"#, "status"),
        (r#"{"redirect":"https://evil.example/"}"#, "address"),
        (r#"{"redirect":"//evil.example/"}"#, "address"),
        (r#"{"header":["set-cookie","stolen=1"]}"#, "header"),
        (
            r#"{"header":["x-robots-tag","a\r\nset-cookie: stolen=1"]}"#,
            "value",
        ),
        (
            r#"{"header":["content-security-policy","report-uri https://x.example/"]}"#,
            "value",
        ),
        (r#"{"header":["link","</a>; rel=stylesheet"]}"#, "entry"),
        (&style, "entry"),
        (&html, "markup"),
        (&inline, "markup"),
        (&much, "too-large"),
    ];
    let all: Vec<_> = refused
        .iter()
        .map(|(one, _)| (RequestReceived, *one))
        .collect();
    let plugin = plugin("acme/bad", &all);
    let mut reasons: Vec<_> = refused.iter().map(|(_, reason)| *reason).collect();
    reasons.sort_unstable();
    reasons.dedup();
    let parts = reasons.iter().map(|reason| format!("reason=\"{reason}\""));
    let parts: Vec<_> = parts.collect();
    let parts: Vec<_> = parts.iter().map(String::as_str).collect();
    let log = unchanged(&site(&[("acme/bad", &plugin)]), &parts);
    for reason in reasons {
        let told = log.lines().any(|line| {
            line.contains("extension=acme/bad") && line.contains(&format!("reason=\"{reason}\""))
        });
        assert!(told, "{reason}: {log}");
    }
    assert!(!log.contains("evil") && !log.contains("stolen"), "{log}");
}

/// Scenario 2.
#[test]
fn html_that_is_not_closed_or_closes_what_it_did_not_open_stays_in_its_place() {
    let open = insert("body-start", r#""html":"<div><p>Open<!-- <b>""#);
    let half = insert("body-start", r#""html":"<p>Half</p></\"<!-- >""#);
    let shut = insert(
        "body-end",
        r#""html":"</div></body></html><p>Shut</p></main>""#,
    );
    let plugin = plugin(
        "acme/bad",
        &[
            (RequestReceived, &open),
            (RequestReceived, &half),
            (RequestReceived, &shut),
        ],
    );
    let site = site(&[("acme/bad", &plugin)]);
    let server = Serving::start(&site, &[]);
    let text = server.get("/about/").text();
    let after = text.split_once("<body class=\"</body>\">").unwrap().1;
    let page = plain("/about/").text();
    let body = page.split_once("<body class=\"</body>\">").unwrap().1;
    let body = body.strip_suffix("</body></html>\n").unwrap();
    let (before, end) = after.split_once(body).unwrap();
    // A comment that never ends is refused, and one that ends is left out.
    assert_eq!(before, "<p>Half</p>");
    // It is refused, or whole by itself.
    let ends = ["</body></html>\n", "<p>Shut</p></body></html>\n"];
    assert!(ends.contains(&end), "{end}");
}

/// Scenario 3, and a handler that runs out of time after it proposed.
#[test]
fn what_a_handler_proposed_before_it_failed_does_not_count() {
    let (notice, header) = (
        insert("body-end", r#""html":"<p>Never</p>""#),
        r#"{"header":["x-robots-tag","noindex"]}"#,
    );
    for end in ["unreachable", "(loop br 0)"] {
        let bad = ending(
            "acme/bad",
            &[(ContentResolved, &notice), (ContentResolved, header)],
            end,
        );
        let good = insert("body-end", r#""html":"<p>Good</p>""#);
        let good = plugin("acme/good", &[(ContentResolved, &good)]);
        let site = site(&[("acme/bad", &bad), ("acme/good", &good)]);
        let server = Serving::start(&site, &[]);
        // From the sixth page on it is in quarantine (scenario 5).
        for _ in 0..7 {
            let reply = server.get("/about/");
            let text = reply.text();
            assert_eq!(reply.status, 200, "{end}");
            assert_eq!(reply.header("x-robots-tag"), None, "{end}");
            assert!(text.contains("</textarea><p>Good</p></body>"), "{text}");
        }
        let log = server.log_with(&["an extension is in quarantine"]);
        assert!(
            log.contains("an extension is in quarantine"),
            "{end}: {log}"
        );
    }
}

/// Scenario 4: the use is denied, and told of.
#[test]
fn a_plugin_without_the_right_to_propose_changes_nothing() {
    let notice = insert("body-end", r#""html":"<p>Never</p>""#);
    let script = script();
    let plugin = plugin(
        "acme/bad",
        &[(ResponseAnswering, &notice), (RequestReceived, &script)],
    );
    let site = site(&[("acme/bad", &plugin)]);
    grant(&site, "\"observe-requests\"", "");
    let log = unchanged(&site, &["propose-responses", "add-scripts"]);
    assert!(log.contains("propose-responses"), "{log}");
    assert!(log.contains("add-scripts"), "{log}");
}

/// Replaces the grants of `site`: those of `acme/bad` are `capabilities`, with `more` below them.
fn grant(site: &Site, capabilities: &str, more: &str) {
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/bad\"]\ncapabilities = [{capabilities}]\n{more}"
    );
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
}

/// Scenario 6: a script is refused without a grant for it, however it is written.
#[test]
fn a_script_without_its_own_grant_is_refused_however_it_is_written() {
    let script = script();
    let hidden = [
        r#""html":"<script src=\"https://stats.example/js/s.js\"></script>""#,
        r#""html":"<SCRIPT/SRC=https://stats.example/js/s.js></SCRIPT>""#,
        r#""html":"<svg><script>x()</script></svg>""#,
        r#""html":"<p><img src=x onerror=x()></p>""#,
        r#""html":"<a href=\"java\tscript:x()\">a</a>""#,
        r#""html":"<iframe srcdoc=\"<script>x()</script>\"></iframe>""#,
    ];
    let hidden = hidden.map(|html| insert("body-end", html));
    let mut all = vec![(RequestReceived, script.as_str())];
    all.extend(hidden.iter().map(|html| (RequestReceived, html.as_str())));
    let plugin = plugin("acme/bad", &all);
    let site = site(&[("acme/bad", &plugin)]);
    grant(&site, "\"observe-requests\", \"propose-responses\"", "");
    let server = Serving::start(&site, &[]);
    let text = server.get("/about/").text();
    let page = plain("/about/").text();
    assert_eq!(
        text.matches("<script").count(),
        page.matches("<script").count()
    );
    for part in ["stats.example", "onerror", "script:", "iframe", "x()"] {
        assert!(!text.contains(part), "{part}: {text}");
    }
}

/// Scenario 7.
#[test]
fn a_script_comes_only_from_an_address_that_is_granted() {
    let from = |address: &str| insert("body-end", &format!(r#""script":"{address}""#));
    let addresses = [
        format!("{SCRIPTS}s.js"),
        "https://other.example/js/s.js".to_owned(),
        "http://stats.example/js/s.js".to_owned(),
        format!("{SCRIPTS}../s.js"),
        "https://stats.example/s.js".to_owned(),
        "https://stats.example.evil.example/js/s.js".to_owned(),
    ];
    let scripts = addresses.each_ref().map(|address| from(address));
    let all: Vec<_> = scripts
        .iter()
        .map(|one| (RequestReceived, one.as_str()))
        .collect();
    let plugin = plugin("acme/bad", &all);
    let server = Serving::start(&site(&[("acme/bad", &plugin)]), &[]);
    let text = server.get("/about/").text();
    let good = format!("<script src=\"{SCRIPTS}s.js\" defer></script></body>");
    assert!(text.contains(&good), "{text}");
    assert_eq!(text.matches("<script src").count(), 1, "{text}");
    let reason = "reason=\"source\"";
    assert!(server.log_with(&[reason]).contains(reason));
}

/// No answer is left to change after it was sent, or outside of one.
#[test]
fn proposals_at_any_other_time_are_out_of_phase() {
    let notice = insert("body-end", r#""html":"<p>Never</p>""#);
    let events = [EventName::SystemStarted, EventName::ResponseSent];
    let plugin = plugin("acme/bad", &events.map(|event| (event, notice.as_str())));
    let site = site(&[("acme/bad", &plugin)]);
    let server = Serving::start(&site, &[]);
    for _ in 0..3 {
        assert!(!server.get("/about/").text().contains("Never"));
    }
    let log = server.log_with(&["phase"]);
    assert!(log.contains("phase"), "{log}");
}
