//! Random answers of a theme's handler: some that are good, and most that try to set what a theme may
//! not, to add markup, or to lead away (specs/025-theme-runtime SC-004).

use domain::template::Value;
use domain::theme::to_json;

use crate::random_modules::next;
use crate::random_templates::HOSTILE;

/// Names of headers: those that a theme may set, then others.
const HEADERS: [&str; 20] = [
    "Cache-Control",
    "content-language",
    "Content-Security-Policy",
    "Link",
    "Vary",
    "X-Robots-Tag",
    "Referrer-Policy",
    "Retry-After",
    "Permissions-Policy",
    "Cross-Origin-Opener-Policy",
    "Set-Cookie",
    "Location",
    "Content-Type",
    "Content-Length",
    "Transfer-Encoding",
    "Strict-Transport-Security",
    "Access-Control-Allow-Origin",
    "X-Content-Type-Options",
    "Vary\r\nSet-Cookie",
    "",
];

/// Values of headers, good and bad.
const VALUES: [&str; 10] = [
    "no-store",
    "max-age=60, public",
    "en",
    "default-src 'none'",
    "x\r\nSet-Cookie: a=b",
    "x\u{0}y",
    "caf\u{e9}",
    "",
    " padded ",
    "max-age=-1",
];

/// Where redirects lead, on the site and elsewhere.
const PLACES: [&str; 12] = [
    "/",
    "/about/?q=1",
    "//example.org/",
    "https://example.org/",
    "javascript:alert(1)",
    "/\\example.org",
    "/a\r\nSet-Cookie: a=b",
    "/../secret/",
    "/%2e%2e/",
    "",
    "about/",
    "/a//b",
];

/// Paths of values of the host, there or not.
const PATHS: [&str; 10] = [
    "found.item.body",
    "found.item.title",
    "found",
    "found.items.0.title",
    "lookup.1",
    "lookup.0",
    "lookup.99.items",
    "request",
    "found..item",
    "a.b.c.d.e.f.g.h.i.j.k.l.m.n.o.p.q.r",
];

/// One of `list`.
pub(crate) fn one<'a>(state: &mut u64, list: &[&'a str]) -> &'a str {
    list.get(below(state, list.len())).copied().unwrap_or("")
}

/// A number below `end`, or 0.
pub(crate) fn below(state: &mut u64, end: usize) -> usize {
    let end = u64::try_from(end).unwrap_or(1).max(1);
    usize::try_from(next(state) % end).unwrap_or_default()
}

/// `text` as JSON.
pub(crate) fn quoted(text: &str) -> String {
    to_json(&Value::text(text), "")
}

/// A value of a context, with values in it down to `depth`.
fn value(state: &mut u64, depth: usize) -> String {
    match below(state, if depth == 0 { 6 } else { 8 }) {
        0 | 1 => quoted(one(state, &HOSTILE)),
        2 | 3 => format!("{{\"$value\":{}}}", quoted(one(state, &PATHS))),
        4 => one(state, &["null", "true", "-7", "1e300", "0.5", "1e999"]).to_owned(),
        5 => format!("{{\"$html\":{}}}", quoted(one(state, &HOSTILE))),
        6 => format!("[{},{}]", value(state, depth - 1), value(state, depth - 1)),
        _ => fields(state, depth - 1),
    }
}

/// Named values, down to `depth`.
fn fields(state: &mut u64, depth: usize) -> String {
    let keys = ["title", "body", "site", "a b", "$value", "<b>"];
    let given: Vec<String> = (0..below(state, 4))
        .map(|_| format!("{}:{}", quoted(one(state, &keys)), value(state, depth)))
        .collect();
    format!("{{{}}}", given.join(","))
}

/// The answer number `seed`, always the same.
///
/// ```
/// use testkit::random_answers::answer;
///
/// assert_eq!(answer(3), answer(3));
/// ```
#[must_use]
pub fn answer(seed: u64) -> Vec<u8> {
    let state = &mut { seed };
    let mut parts = Vec::new();
    if below(state, 8) == 0 {
        parts.push(format!("\"redirect\":{}", quoted(one(state, &PLACES))));
        parts.push(format!(
            "\"permanent\":{}",
            one(state, &["true", "false", "1"])
        ));
    } else {
        let names = ["post", "post", "post", "other", "none", "../post"];
        parts.push(format!("\"template\":{}", quoted(one(state, &names))));
        if below(state, 2) == 0 {
            let codes = [
                "200", "404", "500", "301", "304", "99", "1000", "\"200\"", "-1",
            ];
            parts.push(format!("\"status\":{}", one(state, &codes)));
        }
        if below(state, 2) == 0 {
            let headers: Vec<String> = (0..below(state, 3))
                .map(|_| {
                    // Half of them are of those that may be set.
                    let kept = if below(state, 2) == 0 {
                        10
                    } else {
                        HEADERS.len()
                    };
                    let name = HEADERS.get(below(state, kept)).copied().unwrap_or("");
                    format!("[{},{}]", quoted(name), quoted(one(state, &VALUES)))
                })
                .collect();
            parts.push(format!("\"headers\":[{}]", headers.join(",")));
        }
        parts.push(format!("\"context\":{}", fields(state, 3)));
    }
    let mut bytes = format!("{{{}}}", parts.join(",")).into_bytes();
    if below(state, 10) == 0 {
        let at = below(state, bytes.len());
        let changed = next(state).to_le_bytes()[0];
        bytes
            .iter_mut()
            .skip(at)
            .take(1)
            .for_each(|byte| *byte = changed);
    }
    bytes
}
