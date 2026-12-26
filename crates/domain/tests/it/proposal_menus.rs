//! Contract tests of the entries of menus that plugins propose
//! (specs/034-navigation-menus contracts/host-interface.md, data-model.md).

use domain::configuration::BaseAddress;
use domain::menu::{Label, LocationName, MenuAddress, ShownEntry};
use domain::proposal::{
    MenuEnd, MenuProposal, Proposal, ProposalLimits, ProposalRefusal, ProposalRules,
};
use domain::theme::PageKind;
use proptest::prelude::*;
use serde_json::{Value as Json, json};

fn parse_when(made: bool, json: &Json) -> Result<Proposal, ProposalRefusal> {
    let base =
        BaseAddress::parse("https://example.com/").map_err(|_| ProposalRefusal::Malformed)?;
    let rules = ProposalRules {
        base: &base,
        path: "/",
        made,
    };
    Proposal::parse(json.to_string().as_bytes(), &rules, |_| None)
}

fn parse(json: &Json) -> Result<Proposal, ProposalRefusal> {
    parse_when(false, json)
}

#[expect(
    clippy::panic,
    reason = "a helper of tests: anything else fails the test"
)]
fn menu(json: &Json) -> MenuProposal {
    match parse(json) {
        Ok(Proposal::Menu(menu)) => menu,
        other => panic!("{json}: {other:?}"),
    }
}

/// The proposal of `entry` for the end of `primary`.
fn of(entry: &Json) -> Json {
    json!({"menu": "primary", "at": "end", "entry": entry})
}

/// An entry with as many levels.
fn deep(levels: usize) -> Json {
    (1..levels).fold(
        json!({"label": "a", "address": "/"}),
        |below, _| json!({"label": "a", "below": [below]}),
    )
}

#[test]
fn an_entry_is_read_with_those_below_it() {
    let json = json!({
        "menu": "below_article",
        "at": "start",
        "entry": {"label": "Shop", "address": "/shop/", "below": [
            {"label": "Boats", "address": "https://boats.example/?a=1#b"},
            {"label": "More", "below": [{"label": "Mail", "address": "mailto:shop@example.com"}]},
        ]},
        "when": {"kinds": ["home"], "path": "/shop/"},
    });
    let given = menu(&json);
    assert_eq!(given.location().as_str(), "below_article");
    assert_eq!((given.at(), given.count()), (MenuEnd::Start, 4));
    assert_eq!(given.entry().label, "Shop");
    assert_eq!(given.entry().address.as_deref(), Some("/shop/"));
    assert_eq!(given.entry().below.len(), 2);
    assert_eq!(Proposal::Menu(given).to_json(), json);
    let plain = of(&json!({"label": "Shop", "address": "/shop/"}));
    assert_eq!(menu(&plain).at(), MenuEnd::End);
    assert_eq!(parse(&plain).map(|one| one.to_json()), Ok(plain));
}

#[test]
fn an_entry_is_for_every_page_or_for_some() {
    let entry = json!({"label": "Cart", "address": "/cart/"});
    let with = |when: Json| {
        let mut json = of(&entry);
        json["when"] = when;
        menu(&json)
    };
    let all = menu(&of(&entry));
    assert!(all.applies(None, "/") && all.applies(Some(&PageKind::Home), "/a/"));
    let home = with(json!({"kinds": ["home"]}));
    assert!(home.applies(Some(&PageKind::Home), "/"));
    assert!(!home.applies(Some(&PageKind::Post), "/") && !home.applies(None, "/"));
    let shop = with(json!({"path": "/shop/"}));
    assert!(shop.applies(None, "/shop/boats/") && !shop.applies(None, "/"));
}

#[test]
fn what_breaks_a_rule_is_refused_with_its_reason() {
    use ProposalRefusal::{Address, Malformed, Value};
    let shop = json!({"label": "Shop", "address": "/shop/"});
    let long = "a".repeat(201);
    let far = format!("/{}", "a".repeat(2_000));
    let whole = |changes: Json| {
        let mut json = of(&shop);
        for (name, value) in changes.as_object().into_iter().flatten() {
            json[name] = value.clone();
        }
        json
    };
    for (json, reason) in [
        (
            of(&json!({"label": "a", "address": "javascript:alert(1)"})),
            Address,
        ),
        (
            of(&json!({"label": "a", "address": "//example.org/"})),
            Address,
        ),
        (
            of(&json!({"label": "a", "address": "https://me:pw@example.org/"})),
            Address,
        ),
        (of(&json!({"label": "a", "address": "shop/"})), Address),
        (of(&json!({"label": "a", "address": "#here"})), Address),
        (of(&json!({"label": "a", "address": ""})), Address),
        (of(&json!({"label": "a", "address": far})), Address),
        (
            of(&json!({"label": "a", "below": [{"label": "b", "address": "b"}]})),
            Address,
        ),
        (of(&json!({"label": "", "address": "/"})), Value),
        (of(&json!({"label": "a\nb", "address": "/"})), Value),
        (of(&json!({"label": "a\u{202e}b", "address": "/"})), Value),
        (of(&json!({"label": long, "address": "/"})), Value),
        (of(&json!({"label": "a"})), Value),
        (of(&json!({"label": "a", "below": []})), Value),
        (of(&deep(6)), Value),
        (whole(json!({"menu": "Primary"})), Value),
        (whole(json!({"menu": "below-article"})), Value),
        (whole(json!({"menu": ""})), Value),
        (whole(json!({"when": {"kinds": ["no such kind"]}})), Value),
        (whole(json!({"when": {"path": "shop/"}})), Value),
        (whole(json!({"menu": 1})), Malformed),
        (whole(json!({"at": "middle"})), Malformed),
        (whole(json!({"at": 1})), Malformed),
        (whole(json!({"entry": [shop]})), Malformed),
        (whole(json!({"entry": null})), Malformed),
        (whole(json!({"more": true})), Malformed),
        (whole(json!({"when": {"format": "rss"}})), Malformed),
        (whole(json!({"insert": "body-end"})), Malformed),
        (json!({"menu": "primary", "entry": shop}), Malformed),
        (json!({"menu": "primary", "at": "end"}), Malformed),
        (of(&json!({"address": "/"})), Malformed),
        (of(&json!({"label": 1, "address": "/"})), Malformed),
        (of(&json!({"label": "a", "address": 1})), Malformed),
        (of(&json!({"label": "a", "address": null})), Malformed),
        (
            of(&json!({"label": "a", "address": "/", "below": shop})),
            Malformed,
        ),
        (of(&json!({"label": "a", "below": ["b"]})), Malformed),
        (
            of(&json!({"label": "a", "address": "/", "current": true})),
            Malformed,
        ),
        (of(&deep(200)), Malformed),
    ] {
        assert_eq!(parse(&json), Err(reason), "{json}");
    }
    assert_eq!(menu(&of(&deep(5))).count(), 5);
}

#[test]
fn an_entry_is_too_late_when_the_page_is_made() {
    let shop = of(&json!({"label": "Shop", "address": "/shop/"}));
    assert_eq!(parse_when(true, &shop), Err(ProposalRefusal::TooLate));
    let wrong = of(&json!({"label": "Shop", "address": "shop"}));
    assert_eq!(parse_when(true, &wrong), Err(ProposalRefusal::TooLate));
    let malformed = json!({"menu": "primary"});
    assert_eq!(
        parse_when(true, &malformed),
        Err(ProposalRefusal::Malformed)
    );
}

#[test]
fn an_entry_has_nothing_to_clean() {
    let shop = of(&json!({"label": "Shop", "address": "/shop/"}));
    assert_eq!(ProposalLimits::cleaning(shop.to_string().as_bytes()), 0);
}

/// Any JSON, with the names and values of proposals more often than others.
fn hostile() -> impl Strategy<Value = Json> {
    let names = || {
        prop::sample::select(vec![
            "menu", "at", "entry", "label", "address", "below", "when", "kinds", "path", "x",
        ])
    };
    let leaf = prop_oneof![
        Just(Json::Null),
        any::<i64>().prop_map(Json::from),
        ".{0,12}".prop_map(Json::from),
        prop::sample::select(vec!["primary", "start", "end", "/shop/", "home", "//a"])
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

/// Whether `entry` keeps to the rules of an entry with as many `levels`.
fn is_sound(entry: &ShownEntry, levels: usize) -> bool {
    let address = entry.address.as_deref();
    levels > 0
        && Label::new(&entry.label).is_ok()
        && address.is_none_or(|address| MenuAddress::new(address).is_ok())
        && (address.is_some() || !entry.below.is_empty())
        && entry.below.iter().all(|entry| is_sound(entry, levels - 1))
}

proptest! {
    #[test]
    fn whatever_is_taken_keeps_to_the_rules(entry in hostile(), at in hostile(), location in hostile()) {
        for json in [
            of(&entry),
            json!({"menu": location, "at": at, "entry": entry}),
            json!({"menu": "primary", "at": "start", "entry": {"label": "a", "address": "/", "below": [entry]}}),
        ] {
            if let Ok(Proposal::Menu(menu)) = parse(&json) {
                prop_assert!(is_sound(menu.entry(), 5), "{json}");
                prop_assert!(LocationName::new(menu.location().as_str()).is_ok());
                let again = Proposal::Menu(menu);
                prop_assert_eq!(parse(&again.to_json()), Ok(again));
            }
        }
    }
}
