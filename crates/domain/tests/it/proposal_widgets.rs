//! Contract tests of the widgets that plugins give (specs/035-theme-regions-widgets
//! contracts/host-interface.md, data-model.md).

use domain::configuration::BaseAddress;
use domain::html::has_identifiers;
use domain::proposal::{Proposal, ProposalLimits, ProposalRefusal, ProposalRules, WidgetProposal};
use domain::theme::PageKind;
use domain::widget::{Title, WidgetName};
use proptest::prelude::*;
use serde_json::{Value as Json, json};

/// What becomes of `json`, before or after the page is `made`. HTML with `<script` is not permitted, and
/// that with `<b>` gets longer when it is cleaned.
fn parse_when(made: bool, json: &Json) -> Result<Proposal, ProposalRefusal> {
    let base =
        BaseAddress::parse("https://example.com/").map_err(|_| ProposalRefusal::Malformed)?;
    let rules = ProposalRules {
        base: &base,
        path: "/",
        made,
    };
    let clean = |html: &str| (!html.contains("<script")).then(|| html.replace("<b>", "<b></b>"));
    Proposal::parse(json.to_string().as_bytes(), &rules, clean)
}

fn parse(json: &Json) -> Result<Proposal, ProposalRefusal> {
    parse_when(false, json)
}

#[expect(
    clippy::panic,
    reason = "a helper of tests: anything else fails the test"
)]
fn widget(json: &Json) -> WidgetProposal {
    match parse(json) {
        Ok(Proposal::Widget(widget)) => widget,
        other => panic!("{json}: {other:?}"),
    }
}

#[test]
fn a_widget_is_read_and_written_again() {
    let json = json!({
        "widget": "offers",
        "title": "Offers of the week",
        "html": "<ul><li>Rope</li></ul>",
        "when": {"kinds": ["home"], "path": "/shop/"},
    });
    let given = widget(&json);
    assert_eq!(given.name().as_str(), "offers");
    assert_eq!(given.title().map(Title::as_str), Some("Offers of the week"));
    assert_eq!(given.html().as_str(), "<ul><li>Rope</li></ul>");
    assert!(given.applies(Some(&PageKind::Home), "/shop/a/"));
    assert!(!given.applies(Some(&PageKind::Home), "/") && !given.applies(None, "/shop/"));
    let given = Proposal::Widget(given);
    assert_eq!(given.label(), "widget offers");
    assert_eq!(given.to_json(), json);
    let plain = widget(&json!({"widget": "offers", "html": "<b>a"}));
    assert_eq!((plain.title(), plain.html().as_str()), (None, "<b></b>a"));
    assert!(plain.applies(None, "/"));
    // Nothing to show is no mistake.
    assert_eq!(
        widget(&json!({"widget": "offers", "html": ""}))
            .html()
            .as_str(),
        ""
    );
}

/// Every row of *Refusal* that does not need the plugin or its other proposals.
#[test]
fn what_breaks_a_rule_is_refused_with_its_reason() {
    use ProposalRefusal::{Malformed, Markup, TooLarge, Value};
    let with = |changes: Json| {
        let mut json = json!({"widget": "offers", "html": "a"});
        for (name, value) in changes.as_object().into_iter().flatten() {
            json[name] = value.clone();
        }
        json
    };
    let most = ProposalLimits::INSERTION;
    let grows = format!("<b>{}", "a".repeat(most - 3));
    for (json, reason) in [
        (json!({"widget": "offers"}), Malformed),
        (with(json!({"widget": 1})), Malformed),
        (with(json!({"html": 1})), Malformed),
        (with(json!({"title": 1})), Malformed),
        (with(json!({"title": null})), Malformed),
        (with(json!({"when": 1})), Malformed),
        (with(json!({"place": "sidebar"})), Malformed),
        (with(json!({"widget": "Offers"})), Value),
        (with(json!({"widget": "acme/shop:offers"})), Value),
        (with(json!({"title": ""})), Value),
        (with(json!({"title": "a\nb"})), Value),
        (with(json!({"title": "a".repeat(201)})), Value),
        (with(json!({"when": {"path": "shop"}})), Value),
        (with(json!({"html": "<script>1</script>"})), Markup),
        (with(json!({"html": "<p id=\"main\">a</p>"})), Markup),
        (with(json!({"html": "a".repeat(most + 1)})), TooLarge),
        (with(json!({"html": grows})), TooLarge),
    ] {
        assert_eq!(parse(&json), Err(reason), "{json:.200}");
    }
    assert!(parse(&with(json!({"html": "a".repeat(most)}))).is_ok());
}

#[test]
fn a_widget_is_possible_only_before_the_page_is_made() {
    let late = Err(ProposalRefusal::TooLate);
    assert_eq!(
        parse_when(true, &json!({"widget": "offers", "html": "a"})),
        late
    );
    assert_eq!(
        parse_when(true, &json!({"widget": "Offers", "html": "a"})),
        late
    );
    let malformed = Err(ProposalRefusal::Malformed);
    assert_eq!(parse_when(true, &json!({"widget": "offers"})), malformed);
}

/// Any JSON, with the names and values of proposals more often than others.
fn hostile() -> impl Strategy<Value = Json> {
    let names = || {
        prop::sample::select(vec![
            "widget", "title", "html", "when", "kinds", "path", "insert", "x",
        ])
    };
    let leaf = prop_oneof![
        Just(Json::Null),
        any::<i64>().prop_map(Json::from),
        ".{0,12}".prop_map(Json::from),
        prop::sample::select(vec![
            "offers",
            "home",
            "/a/",
            "<p id=\"a\">b</p>",
            "<p>b</p>"
        ])
        .prop_map(Json::from),
    ];
    leaf.prop_recursive(7, 48, 4, move |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Json::from),
            prop::collection::btree_map(names().prop_map(str::to_owned), inner, 0..6)
                .prop_map(|fields| fields.into_iter().collect()),
        ]
    })
}

proptest! {
    #[test]
    fn whatever_is_taken_keeps_to_the_rules(any in hostile(), html in hostile(), title in hostile()) {
        for json in [
            any.clone(),
            json!({"widget": any, "html": html}),
            json!({"widget": "offers", "html": html, "title": title}),
            json!({"widget": "offers", "html": "a", "title": title, "when": any}),
        ] {
            if let Ok(Proposal::Widget(widget)) = parse(&json) {
                prop_assert!(WidgetName::new(widget.name().as_str()).is_ok());
                prop_assert!(widget.title().is_none_or(|title| Title::new(title.as_str()).is_ok()));
                prop_assert!(!has_identifiers(widget.html().as_str()), "{json}");
                let again = Proposal::Widget(widget);
                prop_assert_eq!(parse(&again.to_json()), Ok(again));
            }
        }
    }
}
