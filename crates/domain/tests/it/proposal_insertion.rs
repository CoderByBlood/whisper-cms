//! Contract tests of insertions and scripts that plugins propose
//! (specs/026-plugin-response-proposals data-model.md, contracts/host-interface.md, research R3, R4, R7).

use domain::configuration::{BaseAddress, InvalidValue};
use domain::proposal::{
    Insertion, Place, Proposal, ProposalKind, ProposalLimits, ProposalRefusal, ProposalRules,
    ScriptSources,
};
use domain::theme::PageKind;
use proptest::prelude::*;
use serde_json::{Value as Json, json};

#[expect(
    clippy::panic,
    reason = "a helper of tests: any other proposal fails the test"
)]
fn insertion(proposal: Proposal) -> Insertion {
    match proposal {
        Proposal::Insertion(insertion) => insertion,
        other => panic!("{other:?}"),
    }
}

/// Reads an insertion for a site below `/blog/`, whose HTML may not have `<bad>`.
pub fn parse(json: &Json) -> Result<Insertion, ProposalRefusal> {
    let base =
        BaseAddress::parse("https://example.com/blog/").map_err(|_| ProposalRefusal::Address)?;
    let rules = ProposalRules {
        base: &base,
        path: "/blog/",
        made: true,
    };
    Proposal::parse(json.to_string().as_bytes(), &rules, |html| {
        (!html.contains("<bad>")).then(|| format!("{html}<!---->"))
    })
    .map(insertion)
}

#[expect(
    clippy::unwrap_used,
    reason = "a helper of tests: its addresses are valid"
)]
fn sources(list: &[&str]) -> ScriptSources {
    ScriptSources::new(list).unwrap()
}

fn script_from(list: &[&str], json: &Json) -> Result<Insertion, ProposalRefusal> {
    Proposal::parse_script(json.to_string().as_bytes(), &sources(list)).map(insertion)
}

fn script(json: &Json) -> Result<Insertion, ProposalRefusal> {
    script_from(
        &["https://stats.example/js/", "https://one.example/s.js"],
        json,
    )
}

#[test]
fn a_script_is_never_in_a_feed() {
    let wanted = json!({"insert": "feed", "script": "https://one.example/s.js"});
    assert_eq!(script(&wanted), Err(ProposalRefusal::Place));
}

#[test]
fn entries_of_the_head_are_written_and_escaped_by_the_host() {
    let written = |json: &Json| parse(json).map(|one| one.html().to_owned());
    let cases = [
        (
            json!({"meta": {"name": "description", "content": "\"><script>&'"}}),
            "<meta name=\"description\" content=\"&quot;&gt;&lt;script&gt;&amp;'\">",
        ),
        (
            json!({"meta": {"property": "og:title", "content": "Boats"}}),
            "<meta property=\"og:title\" content=\"Boats\">",
        ),
        (
            json!({"link": {"rel": "canonical", "href": "https://example.com/a?b&c"}}),
            "<link rel=\"canonical\" href=\"https://example.com/a?b&amp;c\">",
        ),
        (
            json!({"link": {"rel": "Alternate", "href": "/feed.xml", "type": "application/rss+xml",
                            "title": "All \"posts\"", "hreflang": "en"}}),
            "<link rel=\"alternate\" href=\"/feed.xml\" hreflang=\"en\" title=\"All &quot;posts&quot;\" \
             type=\"application/rss+xml\">",
        ),
    ];
    for (mut json, expected) in cases {
        for place in ["head-start", "head-end"] {
            json["insert"] = place.into();
            assert_eq!(written(&json).as_deref(), Ok(expected));
        }
        for place in ["body-start", "body-end"] {
            json["insert"] = place.into();
            assert_eq!(written(&json), Err(ProposalRefusal::Place));
        }
    }
}

#[test]
fn entries_that_are_not_permitted_are_refused() {
    let meta = |json: Json| parse(&json!({"insert": "head-end", "meta": json}));
    for name in ["referrer", "Viewport", "color-scheme", "THEME-COLOR"] {
        assert_eq!(
            meta(json!({"name": name, "content": "x"})),
            Err(ProposalRefusal::Entry)
        );
    }
    for name in ["", "a b", "a\"", "é", &"a".repeat(101)] {
        let given = meta(json!({"name": name, "content": "x"}));
        assert_eq!(given, Err(ProposalRefusal::Value), "{name}");
    }
    assert_eq!(
        meta(json!({"name": "a", "content": "a\nb"})),
        Err(ProposalRefusal::Value)
    );
    for json in [
        json!({"http-equiv": "refresh", "content": "0;url=//a.example"}),
        json!({"name": "a", "property": "b", "content": "x"}),
        json!({"name": "a", "content": "x", "http-equiv": "refresh"}),
        json!({"name": "a"}),
        json!({"content": "a"}),
        json!({"name": 1, "content": "x"}),
        json!("description"),
    ] {
        assert_eq!(
            meta(json.clone()),
            Err(ProposalRefusal::Malformed),
            "{json}"
        );
    }
    let link = |rel: &str, href: &str| {
        parse(&json!({"insert": "head-end", "link": {"rel": rel, "href": href}}))
    };
    for rel in [
        "stylesheet",
        "icon",
        "preload",
        "alternate stylesheet",
        "manifest",
        "",
    ] {
        assert_eq!(link(rel, "/a"), Err(ProposalRefusal::Entry), "{rel}");
    }
    for rel in [
        "alternate",
        "author",
        "canonical",
        "help",
        "license",
        "me",
        "next",
        "prev",
        "search",
        "webmention",
    ] {
        assert!(link(rel, "/a").is_ok(), "{rel}");
    }
    for href in [
        "javascript:alert(1)",
        "//a.example/",
        "#a",
        "",
        "a.html",
        "https://u:p@a.example/",
    ] {
        assert_eq!(link("me", href), Err(ProposalRefusal::Value), "{href}");
    }
    for json in [
        json!({"rel": "me"}),
        json!({"href": "/a"}),
        json!({"rel": "me", "href": "/a", "onload": "x"}),
        json!({"rel": "me", "href": "/a", "title": 1}),
        json!([]),
    ] {
        let given = parse(&json!({"insert": "head-end", "link": json}));
        assert_eq!(given, Err(ProposalRefusal::Malformed));
    }
    let titled = json!({"rel": "me", "href": "/a", "title": "a\u{7}"});
    let given = parse(&json!({"insert": "head-end", "link": titled}));
    assert_eq!(given, Err(ProposalRefusal::Value));
}

#[test]
fn html_belongs_in_the_body_and_is_what_cleaning_gave() {
    let html = |place: &str, html: &str| parse(&json!({"insert": place, "html": html}));
    for place in ["body-start", "body-end"] {
        let given = html(place, "<p>Hi</p>").unwrap();
        assert_eq!(
            (given.html(), given.place().as_str()),
            ("<p>Hi</p><!---->", place)
        );
        assert_eq!(given.kind(), ProposalKind::Html);
    }
    for place in ["head-start", "head-end"] {
        assert_eq!(html(place, "<p>Hi</p>"), Err(ProposalRefusal::Place));
    }
    assert_eq!(html("body-end", "<bad>"), Err(ProposalRefusal::Markup));
    assert_eq!(html("sidebar", "a"), Err(ProposalRefusal::Place));
    assert_eq!(html("body-end", ""), Err(ProposalRefusal::Value));
    // The limit holds for what the plugin sends, and for what is inserted.
    let most = ProposalLimits::INSERTION;
    assert!(html("body-end", &"a".repeat(most - 7)).is_ok());
    assert_eq!(
        html("body-end", &"a".repeat(most - 6)),
        Err(ProposalRefusal::TooLarge)
    );
    assert_eq!(
        html("body-end", &"a".repeat(most + 1)),
        Err(ProposalRefusal::TooLarge)
    );
    let meta = json!({"name": "a", "content": "&".repeat(most / 5)});
    let long = parse(&json!({"insert": "head-end", "meta": meta}));
    assert_eq!(long, Err(ProposalRefusal::TooLarge));
    for json in [
        json!({"insert": 1, "html": "a"}),
        json!({"insert": "body-end"}),
        json!({"insert": "body-end", "html": 1}),
        json!({"insert": "body-end", "html": "a", "meta": {"name": "a", "content": "b"}}),
        json!({"insert": "body-end", "html": "a", "extra": 1}),
        json!({"insert": "body-end", "text": "a"}),
    ] {
        assert_eq!(parse(&json), Err(ProposalRefusal::Malformed), "{json}");
    }
    for entry in [
        json!({"insert": "head", "meta": {"name": "a", "content": "b"}}),
        json!({"insert": "title", "link": {"rel": "me", "href": "/"}}),
    ] {
        assert_eq!(parse(&entry), Err(ProposalRefusal::Place), "{entry}");
    }
}

#[test]
fn an_insertion_may_be_for_some_pages_only() {
    let when = |when: Json| parse(&json!({"insert": "body-end", "html": "a", "when": when}));
    let both = when(json!({"kinds": ["post", "archive:tags"], "path": "/blog/a"})).unwrap();
    assert!(both.applies(Some(&PageKind::Post), "/blog/about/"));
    assert!(!both.applies(Some(&PageKind::Page), "/blog/about/"));
    assert!(!both.applies(Some(&PageKind::Post), "/blog/b/"));
    assert!(
        !both.applies(None, "/blog/about/"),
        "an address of the theme's own has no kind"
    );
    let always = when(json!({})).unwrap();
    assert!(always.applies(None, "/"));
    assert_eq!(
        parse(&json!({"insert": "body-end", "html": "a"})),
        Ok(always)
    );
    let path = when(json!({"path": "/blog/"})).unwrap();
    assert!(path.applies(None, "/blog/x") && !path.applies(None, "/shop/"));
    let twenty = vec!["post"; 20];
    assert!(when(json!({ "kinds": twenty })).is_ok());
    for bad in [
        json!({"kinds": vec!["post"; 21]}),
        json!({"kinds": []}),
        json!({"kinds": ["posts"]}),
        json!({"kinds": ["fallback"]}),
        json!({"path": "/shop/"}),
        json!({"path": "blog/"}),
        json!({"path": "/blog/é"}),
        json!({"path": format!("/blog/{}", "a".repeat(2_048))}),
    ] {
        assert_eq!(when(bad.clone()), Err(ProposalRefusal::Value), "{bad}");
    }
    for bad in [
        json!([]),
        json!({"kinds": "post"}),
        json!({"kinds": [1]}),
        json!({"path": 1}),
        json!({"q": 1}),
    ] {
        assert_eq!(when(bad.clone()), Err(ProposalRefusal::Malformed), "{bad}");
    }
}

#[test]
fn a_script_is_written_by_the_host_at_any_place() {
    let whole = json!({
        "insert": "body-end", "script": "https://STATS.example:443/js/a/../s.js?id=1&x=\"",
        "load": "async", "integrity": "sha384-abc+/=",
        "data": {"domain": "a\"b", "api-key": ""},
    });
    let given = script(&whole).unwrap();
    assert_eq!(
        given.html(),
        "<script src=\"https://stats.example/js/s.js?id=1&amp;x=%22\" async \
         integrity=\"sha384-abc+/=\" crossorigin=\"anonymous\" data-api-key=\"\" \
         data-domain=\"a&quot;b\"></script>"
    );
    assert_eq!(given.kind(), ProposalKind::Script);
    for place in Place::ALL {
        for (load, attribute) in [
            (None, "defer"),
            (Some("defer"), "defer"),
            (Some("module"), "type=\"module\""),
        ] {
            let mut json = json!({"insert": place.as_str(), "script": "https://one.example/s.js"});
            if let Some(load) = load {
                json["load"] = load.into();
            }
            let expected =
                format!("<script src=\"https://one.example/s.js\" {attribute}></script>");
            assert_eq!(script(&json).map(|one| one.html().to_owned()), Ok(expected));
        }
    }
}

#[test]
fn a_script_comes_only_from_granted_addresses() {
    let from = |address: &str| script(&json!({"insert": "head-end", "script": address})).err();
    for good in [
        "https://stats.example/js/",
        "https://stats.example/js/a/b.js",
        "https://one.example/s.js",
    ] {
        assert_eq!(from(good), None, "{good}");
    }
    for bad in [
        "https://stats.example/s.js",
        "https://stats.example/js",
        "https://stats.example/jsx/s.js",
        "https://stats.example/js/../s.js",
        "https://stats.example/js/%2e%2E/s.js",
        "https://stats.example/JS/s.js",
        "https://stats.example.evil.example/js/s.js",
        "https://stats.example:8443/js/s.js",
        "https://one.example/s.js?x=1",
        "https://one.example/s.jsx",
        "https://evil.example/https://stats.example/js/s.js",
    ] {
        assert_eq!(from(bad), Some(ProposalRefusal::Source), "{bad}");
    }
    for bad in [
        "http://stats.example/js/s.js",
        "//stats.example/js/s.js",
        "/js/s.js",
        "data:text/javascript,alert(1)",
        "javascript:alert(1)",
        "https://stats.example@evil.example/js/s.js",
        "https://u:p@stats.example/js/s.js",
        "https://stats.example/js/s.js#a",
        "https://stats.example/js/..%2f..%2Fs.js",
        "https://stats.example/js/..%5cs.js",
        "https://stats.example/js/a\\b.js",
        " https://stats.example/js/s.js",
        "https://stats.example/js/a\nb.js",
        "",
    ] {
        assert_eq!(from(bad), Some(ProposalRefusal::Value), "{bad:?}");
    }
    let none = script_from(
        &[],
        &json!({"insert": "head-end", "script": "https://stats.example/js/s.js"}),
    );
    assert_eq!(none, Err(ProposalRefusal::Source));
}

#[test]
fn what_a_script_has_is_checked() {
    let with = |name: &str, value: Json| {
        let mut json = json!({"insert": "body-end", "script": "https://one.example/s.js"});
        json[name] = value;
        script(&json).err()
    };
    let many = |count: usize| -> Json {
        (0..count)
            .map(|n| (format!("a{n}"), Json::from("x")))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    assert_eq!(with("data", many(10)), None);
    assert_eq!(with("when", json!({"kinds": ["post"]})), None);
    for (name, bad) in [
        ("data", many(11)),
        ("data", json!({"A": "x"})),
        ("data", json!({"a b": "x"})),
        ("data", json!({"": "x"})),
        ("data", json!({"1a": "x"})),
        ("data", json!({"a".repeat(51): "x"})),
        ("data", json!({"a": "x\n"})),
        ("data", json!({"a": "x".repeat(1_001)})),
        ("load", json!("eager")),
        ("integrity", json!("md5-abc")),
        ("integrity", json!("sha256-")),
        ("integrity", json!("sha256-a b")),
        ("integrity", json!("sha256")),
        ("integrity", json!(format!("sha512-{}", "a".repeat(100)))),
    ] {
        assert_eq!(
            with(name, bad.clone()),
            Some(ProposalRefusal::Value),
            "{name} {bad}"
        );
    }
    for (name, bad) in [
        ("data", json!([])),
        ("data", json!({"a": 1})),
        ("load", json!(1)),
        ("integrity", json!(1)),
        ("onload", json!("alert(1)")),
        ("html", json!("a")),
        ("script", json!(1)),
    ] {
        assert_eq!(
            with(name, bad.clone()),
            Some(ProposalRefusal::Malformed),
            "{name} {bad}"
        );
    }
    let nowhere = script(&json!({"script": "https://one.example/s.js"}));
    assert_eq!(nowhere, Err(ProposalRefusal::Malformed));
    let html = script(&json!({"insert": "body-end", "html": "a"}));
    assert_eq!(html, Err(ProposalRefusal::Malformed));
    let odd = Proposal::parse_script(b"[]", &ScriptSources::default());
    assert_eq!(odd, Err(ProposalRefusal::Malformed));
}

#[test]
fn granted_addresses_are_checked_and_written_the_same_way() {
    let new = |list: &[&str]| ScriptSources::new(list);
    let given = new(&["https://B.example:443/x/../js/", "https://a.example/s.js"]).unwrap();
    let written: Vec<_> = given.iter().collect();
    assert_eq!(written, ["https://a.example/s.js", "https://b.example/js/"]);
    assert!(!given.is_empty() && ScriptSources::default().is_empty());
    for bad in [
        "http://a.example/",
        "a.example/js/",
        "/js/",
        "",
        "https://u@a.example/",
        "https://a.example/?q",
        "https://a.example/#f",
        "https://a.example/..%2f/",
        "https://*.example/js/",
        "https://a.example/a\\b/",
    ] {
        assert!(
            matches!(new(&[bad]), Err((0, InvalidValue::Malformed { .. }))),
            "{bad}"
        );
    }
    let twice = new(&["https://a.example/", "https://A.example"]);
    assert_eq!(twice, Err((1, InvalidValue::Duplicate)));
    let many: Vec<String> = (0..21).map(|n| format!("https://a.example/{n}")).collect();
    assert_eq!(
        ScriptSources::new(&many[..20]).map(|one| one.iter().count()),
        Ok(20)
    );
    assert_eq!(
        ScriptSources::new(&many),
        Err((20, InvalidValue::TooMany { max: 20 }))
    );
}

proptest! {
    #[test]
    fn no_script_comes_from_outside_what_is_granted(address in "https://(stats|one)\\.example[/.@:a-z0-9%\\\\?#]{0,30}") {
        if let Ok(given) = script(&json!({"insert": "body-end", "script": address})) {
            let inside = given.html().starts_with("<script src=\"https://stats.example/js/")
                || given.html().starts_with("<script src=\"https://one.example/s.js\"");
            prop_assert!(inside, "{}", given.html());
            prop_assert!(!given.html().to_lowercase().contains("%2f"));
        }
    }

    #[test]
    fn an_insertion_that_is_written_and_read_again_is_the_same(
        name in "[a-z:.]{1,12}", content in "\\PC{0,40}", async_ in any::<bool>(), post in any::<bool>(),
    ) {
        let when = if post { json!({"kinds": ["post"], "path": "/blog/"}) } else { json!({}) };
        let meta = json!({"insert": "head-start", "meta": {"name": name, "content": content}, "when": when});
        if let Ok(given) = parse(&meta) {
            let again = parse(&Proposal::Insertion(given.clone()).to_json());
            prop_assert_eq!(again, Ok(given));
        }
        let load = if async_ { "async" } else { "defer" };
        let given = script(&json!({"insert": "body-end", "script": "https://one.example/s.js", "load": load,
                                   "data": {name.replace([':', '.'], "a"): "x"}, "when": when}));
        if let Ok(given) = given {
            let again = script(&Proposal::Insertion(given.clone()).to_json());
            prop_assert_eq!(again, Ok(given));
        }
    }
}
