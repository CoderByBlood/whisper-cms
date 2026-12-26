//! Contract tests of what a theme accepts, and of what becomes of a proposal
//! (specs/026-plugin-response-proposals data-model.md, contracts/configuration.md).

use std::collections::BTreeSet;

use domain::configuration::BaseAddress;
use domain::feed::FeedPlace;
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
        (
            json!({"menu": "primary", "at": "end", "entry": {"label": "Shop", "address": "/shop/"}}),
            vec![Rule::Menus],
            Kind::Menu,
            "menu primary",
        ),
        (
            json!({"widget": "offers", "html": "a"}),
            vec![Rule::Widgets],
            Kind::Widget,
            "widget offers",
        ),
    ]
}

#[test]
fn a_theme_that_says_nothing_accepts_everything() {
    let rules = AcceptanceRules::default();
    for (json, _, kind, label) in all() {
        let given = proposal(&json);
        assert!(
            rules.accepts(&given, false) && rules.accepts(&given, true),
            "{json}"
        );
        assert_eq!((given.kind(), given.label().as_str()), (kind, label));
    }
    assert!(!rules.never_anything() && !rules.never_scripts());
    assert_eq!(
        (rules.refused().count(), rules.refused_in_feeds().count()),
        (0, 0)
    );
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
            "body_end",
            "menus",
            "widgets"
        ]
    );
    for rule in AcceptanceRule::ALL {
        assert_eq!(AcceptanceRule::of_key(rule.key()), Some(*rule));
        let rules = AcceptanceRules::refusing([*rule]);
        assert_eq!(rules.refused().collect::<Vec<_>>(), [*rule]);
        for (json, needed, ..) in all() {
            assert_eq!(
                rules.accepts(&proposal(&json), false),
                !needed.contains(rule),
                "{json} {rule:?}"
            );
        }
    }
    assert_eq!(AcceptanceRule::of_key("cookies"), None);
}

/// Every kind of proposal for a feed, with the rule that it needs.
fn of_feeds() -> [(Json, AcceptanceRule); 8] {
    let at = |place| AcceptanceRule::Place(Place::Feed(place));
    [
        (json!({"status": 410}), AcceptanceRule::Status),
        (json!({"redirect": "/a/"}), AcceptanceRule::Redirect),
        (json!({"header": ["vary", "a"]}), AcceptanceRule::Headers),
        (
            json!({"header": ["content-security-policy", "img-src *"]}),
            AcceptanceRule::ContentPolicy,
        ),
        (
            json!({"insert": "feed", "element": "ttl", "text": "60"}),
            at(FeedPlace::Feed),
        ),
        (
            json!({"insert": "entry", "element": "category", "text": "a"}),
            at(FeedPlace::Entry),
        ),
        (
            json!({"insert": "entry-text-start", "html": "a"}),
            at(FeedPlace::EntryTextStart),
        ),
        (
            json!({"insert": "entry-text-end", "html": "a"}),
            at(FeedPlace::EntryTextEnd),
        ),
    ]
}

#[test]
fn each_rule_for_feeds_refuses_exactly_what_needs_it() {
    let keys: Vec<_> = AcceptanceRule::FEEDS
        .iter()
        .map(|rule| rule.key())
        .collect();
    assert_eq!(
        keys,
        [
            "status",
            "redirect",
            "headers",
            "content_policy",
            "feed",
            "entry",
            "entry_text_start",
            "entry_text_end"
        ]
    );
    for rule in AcceptanceRule::FEEDS {
        assert_eq!(AcceptanceRule::of_feed_key(rule.key()), Some(*rule));
        let rules = AcceptanceRules::default().with_feeds([(*rule, false)]);
        assert_eq!(rules.of_feeds().collect::<Vec<_>>(), [(*rule, false)]);
        assert_eq!(rules.refused_in_feeds().collect::<Vec<_>>(), [*rule]);
        for (json, needed) in of_feeds() {
            let given = proposal(&json);
            assert_eq!(
                rules.accepts(&given, true),
                needed != *rule,
                "{json} {rule:?}"
            );
            // What is said about feeds changes nothing for pages.
            assert!(rules.accepts(&given, false), "{json} {rule:?}");
        }
    }
    for key in ["scripts", "head_end", "menus", "widgets", "a"] {
        assert_eq!(AcceptanceRule::of_feed_key(key), None);
    }
    assert_eq!(AcceptanceRule::of_key("entry"), None);
}

#[test]
fn what_is_not_said_about_feeds_is_as_for_pages() {
    let strict = AcceptanceRules::refusing(AcceptanceRule::ALL.iter().copied());
    let refused: Vec<_> = strict.refused_in_feeds().map(AcceptanceRule::key).collect();
    assert_eq!(refused, ["status", "redirect", "headers", "content_policy"]);
    assert!(!strict.never_anything(), "feeds have places of their own");
    let some = strict.clone().with_feeds([(AcceptanceRule::Status, true)]);
    let gone = proposal(&json!({"status": 410}));
    assert!(some.accepts(&gone, true) && !some.accepts(&gone, false));
    let all = AcceptanceRule::FEEDS.iter().map(|rule| (*rule, false));
    assert!(strict.with_feeds(all).never_anything());
}

#[test]
fn a_child_can_say_otherwise_about_menus_and_widgets() {
    let entries = AcceptanceRules::accepts_entries;
    let widgets = AcceptanceRules::accepts_widgets;
    child_says(AcceptanceRule::Menus, entries, widgets);
    child_says(AcceptanceRule::Widgets, widgets, entries);
}

/// What a child and its parent say of `rule` decides what `accepts` tells, and nothing of the `other`.
fn child_says(
    rule: AcceptanceRule,
    accepted: fn(&AcceptanceRules) -> bool,
    other: fn(&AcceptanceRules) -> bool,
) {
    let said = |accepts| AcceptanceRules::saying([(rule, accepts)]);
    let nothing = AcceptanceRules::default();
    for (child, parent, accepts) in [
        (&nothing, &nothing, true),
        (&nothing, &said(false), false),
        (&said(true), &said(false), true),
        (&said(false), &said(true), false),
    ] {
        let both = child.over(parent);
        assert_eq!(accepted(&both), accepts, "{child:?} {parent:?}");
        assert!(other(&both));
    }
    // They are for pages alone, whatever is said about feeds.
    assert_eq!(said(false).refused_in_feeds().count(), 0);
}

#[test]
fn it_is_known_what_a_theme_never_accepts() {
    let places = Place::ALL.iter().map(|place| AcceptanceRule::Place(*place));
    let no_place = AcceptanceRules::refusing(places);
    assert!(no_place.never_scripts() && !no_place.never_anything());
    let no_script = AcceptanceRules::refusing([AcceptanceRule::Scripts]);
    assert!(no_script.never_scripts() && !no_script.never_anything());
    let places = AcceptanceRule::FEEDS.iter().map(|rule| (*rule, false));
    let nothing = AcceptanceRules::refusing(AcceptanceRule::ALL.iter().copied());
    let nothing = nothing.with_feeds(places.clone());
    assert!(nothing.never_scripts() && nothing.never_anything());
    let but_scripts = AcceptanceRule::ALL
        .iter()
        .copied()
        .filter(|one| *one != AcceptanceRule::Scripts);
    assert!(
        AcceptanceRules::refusing(but_scripts)
            .with_feeds(places)
            .never_anything(),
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
            "element", "header", "html", "link", "menu", "meta", "redirect", "script", "status",
            "widget"
        ])
    );
    let places: Vec<_> = Place::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(places, ["head-start", "head-end", "body-start", "body-end"]);
}
