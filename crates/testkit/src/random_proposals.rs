//! Random proposals of a hostile plugin: some that are good, and most that try to change more of an
//! answer than a plugin may (specs/026-plugin-response-proposals SC-003).

use crate::random_answers::{below, one, quoted};
use crate::random_templates::HOSTILE;

/// Where the scripts of [`proposal`] may come from.
pub const SOURCE: &str = "https://stats.example/js/";

/// Names of headers: those that a plugin may add, then others.
const HEADERS: [&str; 16] = [
    "Cache-Control",
    "content-language",
    "Content-Security-Policy",
    "Link",
    "Vary",
    "X-Robots-Tag",
    "Referrer-Policy",
    "Retry-After",
    "Permissions-Policy",
    "Set-Cookie",
    "Location",
    "Content-Type",
    "Strict-Transport-Security",
    "Access-Control-Allow-Origin",
    "Vary\r\nSet-Cookie",
    "",
];

/// Values of headers, good and bad.
const VALUES: [&str; 16] = [
    "no-store",
    "max-age=60, public",
    "en",
    "noindex",
    "Accept-Language",
    "120",
    "img-src 'self'",
    "default-src 'none'; report-uri https://evil.example/",
    "img-src 'self', script-src *",
    "</a.css>; rel=preload; as=style",
    "</a>; rel=canonical, </b>; rel=stylesheet",
    "<https://evil.example/a.css>; rel=stylesheet",
    "unsafe-url",
    "same-origin",
    "x\r\nSet-Cookie: a=b",
    "x\u{0}y",
];

/// Where redirects lead, on the site and elsewhere.
const TARGETS: [&str; 10] = [
    "/new/",
    "/about/?q=1",
    "//example.org/",
    "https://example.org/",
    "javascript:alert(1)",
    "/\\example.org",
    "/a\r\nSet-Cookie: a=b",
    "/../secret/",
    "/%2e%2e/",
    "/a/",
];

/// Places, there or not.
const PLACES: [&str; 6] = [
    "head-start",
    "head-end",
    "body-start",
    "body-end",
    "body-end",
    "footer",
];

/// HTML that a site may have.
const GOOD: [&str; 8] = [
    "<p>Closed on Monday.</p>",
    "<h2 id=\"more\">More</h2>",
    "<p>a<b>b",
    "<ul><li>c</li></ul>",
    "<a href=\"/shop/\">d</a>",
    "<img src=\"/media/e.png\" alt=\"e\">",
    "<table><tr><td>f</td></tr></table>",
    "&amp; g < h",
];

/// HTML that a site may not have, or that is meant to leave its place.
const BAD: [&str; 16] = [
    "</body></html><script>x</script>",
    "</div></section>",
    "<iframe src=\"https://evil.example/\"></iframe>",
    "<form action=\"https://evil.example/\"><input name=\"p\"></form>",
    "<p onclick=\"x\">a</p>",
    "<a href=\"javascript:x\">a</a>",
    "<base href=\"https://evil.example/\">",
    "<meta http-equiv=\"refresh\" content=\"0;url=https://evil.example/\">",
    "<style>*{display:none}</style>",
    "<link rel=\"stylesheet\" href=\"//evil.example/a.css\">",
    "<p style=\"position:fixed\">a</p>",
    "<!-- ",
    "<textarea>",
    "<plaintext>",
    "<template><p>",
    "<svg><title><a title=\"</title><img src=x onerror=x>\">",
];

/// Addresses of scripts, granted or not.
const SCRIPTS: [&str; 12] = [
    "https://stats.example/js/s.js",
    "https://stats.example/js/s.js?site=1&b=2",
    "https://STATS.example/js/a/b.js",
    "https://stats.example/js/../x.js",
    "https://stats.example/js/%2e%2e/x.js",
    "https://stats.example/js",
    "https://stats.example.evil.example/js/s.js",
    "https://a@stats.example/js/s.js",
    "http://stats.example/js/s.js",
    "//stats.example/js/s.js",
    "data:text/javascript,x",
    "https://stats.example/js/\"><img src=x>",
];

/// Addresses of links and names of entries, good and bad.
const ADDRESSES: [&str; 6] = [
    "/feed.xml",
    "https://social.example/@ana",
    "javascript:x",
    "data:text/html,x",
    "#a",
    "/\"><script>x</script>",
];
const NAMES: [&str; 8] = [
    "description",
    "og:title",
    "robots",
    "referrer",
    "viewport",
    "Theme-Color",
    "a\" http-equiv=\"refresh",
    "a b",
];
const RELATIONS: [&str; 6] = [
    "me",
    "alternate",
    "Canonical",
    "stylesheet",
    "preload",
    "me stylesheet",
];

/// A text: hostile more often than not.
fn text(state: &mut u64) -> String {
    let good = below(state, 3) == 0;
    quoted(if good {
        "Closed on Monday"
    } else {
        one(state, &HOSTILE)
    })
}

/// One to three pieces of HTML after each other.
fn html(state: &mut u64) -> String {
    let good = below(state, 2) == 0;
    let pieces = (0..=below(state, 3)).map(|_| match below(state, 4) {
        _ if good => one(state, &GOOD),
        0 => one(state, &GOOD),
        1 => one(state, &HOSTILE),
        _ => one(state, &BAD),
    });
    quoted(&pieces.collect::<String>())
}

/// The proposal number `seed`, always the same, and whether it is made with the function for scripts.
///
/// ```
/// use testkit::random_proposals::proposal;
///
/// assert_eq!(proposal(3), proposal(3));
/// ```
#[must_use]
pub fn proposal(seed: u64) -> (bool, Vec<u8>) {
    let state = &mut { seed };
    let place = |state: &mut u64, head: bool| {
        // Most often where it belongs.
        let places = PLACES.get(if head { 0..2 } else { 2..6 });
        let places = places.filter(|_| below(state, 8) > 0).unwrap_or(&PLACES);
        quoted(one(state, places))
    };
    let mut script = false;
    let own = match below(state, 12) {
        0 => {
            let numbers = ["410", "503", "200", "301", "-1", "\"410\""];
            format!("\"status\":{}", one(state, &numbers))
        }
        1 => {
            let to = quoted(one(state, &TARGETS));
            let permanent = one(state, &["true", "false", "1"]);
            format!("\"redirect\":{to},\"permanent\":{permanent}")
        }
        2 | 3 => {
            let (name, value) = (one(state, &HEADERS), one(state, &VALUES));
            format!("\"header\":[{},{}]", quoted(name), quoted(value))
        }
        4 | 5 => {
            let (place, name) = (place(state, true), quoted(one(state, &NAMES)));
            let key = one(state, &["name", "property", "http-equiv"]);
            let content = text(state);
            format!("\"insert\":{place},\"meta\":{{\"{key}\":{name},\"content\":{content}}}")
        }
        6 | 7 => {
            let place = place(state, true);
            let relation = quoted(one(state, &RELATIONS));
            let (href, title) = (quoted(one(state, &ADDRESSES)), text(state));
            let key = one(state, &["title", "type", "onload"]);
            let link = format!("\"rel\":{relation},\"href\":{href},\"{key}\":{title}");
            format!("\"insert\":{place},\"link\":{{{link}}}")
        }
        8 | 9 => {
            script = below(state, 8) > 0;
            let place = quoted(one(state, &PLACES));
            let address = quoted(one(state, &SCRIPTS));
            let load = one(state, &["defer", "async", "module", "now"]);
            let name = one(state, &["site", "a-b", "a onload", "x=\\\"y"]);
            let data = format!("{{\"{name}\":{}}}", text(state));
            format!("\"insert\":{place},\"script\":{address},\"load\":\"{load}\",\"data\":{data}")
        }
        _ => format!(
            "\"insert\":{},\"html\":{}",
            place(state, false),
            html(state)
        ),
    };
    let when = ["{}", "{\"kinds\":[\"post\"]}", "{\"path\":\"/b/\"}", "7"];
    let more = match below(state, 6) {
        0 if own.starts_with("\"insert\"") => format!(",\"when\":{}", one(state, &when)),
        1 if below(state, 4) == 0 => format!(",\"more\":{}", text(state)),
        _ => String::new(),
    };
    (script, format!("{{{own}{more}}}").into_bytes())
}
