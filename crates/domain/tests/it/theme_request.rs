//! Contract tests of the request as a theme's handler reads it (specs/025-theme-runtime data-model.md, *The
//! data that a theme gets*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;

use domain::feed::FeedFormat;
use domain::template::Value;
use domain::theme::{RouteRequest, feed_headers};
use jiff::Timestamp;
use serde_json::{Value as Json, json};

/// The most bytes that a query takes: those of its names and values as JSON, and five for each pair.
const QUERY: usize = 32 * 1024;

/// The data of a request with this `query` and these `headers`.
fn told(query: Option<&str>, headers: &[(&str, &[u8])]) -> Json {
    let request = RouteRequest {
        route: "/shop/{item}",
        method: "GET",
        path: "/shop/boat/",
        query,
        headers,
        segments: &BTreeMap::from([("item".to_owned(), "boat".to_owned())]),
        moment: Timestamp::UNIX_EPOCH,
        site: &Value::fields([("title", Value::text("A site"))]),
        found: "address",
        status: None,
        menus: None,
    };
    serde_json::from_str(&request.to_json()).unwrap()
}

#[test]
fn a_request_has_all_that_a_theme_may_know() {
    let headers: [(&str, &[u8]); 3] = [
        ("Accept-Language", b"en"),
        ("Cookie", b"secret"),
        ("User-Agent", b"a\xff"),
    ];
    assert_eq!(
        told(Some("q=a+b&q=c&r"), &headers),
        json!({
            "route": "/shop/{item}",
            "method": "GET",
            "path": "/shop/boat/",
            "query": {"q": ["a b", "c"], "r": [""]},
            "segments": {"item": "boat"},
            "headers": {"accept-language": "en", "user-agent": "a\u{fffd}"},
            "cut": ["headers.user-agent"],
            "moment": "1970-01-01T00:00:00Z",
            "site": {"title": "A site"},
            "found": "address",
        })
    );
    let plain = told(None, &[]);
    assert_eq!(
        (&plain["query"], &plain["headers"], &plain["cut"]),
        (&json!({}), &json!({}), &json!([]))
    );
}

/// One more byte than there is room for, and the pair and all after it are left out.
#[test]
fn a_query_is_cut_where_there_is_no_more_room() {
    // `"a"`, the quotes of the value, and five around both.
    let around = 3 + 2 + 5;
    let half = "x".repeat(QUERY / 2 - around);
    let fits = [
        format!("a={}", "x".repeat(QUERY - around)),
        format!("a={half}&b={half}"),
    ];
    for query in fits {
        assert_eq!(told(Some(&query), &[])["cut"], json!([]));
        let longer = told(Some(&format!("{query}x&c=1")), &[]);
        assert_eq!(longer["cut"], json!(["query"]));
        let kept = longer["query"].as_object().unwrap().len();
        assert_eq!(kept, query.matches('&').count());
    }
}

#[test]
fn a_browser_runs_nothing_of_a_feed() {
    for format in FeedFormat::ALL {
        assert_eq!(
            feed_headers(format),
            [
                ("content-type", format.media_type()),
                ("cache-control", "no-cache"),
                (
                    "content-security-policy",
                    "default-src 'none'; frame-ancestors 'none'; sandbox"
                ),
            ]
        );
    }
}
