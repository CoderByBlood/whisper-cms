//! Process tests of endpoints and callers that do harm (specs/027-plugin-endpoints US3).

use domain::endpoint::{ContentType, ENDPOINT_HEADERS, EndpointHeader};
use testkit::http::{Connection, Reply};
use testkit::packages::Package;
use testkit::packages::modules::{Handling, Said};
use testkit::random_answers::endpoint_answer;

use crate::callers::{SHOP, endpoint, plugin, post};
use crate::proposals::site;
use crate::serving::Serving;

const EMPTY: Handling<'_> = Handling::saying(r#"{"status":202}"#, Said::Bytes(b""));

/// The plugin `acme/shop` with an endpoint for `POST` for each of `all`.
fn shop(all: &[(&str, Handling<'_>)]) -> Package {
    let tables: Vec<_> = all
        .iter()
        .map(|(name, _)| endpoint(name, "POST", name, ""))
        .collect();
    let handling: Vec<_> = all.iter().map(|(_, handling)| *handling).collect();
    plugin("acme/shop", &tables.concat(), &handling)
}

/// Scenarios 1 and 2.
#[test]
fn a_handler_that_never_ends_or_crashes_fails_alone_and_then_rests() {
    let ends = |end| Handling { end, ..EMPTY };
    let shop = shop(&[
        ("crashes", ends("unreachable")),
        ("good", EMPTY),
        ("loops", ends("(loop br 0)")),
        ("reads", ends("(drop (i32.load (i32.const -8)))")),
    ]);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    let call = |name: &str| post(server.address, &format!("{SHOP}{name}"), b"");
    assert_eq!(call("good").status, 202);
    for name in ["crashes", "loops", "reads", "crashes", "loops"] {
        let reply = call(name);
        assert_eq!(reply.status, 500, "{name}");
        let text = reply.text();
        assert!(!text.contains("acme") && !text.contains(name), "{text}");
        assert_eq!(server.get("/about/").status, 200);
    }
    // It failed five times within a minute, so that none of its endpoints is asked.
    let reply = call("good");
    assert_eq!(reply.status, 503);
    let after = reply
        .header("retry-after")
        .and_then(|after| after.parse().ok());
    assert!(after.is_some_and(|after: u32| (1..=60).contains(&after)));
    let log = server.log_with(&["quarantine"]);
    for name in ["crashes", "loops", "reads"] {
        let named = |line: &str| line.contains("acme/shop") && line.contains(name);
        assert!(log.lines().any(named), "{name}: {log}");
    }
    let failed: Vec<_> = log
        .lines()
        .filter(|line| line.contains("an invocation of an extension failed"))
        .collect();
    assert_eq!(failed.len(), 5, "{log}");
    for line in failed {
        assert!(
            line.contains("acme/shop") && line.contains("endpoint"),
            "{line}"
        );
    }
}

/// Scenario 4.
#[test]
fn an_answer_that_is_not_permitted_is_the_plugins_failure() {
    let html = Handling::saying(
        r#"{"status":200,"type":"text/html"}"#,
        Said::Bytes(b"<script>steal()</script>"),
    );
    let cookie = r#"{"status":200,"headers":[["Set-Cookie","session=1"]]}"#;
    let away = r#"{"redirect":"https://evil.example/"}"#;
    let shop = shop(&[
        ("away", Handling::saying(away, Said::Bytes(b""))),
        ("cookie", Handling::saying(cookie, Said::Bytes(b""))),
        ("html", html),
    ]);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    for name in ["html", "cookie", "away"] {
        let reply = post(server.address, &format!("{SHOP}{name}"), b"");
        assert_eq!(reply.status, 500, "{name}");
        assert_eq!(reply.header("set-cookie"), None);
        assert_eq!(reply.header("location"), None);
        assert!(!reply.text().contains("steal"), "{}", reply.text());
    }
}

/// That `reply` has what keeps a browser from running it as a part of the site.
fn protects(reply: &Reply) {
    for (name, value) in ENDPOINT_HEADERS {
        assert_eq!(reply.header(name), Some(value));
    }
}

/// Scenario 5.
#[test]
fn a_picture_with_a_script_in_it_cannot_act() {
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>steal()</script></svg>";
    let head = r#"{"status":200,"type":"image/svg+xml"}"#;
    let tables = endpoint("picture", "GET", "picture.svg", "");
    let shop = plugin(
        "acme/shop",
        &tables,
        &[Handling::saying(head, Said::Bytes(svg))],
    );
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    let reply = server.get(&format!("{SHOP}picture.svg"));
    assert_eq!((reply.status, reply.body.as_slice()), (200, &svg[..]));
    protects(&reply);
}

/// Scenario 3.
#[test]
fn callers_who_are_slow_hold_nobody_up() {
    let server = Serving::start(&site(&[("acme/shop", &shop(&[("good", EMPTY)]))]), &[]);
    let slow = |_| {
        let mut connection = Connection::open(server.address).unwrap();
        let head = format!(
            "POST {SHOP}good HTTP/1.1\r\nHost: localhost\r\nContent-Length: 60000\r\n\r\nhalf"
        );
        connection.send(&head).unwrap();
        connection
    };
    let slow: Vec<_> = (0..90).map(slow).collect();
    for _ in 0..5 {
        assert_eq!(server.get("/about/").status, 200);
        assert_eq!(
            post(server.address, &format!("{SHOP}good"), b"a").status,
            202
        );
    }
    drop(slow);
}

/// SC-004 through real modules, as many as a plugin may fail before it rests.
#[test]
fn whatever_a_module_answers_is_on_the_lists_or_an_error() {
    let answers = (0..).filter_map(|seed| {
        let (head, content) = endpoint_answer(seed);
        String::from_utf8(head).ok().map(|head| (head, content))
    });
    let answers: Vec<_> = answers.take(80).collect();
    let plugins: Vec<_> = (0..)
        .zip(answers.chunks(4))
        .map(|(number, answers)| {
            let id = format!("acme/p{number:02}");
            let tables: Vec<_> = (0..answers.len())
                .map(|at| endpoint(&format!("e{at}"), "GET", &format!("e{at}"), ""))
                .collect();
            let all: Vec<_> = answers
                .iter()
                .map(|(head, content)| Handling::saying(head, Said::Bytes(content)))
                .collect();
            let package = plugin(&id, &tables.concat(), &all);
            (id, package)
        })
        .collect();
    let named: Vec<_> = plugins.iter().map(|(id, one)| (id.as_str(), one)).collect();
    let server = Serving::start(&site(&named), &[]);
    let (mut good, mut failed) = (0, 0);
    for (id, _) in &named {
        for at in 0..4 {
            let reply = server.get(&format!("/_whisper/plugins/{id}/e{at}"));
            if reply.status == 500 {
                failed += 1;
                continue;
            }
            good += 1;
            protects(&reply);
            let of = reply.header("content-type");
            let known = |of: &str| ContentType::ALL.iter().any(|known| known.sent() == of);
            assert!(of.is_none_or(known), "{of:?}");
            let usual = [
                "connection",
                "content-length",
                "content-type",
                "date",
                "etag",
                "location",
            ];
            for (name, _) in &reply.headers {
                let fixed = ENDPOINT_HEADERS.iter().any(|(one, _)| one == name);
                let own = EndpointHeader::NAMES.contains(&name.as_str());
                assert!(fixed || own || usual.contains(&name.as_str()), "{name}");
            }
        }
    }
    assert!(good > 5 && failed > 5, "{good} and {failed}");
    assert_eq!(server.get("/about/").status, 200);
}
