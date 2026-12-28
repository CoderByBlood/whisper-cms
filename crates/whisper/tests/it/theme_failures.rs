//! Process tests of themes that do harm, and of what visitors get meanwhile
//! (specs/025-theme-runtime US2, FR-018 to FR-022, SC-003).

use std::thread;

use domain::extension::{Capability, Need};
use testkit::http::get;
use testkit::packages::{Package, modules};

use crate::events::{by_whom, listener, serving};
use crate::extension_load::told;
use crate::extensions::acme;
use crate::serving::Serving;
use crate::themes::{ADDRESSES, THEME, answering, handling, logging, only, shown, theme};

/// A handler that never ends.
const ENDLESS: &str = "(loop br 0)";

/// US2 scenario 1.
#[test]
fn a_handler_that_never_ends_is_stopped_and_the_post_is_shown_all_the_same() {
    let theme = only(&handling(ENDLESS));
    let site = shown(Some(THEME), &[(THEME, &theme)]);
    let (mut terminal, address) = serving(&site);
    let reply = get(address, "/2025/12/17/first/").unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let text = reply.text();
    assert!(text.contains("<p>The <em>first</em> one</p>"), "{text}");
    let log = terminal.wait_for("a theme failed to answer");
    let log = log
        .split("a theme failed to answer")
        .nth(1)
        .unwrap_or_default()
        .to_owned()
        + &terminal.wait_for("reason=");
    for part in ["theme=acme/plain", "route=fallback", "reason="] {
        assert!(log.contains(part), "{part}: {log}");
    }
}

/// US2 scenario 2: what would call the theme is answered without it, until the wait is over.
#[test]
fn a_theme_in_quarantine_is_not_called_and_everything_is_still_shown() {
    let theme = logging(theme(&["GET fallback"], &handling("unreachable")));
    let theme = theme.signed(&acme()).unwrap();
    let site = shown(Some(THEME), &[(THEME, &theme)]);
    // The first start tries sample pages, which is told but does not count. The next one has seen this commit.
    Serving::start(&site, &[]).stop();
    let (mut terminal, address) = serving(&site);
    for _ in 0..5 {
        assert_eq!(get(address, "/about/").unwrap().status, 200);
    }
    terminal.wait_for_times("a theme failed to answer", 5);
    for (target, status, _, title) in ADDRESSES {
        let reply = get(address, target).unwrap();
        assert_eq!(reply.status, status, "{target}");
        assert!(reply.text().contains(title), "{target}");
    }
    assert_eq!(get(address, "/media/a.txt").unwrap().text(), "some text");
    assert_eq!(get(address, "/_whisper/health").unwrap().status, 200);
    let seen = terminal.wait_for("a theme failed to answer");
    assert_eq!(
        seen.matches("a theme failed to answer").count(),
        5,
        "{seen}"
    );
}

/// US2 scenario 3, and SC-003.
#[test]
fn nothing_of_an_answer_that_is_not_allowed_reaches_a_visitor() {
    let bad = [
        r#"{"template":"page","headers":[["Set-Cookie","stolen=1"]]}"#,
        r#"{"template":"page","headers":[["Link","</a>\r\nSet-Cookie: stolen=1"]]}"#,
        r#"{"template":"page","status":999,"context":{"route":"stolen"}}"#,
        r#"{"template":"missing","context":{"route":"stolen"}}"#,
        r#"{"redirect":"//stolen.example/"}"#,
    ];
    let routes = [
        "GET fallback",
        "GET post",
        "GET page",
        "GET home",
        "GET item:recipes",
    ];
    let theme = theme(&routes, &modules::answering(&[], &bad));
    let theme = theme.signed(&acme()).unwrap();
    let site = shown(Some(THEME), &[(THEME, &theme)]);
    let server = Serving::start(&site, &[]);
    let built_in_site = shown(None, &[]);
    let built_in = Serving::start(&built_in_site, &[]);
    for address in [
        "/tag/release/",
        "/2025/12/17/first/",
        "/about/",
        "/",
        "/recipes/soup/",
    ] {
        let (reply, right) = (server.get(address), built_in.get(address));
        assert_eq!((reply.status, &reply.body), (200, &right.body), "{address}");
        let names = |reply: &testkit::http::Reply| -> Vec<String> {
            reply.headers.iter().map(|(name, _)| name.clone()).collect()
        };
        assert_eq!(names(&reply), names(&right), "{address}");
    }
}

/// US2 scenario 4: a draft, by its address, and what does not exist are told of alike.
#[test]
fn a_theme_cannot_tell_a_draft_from_nothing() {
    let lookups = [
        r#"{"item":"/draft/"}"#,
        r#"{"item":"/nothing/"}"#,
        r#"{"item":"/about/"}"#,
    ];
    let answer = r#"{"template":"three","context":{"a":{"$value":"lookup.1"},"b":{"$value":"lookup.2"},"c":{"$value":"lookup.3"}}}"#;
    let theme = theme(&["GET fallback"], &modules::answering(&lookups, &[answer]))
        .requesting(Capability::ReadContent, Need::Required)
        .with(
            "templates/three.html",
            b"<p>{{ a is defined }} {{ b is defined }} {{ c.title }}</p>\n",
        );
    let theme = theme.signed(&acme()).unwrap();
    let site = shown(Some(THEME), &[(THEME, &theme)]);
    let server = Serving::start(&site, &[]);
    let text = server.get("/").text();
    assert_eq!(text.trim_end(), "<p>False False About &lt;us&gt;</p>");
}

/// US2 scenario 5, and FR-022.
#[test]
fn a_theme_that_may_not_or_wants_something_else_is_not_loaded() {
    let importing = modules::text(
        "(module (import \"wasi_snapshot_preview1\" \"fd_write\" (func (param i32) (result i32)))
            (memory (export \"memory\") 1)
            (func (export \"whispercms_route\") (param i32 i32)))",
    );
    let reading = modules::answering(&[r#"{"item":"/about/"}"#], &[]);
    let reading =
        theme(&["GET fallback"], &reading).requesting(Capability::ReadContent, Need::Required);
    let reading = reading.signed(&acme()).unwrap();
    for (theme, code, granted) in [
        (only(&importing), "unknown-import", true),
        (reading, "read-content", false),
    ] {
        let site = shown(Some(THEME), &[(THEME, &theme)]);
        if !granted {
            let policy = "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/other\"]\ncapabilities = [\"log\"]\n";
            site.commit("main", &[("policy/grants.toml", policy.as_bytes())]);
        }
        let (output, errors) = told(&site);
        assert!(errors.contains(code), "{errors}");
        assert!(
            errors.contains("warning: the theme acme/plain is not loaded"),
            "{errors}"
        );
        let line = "\ntheme       acme/plain, not loaded; the built-in pages are shown\n";
        assert!(output.contains(line), "{output}");
    }
}

/// FR-021: the theme and the plugins have places of their own.
#[test]
fn a_theme_that_takes_all_its_places_leaves_plugins_theirs_and_the_reverse() {
    let endless = only(&handling(ENDLESS));
    let hearing = listener("acme/all", &["response.sent"]);
    let packages = [(THEME, &endless), ("acme/all", &hearing)];
    let site = shown(Some(THEME), &packages);
    let (mut terminal, address) = serving(&site);
    thread::scope(|scope| {
        for _ in 0..32 {
            scope.spawn(|| assert_eq!(get(address, "/about/").unwrap().status, 200));
        }
        for _ in 0..20 {
            assert_eq!(get(address, "/media/a.txt").unwrap().status, 200);
        }
    });
    let shown_there = terminal.wait_for_times(r#"\"bytes\":9,"#, 20);
    assert!(by_whom(&shown_there).len() >= 20, "{shown_there}");

    let spinning = Package::plugin("acme/spin", "1.0.0")
        .subscribing(&["request.received"])
        .requesting(Capability::ObserveRequests, Need::Required)
        .with(
            "module.wasm",
            &modules::text(
                "(module (memory (export \"memory\") 1)
                    (func (export \"whispercms_event\") (param i32 i32) (loop br 0)))",
            ),
        );
    let spinning = spinning.signed(&acme()).unwrap();
    let good = answering();
    let site = shown(Some(THEME), &[(THEME, &good), ("acme/spin", &spinning)]);
    let server = Serving::start(&site, &[]);
    thread::scope(|scope| {
        for _ in 0..32 {
            scope.spawn(|| {
                let reply = server.get("/about/");
                assert!(reply.header("etag").is_some(), "{}", reply.text());
            });
        }
    });
}
