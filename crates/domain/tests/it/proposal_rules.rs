//! Contract tests of what a theme accepts, and of what becomes of a proposal
//! (specs/026-plugin-response-proposals data-model.md, contracts/configuration.md).

use std::collections::BTreeSet;

use domain::configuration::BaseAddress;
use domain::proposal::{
    AcceptanceRule, AcceptanceRules, Decision, Place, Proposal, ProposalKind, ProposalRules,
    ScriptSources,
};
use serde_json::{Value as Json, json};

#[expect(
    clippy::unwrap_used,
    reason = "a helper of tests: its proposals are valid"
)]
fn proposal(json: &Json) -> Proposal {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let rules = ProposalRules {
        base: &base,
        path: "/",
        made: false,
    };
    let sources = ScriptSources::new(&["https://a.example/"]).unwrap();
    let bytes = json.to_string();
    if json.get("script").is_some() {
        Proposal::parse_script(bytes.as_bytes(), &sources)
    } else {
        Proposal::parse(bytes.as_bytes(), &rules, |html| Some(html.to_owned()))
    }
    .unwrap()
}

#[test]
fn what_is_optional_is_written_again_as_it_was_read() {
    let when = json!({"kinds": ["post"], "path": "/a/"});
    let link = json!({"rel": "alternate", "href": "/de/", "hreflang": "de", "title": "Deutsch"});
    let script = "https://a.example/s.js";
    for json in [
        json!({"redirect": "/a/", "permanent": true}),
        json!({"insert": "head-end", "meta": {"property": "og:title", "content": "a"}}),
        json!({"insert": "head-end", "link": link}),
        json!({"insert": "body-end", "html": "a", "when": when}),
        json!({"insert": "body-end", "script": script, "load": "async", "data": {"a": "b"}}),
        json!({"insert": "head-end", "script": script, "load": "module"}),
    ] {
        assert_eq!(proposal(&json).to_json(), json);
    }
}

#[test]
fn a_script_of_a_test_needs_an_address() {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let rules = ProposalRules {
        base: &base,
        path: "/",
        made: false,
    };
    for script in [json!("s.js"), json!(1)] {
        let json = json!({"insert": "body-end", "script": script});
        let read = Proposal::of_a_test(&json, &rules, |html| Some(html.to_owned()));
        assert!(read.is_err(), "{script}");
    }
}

/// Every kind of proposal, with the rules that it needs, its kind, and its label.
fn all() -> Vec<(Json, Vec<AcceptanceRule>, ProposalKind, &'static str)> {
    use AcceptanceRule as Rule;
    use ProposalKind as Kind;
    let script = "https://a.example/s.js";
    vec![
        (
            json!({"status": 410}),
            vec![Rule::Status],
            Kind::Status,
            "status",
        ),
        (
            json!({"redirect": "/a/"}),
            vec![Rule::Redirect],
            Kind::Redirect,
            "redirect",
        ),
        (
            json!({"header": ["vary", "a"]}),
            vec![Rule::Headers],
            Kind::Header,
            "header vary",
        ),
        (
            json!({"header": ["content-security-policy", "img-src *"]}),
            vec![Rule::ContentPolicy],
            Kind::Header,
            "header content-security-policy",
        ),
        (
            json!({"insert": "head-start", "meta": {"name": "a", "content": "b"}}),
            vec![Rule::Place(Place::HeadStart)],
            Kind::Meta,
            "meta head-start",
        ),
        (
            json!({"insert": "head-end", "link": {"rel": "me", "href": "/"}}),
            vec![Rule::Place(Place::HeadEnd)],
            Kind::Link,
            "link head-end",
        ),
        (
            json!({"insert": "body-start", "html": "a"}),
            vec![Rule::Place(Place::BodyStart)],
            Kind::Html,
            "html body-start",
        ),
        (
            json!({"insert": "body-end", "script": script}),
            vec![Rule::Scripts, Rule::Place(Place::BodyEnd)],
            Kind::Script,
            "script body-end",
        ),
    ]
}

#[test]
fn a_theme_that_says_nothing_accepts_everything() {
    let rules = AcceptanceRules::default();
    for (json, _, kind, label) in all() {
        let given = proposal(&json);
        assert!(rules.accepts(&given), "{json}");
        assert_eq!((given.kind(), given.label().as_str()), (kind, label));
    }
    assert!(!rules.never_anything() && !rules.never_scripts());
    assert_eq!(rules.refused().count(), 0);
}

#[test]
fn each_rule_refuses_exactly_what_needs_it() {
    let keys: Vec<_> = AcceptanceRule::ALL.iter().map(|rule| rule.key()).collect();
    assert_eq!(
        keys,
        [
            "status",
            "redirect",
            "headers",
            "content_policy",
            "scripts",
            "head_start",
            "head_end",
            "body_start",
            "body_end"
        ]
    );
    for rule in AcceptanceRule::ALL {
        assert_eq!(AcceptanceRule::of_key(rule.key()), Some(*rule));
        let rules = AcceptanceRules::refusing([*rule]);
        assert_eq!(rules.refused().collect::<Vec<_>>(), [*rule]);
        for (json, needed, ..) in all() {
            assert_eq!(
                rules.accepts(&proposal(&json)),
                !needed.contains(rule),
                "{json} {rule:?}"
            );
        }
    }
    assert_eq!(AcceptanceRule::of_key("cookies"), None);
}

#[test]
fn it_is_known_what_a_theme_never_accepts() {
    let places = Place::ALL.iter().map(|place| AcceptanceRule::Place(*place));
    let no_place = AcceptanceRules::refusing(places);
    assert!(no_place.never_scripts() && !no_place.never_anything());
    let no_script = AcceptanceRules::refusing([AcceptanceRule::Scripts]);
    assert!(no_script.never_scripts() && !no_script.never_anything());
    let nothing = AcceptanceRules::refusing(AcceptanceRule::ALL.iter().copied());
    assert!(nothing.never_scripts() && nothing.never_anything());
    let but_scripts = AcceptanceRule::ALL
        .iter()
        .copied()
        .filter(|one| *one != AcceptanceRule::Scripts);
    assert!(
        AcceptanceRules::refusing(but_scripts).never_anything(),
        "a script needs a place"
    );
}

#[test]
fn names_are_those_of_the_contracts() {
    let decisions: Vec<_> = Decision::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(
        decisions,
        [
            "applied",
            "discarded",
            "conflict",
            "no-place",
            "not-here",
            "too-large",
            "no-theme"
        ]
    );
    let kinds: BTreeSet<_> = ProposalKind::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(
        kinds,
        BTreeSet::from([
            "header", "html", "link", "meta", "redirect", "script", "status"
        ])
    );
    let places: Vec<_> = Place::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(places, ["head-start", "head-end", "body-start", "body-end"]);
}
