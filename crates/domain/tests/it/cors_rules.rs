//! Which other websites may read what (specs/019-ingress-controller data-model.md `Origin`,
//! `CorsRule`, `CorsRules`; research R8).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::address::Address;
use domain::configuration::{BaseAddress, InvalidValue};
use domain::ingress::{CorsError, CorsRule, CorsRules, Origin, Permission};

const APP: &str = "https://app.example.com";

fn base(text: &str) -> BaseAddress {
    BaseAddress::parse(text).unwrap()
}

fn path(text: &str) -> Address {
    CorsRule::parse_path(text, &base("https://example.com/")).unwrap()
}

fn origin(text: &str) -> Origin {
    Origin::parse(text).unwrap()
}

fn rules(paths: &[&str]) -> Result<CorsRules, Vec<CorsError>> {
    CorsRules::new(paths.iter().map(|p| CorsRule::everyone(path(p))).collect())
}

#[test]
fn origins_are_kept_as_browsers_send_them() {
    for (text, kept) in [
        (APP, APP),
        ("HTTPS://App.Example.com", APP),
        ("https://app.example.com/", APP),
        ("https://app.example.com:443", APP),
        (
            "https://app.example.com:8443",
            "https://app.example.com:8443",
        ),
        ("http://localhost:3000", "http://localhost:3000"),
        ("http://127.0.0.1:80", "http://127.0.0.1"),
        ("http://[::1]:3000", "http://[::1]:3000"),
        ("https://bücher.example", "https://xn--bcher-kva.example"),
    ] {
        assert_eq!(origin(text).as_str(), kept, "{text}");
    }
}

#[test]
fn anything_else_is_no_origin() {
    for text in [
        "",
        "null",
        "*",
        "app.example.com",
        "https://",
        "https://app.example.com/path",
        "https://app.example.com?x",
        "https://app.example.com#x",
        "https://*.example.com",
    ] {
        let refused = Origin::parse(text);
        assert!(
            matches!(refused, Err(InvalidValue::Malformed { .. })),
            "{text}"
        );
    }
    for text in ["ftp://example.com", "chrome-extension://abc", "file:///x"] {
        let refused = Origin::parse(text);
        assert!(
            matches!(refused, Err(InvalidValue::Scheme { .. })),
            "{text}"
        );
    }
    for text in ["https://me@example.com", "https://:secret@example.com"] {
        assert_eq!(Origin::parse(text), Err(InvalidValue::Credentials));
    }
}

#[test]
fn a_path_is_an_address_on_the_site() {
    let blog = base("https://example.com/blog/");
    let parsed = |text: &str| CorsRule::parse_path(text, &blog);
    assert_eq!(parsed("/blog/"), Ok(Address::home()));
    assert_eq!(parsed("/blog/media/"), Ok(Address::new(["media"]).unwrap()));
    let deep = |count: usize| format!("/blog/{}", "x/".repeat(count));
    assert!(parsed(&deep(32)).is_ok());
    for text in [
        "",
        "media/",
        "/",
        "/media/",
        "/blog/?x",
        "/blog/a%2",
        &deep(33),
    ] {
        assert!(
            matches!(parsed(text), Err(InvalidValue::BadPath { .. })),
            "{text}"
        );
    }
}

#[test]
fn a_rule_names_one_to_a_hundred_different_origins() {
    let named = |count: usize| {
        let origins = (0..count).map(|n| origin(&format!("https://a{n}.example")));
        CorsRule::named(path("/media/"), origins.collect())
    };
    assert_eq!(named(0), Err(vec![CorsError::NoOrigin]));
    assert!(named(1).is_ok());
    assert!(named(100).is_ok());
    assert_eq!(named(101), Err(vec![CorsError::TooMany]));
    let twice = ["https://a.example", APP, "https://A.example/", APP].map(origin);
    let duplicate = |first, second| CorsError::Duplicate { first, second };
    assert_eq!(
        CorsRule::named(path("/"), twice.to_vec()),
        Err(vec![duplicate(0, 2), duplicate(1, 3)])
    );
}

#[test]
fn a_site_has_at_most_a_hundred_rules_with_a_path_each() {
    let many: Vec<String> = (0..101).map(|n| format!("/p{n}/")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert!(rules(&many[..100]).is_ok());
    assert_eq!(rules(&many), Err(vec![CorsError::TooMany]));
    assert_eq!(
        rules(&["/a/", "/b/", "/A"]),
        Err(vec![CorsError::Duplicate {
            first: 0,
            second: 2
        }])
    );
    assert!(CorsRules::default().is_empty());
    assert!(!rules(&["/"]).unwrap().is_empty());
}

#[test]
fn the_rule_with_the_longest_path_applies() {
    let rules = rules(&["/media/fonts/", "/media/"]).unwrap();
    let found = |text: &str| rules.of(&path(text)).map(|rule| rule.path().to_string());
    assert_eq!(found("/media/a.jpg").as_deref(), Some("/media/"));
    assert_eq!(found("/MEDIA").as_deref(), Some("/media/"));
    assert_eq!(
        found("/media/fonts/a.woff2").as_deref(),
        Some("/media/fonts/")
    );
    for text in ["/", "/mediaplayer/", "/x/media/"] {
        assert_eq!(found(text), None, "{text}");
    }
    let deep = Address::new(vec!["media"; 40]).unwrap();
    assert!(rules.of(&deep).is_some());
}

#[test]
fn a_rule_for_the_whole_site_covers_what_no_other_does() {
    let rules = rules(&["/", "/media/"]).unwrap();
    let found = |text: &str| rules.of(&path(text)).map(|rule| rule.path().to_string());
    assert_eq!(found("/").as_deref(), Some("/"));
    assert_eq!(found("/about/").as_deref(), Some("/"));
    assert_eq!(found("/media/a.jpg").as_deref(), Some("/media/"));
    let all: Vec<String> = rules.iter().map(|rule| rule.path().to_string()).collect();
    assert_eq!(all, ["/", "/media/"]);
}

#[test]
fn a_rule_permits_everyone_or_the_origins_it_names() {
    let everyone = CorsRule::everyone(path("/"));
    for asked in [None, Some(APP), Some("null")] {
        assert_eq!(everyone.permits(asked), Permission::Everyone);
    }
    assert!(everyone.origins().is_none());
    let named = CorsRule::named(path("/"), vec![origin(APP)]).unwrap();
    assert!(named.origins().unwrap().eq([&origin(APP)]));
    assert_eq!(named.permits(Some(APP)), Permission::This);
    for asked in [
        None,
        Some("null"),
        Some("https://other.example"),
        Some("http://app.example.com"),
    ] {
        assert_eq!(named.permits(asked), Permission::No, "{asked:?}");
    }
}
