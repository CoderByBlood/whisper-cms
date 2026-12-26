//! Contract tests of statuses, redirects, and headers that plugins propose
//! (specs/026-plugin-response-proposals data-model.md, contracts/host-interface.md, research R8, R9).

use std::collections::BTreeSet;

use domain::configuration::BaseAddress;
use domain::proposal::{
    AddedHeader, Detour, ErrorStatus, Joining, Proposal, ProposalLimits, ProposalRefusal,
    ProposalRules, ScriptSources,
};
use proptest::prelude::*;
use serde_json::{Value as Json, json};

fn parse_at(base: &str, path: &str, made: bool, json: &Json) -> Result<Proposal, ProposalRefusal> {
    let base = BaseAddress::parse(base).map_err(|_| ProposalRefusal::Malformed)?;
    let rules = ProposalRules {
        base: &base,
        path,
        made,
    };
    Proposal::parse(json.to_string().as_bytes(), &rules, |html| {
        Some(html.to_owned())
    })
}

fn parse(json: &Json) -> Result<Proposal, ProposalRefusal> {
    parse_at("https://example.com/", "/old/", false, json)
}

#[expect(
    clippy::panic,
    reason = "a helper of tests: any other proposal fails the test"
)]
fn header(name: &str, value: &str) -> Result<AddedHeader, ProposalRefusal> {
    match parse(&json!({"header": [name, value]}))? {
        Proposal::Header(header) => Ok(header),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_status_is_an_error_of_the_list() {
    let listed: Vec<u16> = ErrorStatus::all().map(ErrorStatus::get).collect();
    assert_eq!(listed, [403, 404, 410, 451, 503]);
    for status in 0..700_u16 {
        let expected = ErrorStatus::new(status)
            .map(|status| Proposal::Detour(Detour::Status(status)))
            .ok_or(ProposalRefusal::Status);
        assert_eq!(expected.is_ok(), listed.contains(&status));
        assert_eq!(parse(&json!({ "status": status })), expected);
    }
    assert_eq!(
        parse(&json!({"status": 70_000})),
        Err(ProposalRefusal::Status)
    );
    assert_eq!(
        parse(&json!({"status": "410"})),
        Err(ProposalRefusal::Malformed)
    );
}

#[test]
fn a_redirect_leads_to_another_address_of_the_site() {
    for (to, permanent) in [
        ("/new/", false),
        ("/new/?q=a%20b#there", true),
        ("/", false),
    ] {
        let given = parse(&json!({"redirect": to, "permanent": permanent}));
        let Ok(Proposal::Detour(Detour::Redirect {
            to: led,
            permanent: good,
        })) = given
        else {
            panic!("{to}: {given:?}")
        };
        assert_eq!((led.as_str(), good), (to, permanent));
    }
    let without = parse(&json!({"redirect": "/new/"}));
    assert!(matches!(
        without,
        Ok(Proposal::Detour(Detour::Redirect {
            permanent: false,
            ..
        }))
    ));
}

#[test]
fn a_redirect_elsewhere_or_to_the_same_address_is_refused() {
    let elsewhere = [
        "https://example.org/",
        "https://example.com/new/",
        "//example.org/",
        "/\\example.org/",
        "\\\\example.org",
        "new/",
        "",
        "/a/../../b/",
        "/a/%2e%2E/b/",
        "/a//b/",
        "/new/\r\nSet-Cookie: a=b",
        "/new page/",
        "/old/",
        "/old",
        "/OLD/",
        "/%6Fld/?again",
        "javascript:alert(1)",
    ];
    for to in elsewhere {
        let given = parse(&json!({ "redirect": to }));
        assert_eq!(given, Err(ProposalRefusal::Address), "{to:?}");
    }
    let long = format!("/{}/", "a".repeat(2_048));
    assert_eq!(
        parse(&json!({ "redirect": long })),
        Err(ProposalRefusal::Address)
    );
    // A site below a path has only what is below it.
    let below = |to: &str| {
        parse_at(
            "https://example.com/blog/",
            "/blog/old/",
            false,
            &json!({ "redirect": to }),
        )
    };
    assert!(below("/blog/new/").is_ok());
    assert_eq!(below("/shop/"), Err(ProposalRefusal::Address));
    assert_eq!(below("/blog/../shop/"), Err(ProposalRefusal::Address));
    assert_eq!(below("/blog/old"), Err(ProposalRefusal::Address));
    // Of an address that names nothing, every address of the site is another.
    let odd = parse_at(
        "https://example.com/",
        "/%zz",
        false,
        &json!({"redirect": "/new/"}),
    );
    assert!(odd.is_ok());
}

#[test]
fn a_status_or_redirect_is_too_late_when_the_page_is_made() {
    let late = |json: &Json| parse_at("https://example.com/", "/", true, json);
    for json in [
        json!({"status": 410}),
        json!({"redirect": "/new/"}),
        json!({"status": 200}),
    ] {
        assert_eq!(late(&json), Err(ProposalRefusal::TooLate));
    }
    assert!(late(&json!({"header": ["vary", "Accept"]})).is_ok());
    assert!(late(&json!({"insert": "body-end", "html": "<p>x</p>"})).is_ok());
}

/// The rules of an entry are in `proposal_menus`.
#[test]
fn an_entry_of_a_menu_is_too_late_too_unless_it_is_malformed() {
    let base = "https://example.com/";
    let entry = json!({"label": "Shop", "address": "/shop/"});
    let shop = json!({"menu": "primary", "at": "end", "entry": entry});
    let asked = |made, json: &Json| parse_at(base, "/", made, json);
    assert!(matches!(asked(false, &shop), Ok(Proposal::Menu(_))));
    assert_eq!(asked(true, &shop), Err(ProposalRefusal::TooLate));
    let malformed = json!({"menu": "primary"});
    assert_eq!(asked(true, &malformed), Err(ProposalRefusal::Malformed));
}

#[test]
fn a_header_is_of_the_list_and_joins_as_documented() {
    let expected = [
        ("Cache-Control", "public, max-age=600", Joining::Fallback),
        ("Content-Language", "en", Joining::Once),
        (
            "Content-Security-Policy",
            "script-src 'self'; ",
            Joining::Beside,
        ),
        ("Cross-Origin-Opener-Policy", "same-origin", Joining::Once),
        (
            "Link",
            "</a.woff2>; rel=preload; as=font; crossorigin",
            Joining::Beside,
        ),
        ("Permissions-Policy", "camera=()", Joining::Once),
        ("Referrer-Policy", "no-referrer, same-origin", Joining::Once),
        ("Retry-After", "120", Joining::Once),
        ("Vary", "Accept-Language", Joining::Beside),
        ("X-Robots-Tag", "noindex", Joining::Once),
    ];
    for (name, value, joining) in expected {
        let given = header(name, value).unwrap();
        assert_eq!(given.name(), name.to_ascii_lowercase());
        assert_eq!(
            (given.value(), given.joining()),
            (value.trim(), joining),
            "{name}"
        );
    }
    let names: Vec<_> = expected
        .iter()
        .map(|(name, ..)| name.to_ascii_lowercase())
        .collect();
    assert_eq!(AddedHeader::names().collect::<Vec<_>>(), names);
    for name in [
        "Set-Cookie",
        "Server",
        "Content-Length",
        "Connection",
        "ETag",
        "Location",
        "",
    ] {
        assert_eq!(header(name, "a"), Err(ProposalRefusal::Header), "{name}");
    }
    for value in ["", "a\r\nSet-Cookie: a=b", "é", "\u{0}"] {
        assert_eq!(
            header("x-robots-tag", value),
            Err(ProposalRefusal::Value),
            "{value:?}"
        );
    }
    assert_eq!(
        header("cache-control", "forever"),
        Err(ProposalRefusal::Value)
    );
}

#[test]
fn a_content_policy_has_only_listed_directives_and_is_one_policy() {
    for good in [
        "default-src 'self'",
        "Script-Src 'self' https://a.example; img-src *; upgrade-insecure-requests;",
        "sandbox allow-scripts;; trusted-types default; require-trusted-types-for 'script'",
    ] {
        assert!(header("content-security-policy", good).is_ok(), "{good}");
    }
    for bad in [
        "default-src 'self'; report-uri https://a.example/",
        "report-to group",
        "REPORT-URI /x",
        "default-src 'self', script-src *",
        "img-src *; unknown-src *",
        ";",
        " ; ;",
    ] {
        let given = header("content-security-policy", bad);
        assert_eq!(given, Err(ProposalRefusal::Value), "{bad}");
    }
}

#[test]
fn a_link_has_one_address_and_one_listed_relation() {
    for good in [
        "</feed.xml>; rel=alternate; type=\"application/rss+xml\"; title=\"All posts\"",
        "<https://cdn.example/>; rel=\"preconnect\"; crossorigin=anonymous",
        "<https://cdn.example/a.js>; REL=Preload; as=script; fetchpriority=high; media=print",
        "</de/>; rel=alternate; hreflang=de",
        "</a.css>; rel=prefetch; integrity=sha384-abc/+=",
        "<https://dns.example/> ; rel=dns-prefetch",
    ] {
        assert!(header("link", good).is_ok(), "{good}");
    }
    for bad in [
        "stylesheet",
        "modulepreload",
        "icon",
        "\"preload stylesheet\"",
        "",
        "\"\"",
    ] {
        let given = header("link", &format!("</a>; rel={bad}"));
        let expected = if bad.is_empty() {
            ProposalRefusal::Value
        } else {
            ProposalRefusal::Entry
        };
        assert_eq!(given, Err(expected), "{bad}");
    }
    for bad in [
        "</a>",
        "</a>; rel",
        "/a; rel=preload",
        "</a; rel=preload",
        "</a>x; rel=preload",
        "</a>; rel=preload, </b.css>; rel=stylesheet",
        "</a>; rel=preload; rel=stylesheet",
        "</a>; rel=preload; as=font; AS=style",
        "</a>; rel=preload; anchor=\"#b\"",
        "</a>; rel=preload; title=\"a",
        "</a>; rel=preload; title=\"a\\\"b\"",
        "</a>; rel=preload; title=a b",
        "</a>; rel=preload;",
        "</a b>; rel=preload",
        "<//a.example/>; rel=preload",
        "<http://a.example/>; rel=preload",
        "<https://u:p@a.example/>; rel=preload",
        "<data:text/css,x>; rel=preload",
        "<#a>; rel=preload",
        "<>; rel=preload",
    ] {
        assert_eq!(header("link", bad), Err(ProposalRefusal::Value), "{bad}");
    }
}

#[test]
fn a_referrer_policy_does_not_weaken_what_browsers_do() {
    for bad in [
        "unsafe-url",
        "no-referrer-when-downgrade",
        "same-origin, Unsafe-URL",
        "x",
        ",",
    ] {
        assert_eq!(
            header("referrer-policy", bad),
            Err(ProposalRefusal::Value),
            "{bad}"
        );
    }
}

#[test]
fn what_is_no_proposal_is_malformed() {
    let malformed = [
        json!({}),
        json!([]),
        json!(null),
        json!({"status": 410, "redirect": "/a/"}),
        json!({"status": 410, "permanent": true}),
        json!({"redirect": 1}),
        json!({"redirect": "/a/", "permanent": "yes"}),
        json!({"header": "vary"}),
        json!({"header": ["vary"]}),
        json!({"header": ["vary", 1]}),
        json!({"header": ["vary", "a", "b"]}),
        json!({"header": ["vary", "a"], "when": {}}),
        json!({"cookie": "a=b"}),
        json!({"insert": "body-end", "script": "https://a.example/s.js"}),
    ];
    for json in malformed {
        assert_eq!(parse(&json), Err(ProposalRefusal::Malformed), "{json}");
    }
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let rules = ProposalRules {
        base: &base,
        path: "/",
        made: false,
    };
    let raw = |bytes: &[u8]| Proposal::parse(bytes, &rules, |_| None);
    assert_eq!(raw(b"{"), Err(ProposalRefusal::Malformed));
    assert_eq!(
        raw(b"{\"status\":410}\xff"),
        Err(ProposalRefusal::Malformed)
    );
    let long = vec![b' '; ProposalLimits::BYTES + 1];
    assert_eq!(raw(&long), Err(ProposalRefusal::TooLarge));
    assert_eq!(
        Proposal::parse_script(&long, &ScriptSources::default()),
        Err(ProposalRefusal::TooLarge)
    );
}

#[test]
fn every_refusal_has_a_number_a_name_and_a_reason() {
    let numbers: Vec<i32> = ProposalRefusal::ALL
        .iter()
        .map(|one| one.number())
        .collect();
    assert_eq!(numbers, (1..=12).collect::<Vec<_>>());
    let names: Vec<_> = ProposalRefusal::ALL
        .iter()
        .map(|one| one.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "malformed",
            "too-many",
            "too-large",
            "too-late",
            "status",
            "address",
            "header",
            "value",
            "place",
            "entry",
            "markup",
            "source"
        ]
    );
    let texts: BTreeSet<_> = ProposalRefusal::ALL
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(texts.len(), 12);
}

fn detours() -> impl Strategy<Value = Json> {
    prop_oneof![
        prop::sample::select(vec![403, 404, 410, 451, 503])
            .prop_map(|one| json!({ "status": one })),
        ("/[a-z]{1,9}/(\\?[a-z=&]{0,9})?", any::<bool>())
            .prop_map(|(to, permanent)| json!({"redirect": to, "permanent": permanent})),
        ("[ -~]{1,40}").prop_map(|value| json!({"header": ["x-robots-tag", value]})),
    ]
}

proptest! {
    #[test]
    fn a_proposal_that_is_written_and_read_again_is_the_same(json in detours()) {
        if let Ok(proposal) = parse(&json) {
            prop_assert_eq!(parse(&proposal.to_json()), Ok(proposal));
        }
    }

    #[test]
    fn no_header_has_a_line_break_or_a_name_that_is_not_listed(name in "\\PC{0,20}", value in any::<String>()) {
        if let Ok(header) = header(&name, &value) {
            prop_assert!(AddedHeader::names().any(|one| one == header.name()));
            prop_assert!(header.value().bytes().all(|byte| byte.is_ascii_graphic() || byte == b' '));
        }
    }
}
