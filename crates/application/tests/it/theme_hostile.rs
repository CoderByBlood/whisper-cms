//! Whatever a module answers, a visitor gets what the rules allow (specs/025-theme-runtime SC-004).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::ops::Range;

use application::serving::Answer;
use domain::address::RequestPath;
use domain::template::Value;
use testkit::fakes::{FakeExtensionStates, FakeSandbox};
use testkit::random_answers::answer;

use crate::served::ask;
use crate::served::themes;
use crate::themed::{now, post, site, theme_module, themed};

/// The headers that a theme may set (contracts/http.md).
const ALLOWED: [&str; 10] = [
    "cache-control",
    "content-language",
    "content-security-policy",
    "cross-origin-opener-policy",
    "link",
    "permissions-policy",
    "referrer-policy",
    "retry-after",
    "vary",
    "x-robots-tag",
];

/// Whether all HTML in `value` is `body`: a theme can only make text.
fn only_the_host_s_html(value: &Value, body: &Value) -> bool {
    match value {
        Value::Html(_) => value == body,
        Value::List(items) => items.iter().all(|item| only_the_host_s_html(item, body)),
        Value::Fields(fields) => fields.values().all(|item| only_the_host_s_html(item, body)),
        _ => true,
    }
}

/// Asks for a post of a theme that gives each of the answers `seeds`, and checks what visitors get.
/// Gives how many were pages and redirects of the theme.
pub fn nothing_gets_past_the_rules(seeds: Range<u64>) -> (usize, usize) {
    let mut served = themed(
        site(&[("content/posts/a.md", &post("A", 2, "", "Body\n"))]),
        &["GET fallback"],
        FakeSandbox::default(),
    );
    let (mut pages, mut redirects) = (0, 0);
    for seed in seeds {
        let result = crate::themed::says("");
        let result = application::extensions::Invocation {
            answer: Some(answer(seed)),
            ..result
        };
        themes(&mut served).sandbox = FakeSandbox::default()
            .asking(&theme_module(), &[r#"{"items":"post","bodies":true}"#])
            .running(&theme_module(), [result]);
        // So that no quarantine keeps the next answer away.
        themes(&mut served).states = FakeExtensionStates::default();
        match ask(&served, "/2026/01/02/a/", now()).unwrap() {
            Answer::Page(page) => {
                pages += 1;
                assert!(["other", "<h1>{{ title }}</h1>\r\n"].contains(&page.html.as_str()));
                assert!(matches!(page.status, 200..=203 | 400..=599), "{seed}");
                for header in &page.headers {
                    assert!(ALLOWED.contains(&header.name()), "{seed}: {header:?}");
                    let good = |byte: u8| byte.is_ascii_graphic() || byte == b' ';
                    assert!(header.value().bytes().all(good), "{seed}: {header:?}");
                }
            }
            Answer::Detour { location, .. } => {
                redirects += 1;
                // Below the site's address, as a browser reads it, and fit for a header.
                let base = served.site.base_address();
                let good = location.starts_with('/')
                    && !location.starts_with("//")
                    && !location.contains('\\')
                    && location.bytes().all(|byte| byte.is_ascii_graphic())
                    && RequestPath::parse(&location, base).is_ok();
                assert!(good, "{seed}: {location}");
            }
            Answer::BuiltIn(page) => assert_eq!((page.status, page.headers.len()), (200, 0)),
            other => assert_eq!(format!("{other:?}"), "a page or a redirect", "{seed}"),
        }
    }
    let body = domain::html::RenderedContent {
        html: "<p>Body</p>\n".to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    };
    let body = Value::Html(domain::template::CleanedHtml::from(&body));
    for (_, context) in served.themes.engine.rendered() {
        // What the page tells search engines is HTML of the host as well.
        let context = context.and(&Value::fields([("discovery", Value::Bool(true))]));
        assert!(only_the_host_s_html(&context, &body), "{context:?}");
    }
    (pages, redirects)
}

#[test]
fn of_twenty_thousand_random_answers_none_gets_past_the_rules() {
    let (pages, redirects) = nothing_gets_past_the_rules(0..20_000);
    // The answers are not all refused, or the test would show nothing.
    assert!(pages > 1_000 && redirects > 100, "{pages} and {redirects}");
}
