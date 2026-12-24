//! A plugin with every status, type, header, and form of proof, once in each language: both give the same
//! manifest and the same answers (specs/027-plugin-endpoints SC-009).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::net::SocketAddr;
use std::thread;

use jiff::Timestamp;
use testkit::http::Reply;
use testkit::packages::Package;

use crate::callers::{call, store};
use crate::endpoints_proofs::{seen, signed};
use crate::sdk_serve::{built, said_by, site_with};
use crate::serving::{OUT_OF_TIME, Serving, USED_UP};

const ID: &str = "fixtures/endpoints";
const AT: &str = "/_whisper/plugins/fixtures/endpoints/";

/// Base64 of 24 bytes, which fits every form.
const SECRET: &str = "c2VjcmV0c2VjcmV0c2VjcmV0c2VjcmV0";

/// The manifest that the build writes.
const MANIFEST: &str = r#"schema = 1
id = "fixtures/endpoints"
version = "0.1.0"
kind = "plugin"
host_interface = "^0.3.4"
name = "Endpoints"
description = "Answers with every status, type, and header, and to every form of proof."
license = "Apache-2.0"

[capabilities.log]
need = "optional"

[capabilities.serve-endpoints]
need = "required"

[endpoints.echo]
method = "POST"
path = "echo/{name}/{other}"
description = "Says what it was told."
headers = ["webhook-id", "x-kind"]
largest_message = 64

[endpoints.github]
method = "POST"
path = "github"
proof = { signature = "github", secret = "signing" }

[endpoints.kinds]
method = "GET"
path = "kinds/{kind}"

[endpoints.shopify]
method = "POST"
path = "shopify"
proof = { signature = "shopify", secret = "signing" }

[endpoints.shorts]
method = "GET"
path = "shorts/{which}"

[endpoints.slack]
method = "POST"
path = "slack"
proof = { signature = "slack", secret = "signing" }

[endpoints.standard]
method = "POST"
path = "standard"
proof = { signature = "standard-webhooks", secret = "signing" }

[endpoints.status]
method = "GET"
path = "status/{code}"
description = "Answers with a status alone, or leads to another address."

[endpoints.stripe]
method = "POST"
path = "stripe"
proof = { signature = "stripe", secret = "signing" }

[endpoints.token]
method = "POST"
path = "token"
proof = { token = "x-gitlab-token", secret = "gitlab" }

[endpoints.which-are-text]
method = "POST"
path = "texts"
description = "Says which parts of the message are text."
largest_message = 1048576

[endpoints.wrong]
method = "GET"
path = "wrong/{which}"
"#;

/// Every status that an answer can have.
const STATUSES: [u16; 15] = [
    200, 201, 202, 204, 301, 302, 303, 400, 403, 404, 409, 410, 422, 429, 503,
];

/// Every type, as it is sent, in the order of the SDKs.
const TYPES: [&str; 14] = [
    "text/plain; charset=utf-8",
    "text/csv; charset=utf-8",
    "text/calendar; charset=utf-8",
    "application/json; charset=utf-8",
    "application/problem+json; charset=utf-8",
    "application/feed+json; charset=utf-8",
    "application/rss+xml; charset=utf-8",
    "application/atom+xml; charset=utf-8",
    "image/svg+xml; charset=utf-8",
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
];

/// The endpoints that need a proof.
const PROVEN: [&str; 6] = ["github", "shopify", "slack", "standard", "stripe", "token"];

/// Bytes at every edge of what UTF-8 is, each part behind its length, and `1` for each that is UTF-8. They
/// are in several messages, so that no handler needs much of its time, however slow the machine is.
fn parts() -> Vec<(Vec<u8>, String)> {
    let second = [0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xbf, 0xc0];
    let mut all: Vec<Vec<u8>> = vec![Vec::new(), "aü€😀".as_bytes().to_vec()];
    for first in 0..=u8::MAX {
        all.push(vec![first]);
        for next in second {
            all.push(vec![first, next]);
            if first >= 0xe0 {
                all.extend([0x7f, 0x80, 0xbf, 0xc0].map(|third| vec![first, next, third]));
            }
            if first >= 0xf0 {
                all.extend([0x7f, 0x80, 0xc0].map(|last| vec![first, next, 0x80, last, b'a']));
                all.push(vec![first, next, 0x7f, 0x80]);
            }
        }
    }
    let message = |parts: &[Vec<u8>]| {
        let mut message = Vec::new();
        let mut texts = String::new();
        for part in parts {
            message.push(u8::try_from(part.len()).unwrap_or(0));
            texts.push(if std::str::from_utf8(part).is_ok() {
                '1'
            } else {
                '0'
            });
            message.extend(part);
        }
        (message, texts)
    };
    all.chunks(400).map(message).collect()
}

/// What a server with `package` answers to everything, and what the plugin logged. On a busy machine a
/// handler may be over its time without any fault of its own: only if the log says so, this asks another
/// server, twice at most.
fn asked(package: &Package) -> (Vec<Reply>, Vec<String>) {
    let grants = [(ID.to_owned(), &["log", "serve-endpoints"][..])];
    let site = site_with(&[(ID.to_owned(), package.clone())], &grants);
    for secret in ["signing", "gitlab"] {
        let name = format!("plugin.fixtures.endpoints.{secret}");
        store(&site, &name, "production", SECRET);
    }
    let ask = || {
        let server = Serving::start(&site, &[]);
        let replies = everything(server.address);
        (replies, server.log_with(&["text=\"/_whisper"]))
    };
    let (mut replies, mut log) = ask();
    for _ in 0..2 {
        if !log.contains(OUT_OF_TIME) && !log.contains(USED_UP) {
            break;
        }
        (replies, log) = ask();
    }
    // It is shown only if the test fails.
    println!("{log}");
    (replies, said_by(&log, ID))
}

/// The answers of the server at `address` to a request for everything that the plugin does.
fn everything(address: SocketAddr) -> Vec<Reply> {
    let get = |path: &str| call(address, "GET", &format!("{AT}{path}"), &[], b"");
    let mut replies: Vec<_> = STATUSES
        .iter()
        .map(|status| get(&format!("status/{status}")))
        .collect();
    replies.extend((0..TYPES.len()).map(|kind| get(&format!("kinds/{kind}"))));
    replies
        .extend(["json", "text", "calendar", "svg"].map(|which| get(&format!("shorts/{which}"))));
    for wrong in ["status", "redirect", "text", "fails"] {
        // One that is good in between keeps the plugin out of quarantine.
        replies.extend([get(&format!("wrong/{wrong}")), get("status/200")]);
    }
    let echo = format!("{AT}echo/a%20b/%C3%BC?a=1&b=2&a=%26");
    let headers = [("x-KIND", "card"), ("Webhook-Id", "m_1"), ("X-None", "x")];
    replies.push(call(address, "POST", &echo, &headers, "paid ü".as_bytes()));
    replies.push(call(
        address,
        "POST",
        &format!("{AT}echo/a/b"),
        &[],
        &[0xff; 64],
    ));
    let texts = format!("{AT}texts");
    replies.extend(
        parts()
            .iter()
            .map(|(message, _)| call(address, "POST", &texts, &[], message)),
    );
    for name in PROVEN {
        let headers = signed(name, SECRET, b"paid", Timestamp::now());
        let headers: Vec<_> = headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let target = format!("{AT}{name}");
        replies.push(call(address, "POST", &target, &headers, b"paid"));
        let too_few = headers.get(1..).unwrap_or_default();
        replies.push(call(address, "POST", &target, too_few, b"paid"));
    }
    replies
}

/// The answers of the plugin in Rust, one by one.
fn right(replies: &[Reply]) {
    let mut replies = replies.iter();
    let mut next = || replies.next().unwrap();
    for status in STATUSES {
        let reply = next();
        assert_eq!(reply.status, status);
        let to = (300..400).contains(&status).then_some("/about/");
        assert_eq!(reply.header("location"), to, "{status}");
    }
    for (kind, name) in TYPES.iter().enumerate() {
        let reply = next();
        assert_eq!(
            (reply.status, reply.header("content-type")),
            (201, Some(*name))
        );
        let letter = char::from(b'a' + u8::try_from(kind).unwrap());
        assert_eq!(reply.text(), String::from(letter).repeat(3));
        let sent = [
            ("cache-control", &*format!("public, max-age={kind}")),
            ("content-language", "de"),
            ("retry-after", "60"),
            ("vary", "X-Kind"),
            ("x-robots-tag", "noindex, \"a\""),
        ];
        for (header, value) in sent {
            assert_eq!(reply.header(header), Some(value), "{name}");
        }
    }
    let shorts = [
        ("application/json; charset=utf-8", "{\"ü\":1}"),
        ("text/plain; charset=utf-8", "ü 😀"),
        ("text/calendar; charset=utf-8", "BEGIN:VCALENDAR"),
        ("image/svg+xml; charset=utf-8", "<svg/>"),
    ];
    for (kind, content) in shorts {
        let reply = next();
        assert_eq!(
            (reply.header("content-type"), &*reply.text()),
            (Some(kind), content)
        );
    }
    for _ in 0..4 {
        assert_eq!([next().status, next().status], [500, 200]);
    }
    let told = format!("POST|{AT}echo/a%20b/%C3%BC|20|a b|ü|-|1|1,&|-|card|m_1|-|7|");
    let sum: u32 = "paid ü".bytes().map(u32::from).sum();
    assert_eq!(next().text(), format!("{told}{sum}|paid ü"));
    let told = format!("POST|{AT}echo/a/b|20|a|b|-|-||-|-|-|-|64|16320|-");
    assert_eq!(next().text(), told);
    for (_, texts) in parts() {
        assert_eq!(next().text(), texts);
    }
    for name in PROVEN {
        let reply = next();
        assert_eq!((reply.status, &*reply.text()), (200, "paid"), "{name}");
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        assert_eq!(next().status, 401, "{name}");
    }
}

#[test]
fn both_languages_declare_and_answer_the_same() {
    // Each build takes a while, and none needs another.
    let [(replies, said), (others, said_too)] = thread::scope(|scope| {
        let asked = ["rust", "assemblyscript"].map(|language| {
            scope.spawn(move || {
                let package = built(language, "endpoints");
                assert_eq!(package.text("extension.toml"), MANIFEST, "{language}");
                asked(&package)
            })
        });
        asked.map(|asked| asked.join().unwrap())
    });
    right(&replies);
    let echoed = ["echo/a%20b/%C3%BC", "echo/a/b"].map(|path| format!("{AT}{path}"));
    assert_eq!(said[said.len() - 2..], echoed);
    assert_eq!(replies.len(), others.len());
    for (one, other) in replies.iter().zip(&others) {
        let (mut one, mut other) = (seen(one), seen(other));
        if one.0 == 500 {
            // Each has a reference of its own.
            (one.2, other.2) = (Vec::new(), Vec::new());
        }
        assert_eq!(one, other);
    }
    assert!(said_too.ends_with(&echoed), "{said_too:?}");
}
