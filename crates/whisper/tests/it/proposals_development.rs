//! Process tests of `whisper serve --development` and `--dry-run`
//! (specs/026-plugin-response-proposals US6, SC-006, contracts/http.md, *Development mode*).

use std::io::{BufRead as _, BufReader};

use domain::extension::EventName;
use testkit::http::{Reply, ask};

use crate::process::text;
use crate::proposals::{ContentResolved, RequestReceived, ResponseAnswering, insert, plugin, site};
use crate::serve::follows_the_schema;
use crate::serving::{Serving, whisper};
use crate::site_repository::{Site, assert_status};
use crate::themes::{THEME, configuration};

const HEADERS: [&str; 3] = [
    "x-whisper-route",
    "x-whisper-handlers",
    "x-whisper-proposals",
];

/// Five plugins, each of which leaves its own number in one place of the page, or in a header.
const PROPOSALS: [(EventName, &str, &str); 5] = [
    (RequestReceived, "header", "x-robots-tag"),
    (RequestReceived, "meta", "head-end"),
    (ContentResolved, "html", "body-start"),
    (ResponseAnswering, "html", "body-end"),
    (ResponseAnswering, "header", "content-language"),
];

/// A site with the plugins of [`PROPOSALS`], `acme/p0` to `acme/p4`.
fn five() -> Site {
    let proposals = PROPOSALS.map(|(event, kind, place)| {
        let json = match kind {
            "header" if place == "x-robots-tag" => {
                r#"{"header":["x-robots-tag","noindex"]}"#.into()
            }
            "header" => r#"{"header":["content-language","de"]}"#.into(),
            "meta" => insert(place, r#""meta":{"name":"author","content":"Ada"}"#),
            _ => insert(place, &format!(r#""html":"<p>In {place}</p>""#)),
        };
        (event, json)
    });
    let ids: Vec<_> = (0..5).map(|n| format!("acme/p{n}")).collect();
    let packages: Vec<_> = ids
        .iter()
        .zip(&proposals)
        .map(|(id, (event, json))| plugin(id, &[(*event, json)]))
        .collect();
    let named: Vec<_> = ids.iter().map(String::as_str).zip(&packages).collect();
    site(&named)
}

fn traced(reply: &Reply) -> bool {
    HEADERS.iter().any(|name| reply.header(name).is_some())
}

/// Scenario 1 and SC-006: each addition to a page is named with its plugin.
#[test]
fn every_addition_to_a_page_is_named_with_its_plugin() {
    let server = Serving::start(&five(), &["--development"]);
    assert_eq!(server.report["mode"], "development");
    follows_the_schema(&server.report);
    let reply = server.get("/about/");
    assert_eq!(reply.header("x-whisper-route"), Some("fallback"));
    let handlers = reply.header("x-whisper-handlers").unwrap();
    let proposals: Vec<_> = reply
        .header("x-whisper-proposals")
        .unwrap()
        .split(", ")
        .collect();
    let expected: Vec<_> = (0..)
        .zip(PROPOSALS)
        .map(|(n, (_, kind, place))| format!("acme/p{n} {kind} {place} applied"))
        .collect();
    assert_eq!(proposals, expected);
    for (n, (event, ..)) in (0..).zip(PROPOSALS) {
        let ran = format!("acme/p{n} {} completed ", event.as_str());
        assert!(handlers.contains(&ran), "{handlers}");
    }
    // Every page of the site is so.
    for path in ["/", "/none/", "/category/news/", "/about/?SECRET=1"] {
        let reply = server.get(path);
        let proposals = reply.header("x-whisper-proposals").unwrap();
        assert!(proposals.starts_with("acme/p0 header x-robots-tag applied"));
        assert_eq!(reply.header("x-robots-tag"), Some("noindex"), "{path}");
        let headers = HEADERS.map(|name| reply.header(name).unwrap());
        assert!(!headers.iter().any(|value| value.contains("SECRET")));
    }
}

/// Scenario 2: a dry run tells what a page would have, and the page has nothing of it.
#[test]
fn a_dry_run_leaves_every_page_as_it_is_without_plugins() {
    let plain = Serving::start(&site(&[]), &[]);
    let server = Serving::start(&five(), &["--development", "--dry-run"]);
    assert_eq!(server.report["mode"], "dry-run");
    follows_the_schema(&server.report);
    for path in ["/", "/about/", "/none/"] {
        let (reply, without) = (server.get(path), plain.get(path));
        assert_eq!(reply.status, without.status);
        assert_eq!(reply.text(), without.text());
        let others = |reply: &Reply| {
            let own = |name: &str| name.starts_with("x-whisper-") || name == "date";
            let sent = reply.headers.iter().filter(|(name, _)| !own(name));
            sent.cloned().collect::<Vec<_>>()
        };
        assert_eq!(others(&reply), others(&without), "{path}");
        let proposals = reply.header("x-whisper-proposals").unwrap();
        assert!(
            proposals.contains("acme/p3 html body-end applied"),
            "{proposals}"
        );
    }
}

/// Also an answer 304 and a detour have them; what is not the theme's never does.
#[test]
fn answers_of_the_theme_and_detours_are_traced_and_no_others() {
    let gone = r#"{"redirect":"/about/"}"#;
    let moved = plugin("acme/moved", &[(ContentResolved, gone)]);
    let site = site(&[("acme/moved", &moved)]);
    let server = Serving::start(&site, &["--development"]);
    let page = server.get("/none/");
    assert_eq!(page.header("x-whisper-route"), Some("fallback"));
    for path in ["/_whisper/health", "/assets/none.css"] {
        let reply = server.get(path);
        assert_eq!(traced(&reply), path.starts_with("/assets"), "{path}");
    }
    let post = server.get("/about/");
    // `/about/` cannot lead to itself.
    let refused = post.header("x-whisper-proposals");
    assert_eq!(refused, Some("acme/moved refused:address"));
    let tag = post.header("etag").unwrap();
    let again = ask(
        server.address,
        "GET",
        "/about/",
        &[&format!("If-None-Match: {tag}")],
    )
    .unwrap();
    assert_eq!(again.status, 304);
    assert_eq!(again.header("x-whisper-route"), Some("fallback"));
}

/// Scenario 3.
#[test]
fn without_the_mode_no_answer_tells_of_plugins() {
    let server = Serving::start(&five(), &[]);
    assert_eq!(server.report["mode"], "serving");
    for path in ["/", "/about/", "/none/", "/_whisper/health"] {
        let reply = server.get(path);
        assert!(!traced(&reply), "{path}");
        let headers = format!("{:?}", reply.headers);
        assert!(!headers.contains("acme"), "{headers}");
    }
}

/// Scenario 4.
#[test]
fn it_does_not_start_when_others_could_see_it() {
    let site = site(&[]);
    // Nothing else is wrong with the way it is served.
    let toml = configuration(Some(THEME)).replace("http://", "https://");
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    site.server_settings("behind_proxy = true\n");
    for listen in ["127.0.0.1:0", "0.0.0.0:0"] {
        let args = ["serve", "--listen", listen, "--development"];
        let output = whisper(&site, &args, &[]).output().unwrap();
        assert_status(&output, 78);
        let told = text(&output.stderr);
        assert!(told.contains("in development mode, answers show"), "{told}");
        assert!(told.contains("leave out --development"), "{told}");
        let json = [&args[..], &["--dry-run", "--format", "json"]].concat();
        let output = whisper(&site, &json, &[]).output().unwrap();
        assert_status(&output, 78);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["reason"], "development_exposed");
        follows_the_schema(&report);
    }
}

#[test]
fn a_dry_run_needs_development_mode() {
    let output = whisper(&site(&[]), &["serve", "--dry-run"], &[])
        .output()
        .unwrap();
    assert_status(&output, 2);
    let told = text(&output.stderr);
    assert!(told.contains("--development"), "{told}");
}

#[test]
fn a_start_says_that_the_mode_is_on() {
    for (args, line) in [
        (
            &["--development"][..],
            "\ndevelopment answers show what plugins do\nsearch engines ",
        ),
        (
            &["--development", "--dry-run"],
            "\ndevelopment dry run: answers show what plugins would do\nsearch engines ",
        ),
        (&[], "\nserving "),
    ] {
        let all = [&["serve", "--listen", "127.0.0.1:0"], args].concat();
        let site = site(&[]);
        let mut server = whisper(&site, &all, &[]).spawn().unwrap();
        let mut lines = BufReader::new(server.stdout.take().unwrap()).lines();
        let mut output = String::new();
        while !output.contains("\nserving ") {
            output.extend([&*lines.next().unwrap().unwrap(), "\n"]);
        }
        server.kill().unwrap();
        server.wait().unwrap();
        assert!(output.contains(line), "{output}");
        assert_eq!(output.contains("development"), !args.is_empty(), "{output}");
    }
}
