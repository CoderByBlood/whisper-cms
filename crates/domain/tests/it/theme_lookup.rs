//! Contract tests of what a handler may ask for (specs/025-theme-runtime
//! contracts/host-interface.md, research R7).

use domain::address::{ArchiveDate, PageNumber};
use domain::content::{ContentKind, FieldName, TaxonomySlug, TypeSlug};
use domain::policy::IdentityName;
use domain::search::Typed;
use domain::template::Decimal;
use domain::theme::{
    Contents, Lookup, LookupCondition, LookupItems, LookupLimits, LookupProblem, LookupTest,
    LookupValue, Selection, SitePath,
};
use proptest::prelude::*;
use serde_json::json;

fn parse(lookup: &serde_json::Value) -> Result<Lookup, LookupProblem> {
    Lookup::parse(lookup.to_string().as_bytes())
}

/// The items that `lookup` asks for.
fn items(lookup: &serde_json::Value) -> Option<LookupItems> {
    match parse(lookup) {
        Ok(Lookup::Items(items)) => Some(items),
        _ => None,
    }
}

fn selection(lookup: &serde_json::Value) -> Option<Selection> {
    items(lookup).map(|items| items.selection)
}

/// The field that `lookup` is refused for.
fn wrong(lookup: &serde_json::Value) -> &'static str {
    match parse(lookup) {
        Err(LookupProblem::Field { field, .. }) => field,
        _ => "",
    }
}

#[test]
fn an_item_is_asked_for_by_its_address() {
    let address = SitePath::new("/about/").unwrap();
    for (lookup, body) in [
        (json!({"item": "/about/"}), false),
        (json!({"item": "/about/", "body": true}), true),
        (json!({"item": "/about/", "body": null}), false),
    ] {
        assert_eq!(
            parse(&lookup),
            Ok(Lookup::Item {
                address: address.clone(),
                content: Contents { body, text: false }
            })
        );
    }
    assert_eq!(wrong(&json!({"item": "about"})), "item");
    assert_eq!(wrong(&json!({"item": 1})), "item");
    assert_eq!(wrong(&json!({"item": "/a/", "body": 1})), "body");
}

#[test]
fn items_are_asked_for_by_kind_and_page() {
    let least = items(&json!({"items": "post"})).unwrap();
    assert_eq!(
        least,
        LookupItems {
            kind: Some(ContentKind::Post),
            words: None,
            by_date: false,
            selection: Selection::All,
            page: PageNumber::FIRST,
            per_page: None,
            contents: Contents::default(),
        }
    );
    let most =
        items(&json!({"items": "recipes", "page": 3, "per_page": 7, "bodies": true})).unwrap();
    assert_eq!(
        most.kind,
        Some(ContentKind::Custom(TypeSlug::new("recipes").unwrap()))
    );
    assert_eq!(
        (most.page.get(), most.per_page, most.contents.body),
        (3, Some(7), true)
    );
    assert_eq!(
        items(&json!({"items": "page"})).unwrap().kind,
        Some(ContentKind::Page)
    );
    for bad in [json!("Posts!"), json!(1), json!("")] {
        assert_eq!(wrong(&json!({"items": bad})), "items");
    }
    for bad in [json!(0), json!(1_000_000), json!("1"), json!(1.5)] {
        assert_eq!(
            wrong(&json!({"items": "post", "page": bad})),
            "page",
            "{bad}"
        );
    }
    for bad in [json!(0), json!(-1), json!("1")] {
        assert_eq!(
            wrong(&json!({"items": "post", "per_page": bad})),
            "per_page",
            "{bad}"
        );
    }
    assert_eq!(wrong(&json!({"items": "post", "bodies": 1})), "bodies");
}

#[test]
fn a_page_is_never_larger_than_a_lookup_may_give() {
    let size = |per_page: Option<u64>, bodies: bool, site: u8| {
        let lookup = json!({"items": "post", "per_page": per_page, "bodies": bodies});
        items(&lookup).map(|items| items.size(site))
    };
    assert_eq!(size(None, false, 10), Some(10));
    assert_eq!(size(None, true, 50), Some(LookupLimits::BODIES));
    assert_eq!(size(Some(5), true, 50), Some(5));
    assert_eq!(size(Some(1_000), false, 10), Some(LookupLimits::ITEMS));
    assert_eq!(size(Some(21), true, 10), Some(LookupLimits::BODIES));
    let texts = items(&json!({"items": "post", "per_page": 100, "text": true})).unwrap();
    assert_eq!(texts.size(10), LookupLimits::BODIES);
}

/// What the page shows, or an entry of the sitemap, needs no address (specs/038-sitemaps-discovery
/// research R6).
#[test]
fn what_is_shown_is_asked_for_without_an_address() {
    let text = Contents {
        body: false,
        text: true,
    };
    for (lookup, entry, content) in [
        (json!({"shown": {}}), None, Contents::default()),
        (json!({"shown": {"entry": 0}}), Some(0), Contents::default()),
        (
            json!({"shown": {"entry": 19}, "text": true}),
            Some(19),
            text,
        ),
        (
            json!({"shown": {}, "body": true, "text": true}),
            None,
            Contents {
                body: true,
                text: true,
            },
        ),
    ] {
        assert_eq!(
            parse(&lookup),
            Ok(Lookup::Shown { entry, content }),
            "{lookup}"
        );
    }
    for shown in [
        json!(true),
        json!("/a/"),
        json!({"entry": -1}),
        json!({"entry": 1.5}),
        json!({"entry": null}),
        json!({"entry": 1, "item": "/a/"}),
        json!({"address": "/a/"}),
    ] {
        assert_eq!(wrong(&json!({ "shown": shown })), "shown", "{shown}");
    }
    assert_eq!(wrong(&json!({"shown": {}, "text": 1})), "text");
    assert_eq!(wrong(&json!({"shown": {}, "body": 1})), "body");
    for other in [
        json!({"shown": {}, "item": "/a/"}),
        json!({"shown": {}, "words": "a"}),
        json!({"around": "/a/", "text": true}),
        json!({"listings": true, "text": true}),
    ] {
        assert_eq!(parse(&other), Err(LookupProblem::UnknownField), "{other}");
    }
}

#[test]
fn a_plugin_gets_texts_and_no_html() {
    let problem = |lookup: serde_json::Value| parse(&lookup).unwrap().problem_of_plugins();
    for lookup in [
        json!({"shown": {}, "text": true}),
        json!({"item": "/a/", "text": true}),
        json!({"items": "post", "text": true}),
        json!({"around": "/a/"}),
        json!({"listings": true}),
        json!({"menu": "primary"}),
    ] {
        assert_eq!(problem(lookup.clone()), None, "{lookup}");
    }
    for (lookup, field) in [
        (json!({"shown": {}, "body": true}), "body"),
        (json!({"item": "/a/", "body": true, "text": true}), "body"),
        (json!({"items": "post", "bodies": true}), "bodies"),
    ] {
        let said = problem(lookup.clone()).unwrap().to_string();
        assert!(
            said.contains(field) && said.contains("`text`"),
            "{lookup}: {said}"
        );
    }
}

/// The numbers of research R6 and of the guide.
#[test]
fn a_call_gets_no_more_than_it_may() {
    let limits = (
        LookupLimits::LOOKUPS,
        LookupLimits::TEXT,
        LookupLimits::BODY_BYTES,
    );
    assert_eq!(limits, (20, 64 << 10, 8 << 20));
}

#[test]
fn items_are_chosen_by_one_thing() {
    let term = |term: &str| Selection::Term {
        taxonomy: TaxonomySlug::categories(),
        term: term.to_owned(),
    };
    let by =
        |name: &str, value: serde_json::Value| selection(&json!({"items": "post", name: value}));
    assert_eq!(
        by("term", json!("categories:guides/rust")),
        Some(term("guides/rust"))
    );
    assert_eq!(
        by("author", json!("ana")),
        Some(Selection::Author(IdentityName::new("ana").unwrap()))
    );
    let date =
        |year, month, day| Some(Selection::Date(ArchiveDate::new(year, month, day).unwrap()));
    assert_eq!(by("date", json!("2026")), date(2026, None, None));
    assert_eq!(by("date", json!("2026-12")), date(2026, Some(12), None));
    assert_eq!(
        by("date", json!("2026-12-21")),
        date(2026, Some(12), Some(21))
    );

    for bad in [
        "2026-13",
        "2026-02-30",
        "26",
        "2026-1",
        "2026-12-1",
        "2026-12-21-1",
        "+026",
        "",
        "x",
        "2026-aa",
        "2026-aa-01",
        "2026-12-aa",
        "aaaa-12",
        "aaaa-12-21",
    ] {
        assert_eq!(
            wrong(&json!({"items": "post", "date": bad})),
            "date",
            "{bad}"
        );
    }
    assert_eq!(wrong(&json!({"items": "post", "date": 2026})), "date");
    for bad in [json!("guides"), json!("A b:guides"), json!(1)] {
        assert_eq!(
            wrong(&json!({"items": "post", "term": bad})),
            "term",
            "{bad}"
        );
    }
    for bad in [json!("no such name!"), json!(1)] {
        assert_eq!(
            wrong(&json!({"items": "post", "author": bad})),
            "author",
            "{bad}"
        );
    }

    let ways = [
        ("term", json!("tags:a")),
        ("author", json!("ana")),
        ("date", json!("2026")),
        ("below", json!("/about/")),
        ("order", json!(["price", "ascending"])),
    ];
    for (at, (one, value)) in ways.iter().enumerate() {
        for (another, other) in ways.iter().skip(at + 1) {
            let both = json!({"items": "post", *one: value, *another: other});
            assert_eq!(parse(&both), Err(LookupProblem::Combined), "{both}");
        }
    }
}

#[test]
fn items_are_chosen_and_sorted_by_their_fields() {
    let field = |name| FieldName::new(name).unwrap();
    let chosen = selection(&json!({
        "items": "recipes",
        "fields": [
            ["price", "<=", 20], ["price", ">=", 1.5], ["name", "=", "Soup"], ["vegan", "=", true],
            ["tags", "contains", "hot"],
        ],
        "order": ["price", "descending"],
    }));
    let condition = |name, test, value| LookupCondition {
        field: field(name),
        test,
        value,
    };
    let text = |text: &str| LookupValue::Text(text.to_owned());
    assert_eq!(
        chosen,
        Some(Selection::Fields {
            conditions: vec![
                condition("price", LookupTest::AtMost, LookupValue::Integer(20)),
                condition(
                    "price",
                    LookupTest::AtLeast,
                    LookupValue::Decimal(Decimal::new(1.5).unwrap())
                ),
                condition("name", LookupTest::Equal, text("Soup")),
                condition("vegan", LookupTest::Equal, LookupValue::Bool(true)),
                condition("tags", LookupTest::Contains, text("hot")),
            ],
            order: Some((field("price"), false)),
        })
    );
    assert_eq!(
        selection(&json!({"items": "recipes", "order": ["price", "ascending"]})),
        Some(Selection::Fields {
            conditions: Vec::new(),
            order: Some((field("price"), true))
        })
    );
    for bad in [
        json!(1),
        json!(["price"]),
        json!([["price", "<="]]),
        json!([["Bad name", "=", 1]]),
        json!([[1, "=", 1]]),
        json!([["price", "<", 1]]),
        json!([["price", 1, 1]]),
        json!([["price", "=", null]]),
        json!([["price", "=", [1]]]),
        json!([["price", "=", {}]]),
        json!(vec![json!(["price", "=", 1]); LookupLimits::CONDITIONS + 1]),
    ] {
        assert_eq!(
            wrong(&json!({"items": "post", "fields": bad})),
            "fields",
            "{bad}"
        );
    }
    for bad in [
        json!("price"),
        json!(["price"]),
        json!(["price", "up"]),
        json!(["price", 1]),
        json!([1, "ascending"]),
        json!(["Bad name", "ascending"]),
    ] {
        assert_eq!(
            wrong(&json!({"items": "post", "order": bad})),
            "order",
            "{bad}"
        );
    }
}

#[test]
fn items_are_searched_for_by_words() {
    let all = items(&json!({"words": "wooden boats"})).unwrap();
    assert_eq!(
        all,
        LookupItems {
            kind: None,
            words: Some(Typed::new("wooden boats")),
            by_date: false,
            selection: Selection::All,
            page: PageNumber::FIRST,
            per_page: None,
            contents: Contents::default(),
        }
    );
    // As on the search page, more than 200 characters do not count.
    let long = items(&json!({"items": "post", "words": "a".repeat(300)})).unwrap();
    assert_eq!(long.words, Some(Typed::new(&"a".repeat(200))));
    assert_eq!(long.kind, Some(ContentKind::Post));
    for (order, by_date) in [
        (json!("match"), false),
        (json!("date"), true),
        (json!(null), false),
    ] {
        let lookup = json!({"items": "post", "words": "a", "order": order});
        assert_eq!(items(&lookup).unwrap().by_date, by_date, "{order}");
    }
    for bad in [json!("newest"), json!(["price", "ascending"]), json!(1)] {
        assert_eq!(
            wrong(&json!({"items": "post", "words": "a", "order": bad})),
            "order",
            "{bad}"
        );
    }
    assert_eq!(wrong(&json!({"items": "post", "order": "date"})), "order");
    for bad in [json!(1), json!(["a"])] {
        assert_eq!(wrong(&json!({"words": bad})), "words", "{bad}");
    }
    // Each selection can be of every kind but that of fields, which a type declares.
    for (name, value) in [
        ("term", json!("tags:a")),
        ("author", json!("ana")),
        ("date", json!("2026")),
    ] {
        let lookup = json!({"words": "a", name: value});
        assert_ne!(selection(&lookup), Some(Selection::All), "{lookup}");
        assert!(selection(&lookup).is_some(), "{lookup}");
    }
    let fields = json!([["price", "=", 1]]);
    assert_eq!(wrong(&json!({"words": "a", "fields": fields})), "items");
    let chosen = selection(&json!({"items": "recipes", "words": "a", "fields": fields}));
    assert!(
        matches!(chosen, Some(Selection::Fields { order: None, .. })),
        "{chosen:?}"
    );
    let both = json!({"words": "a", "author": "ana", "date": "2026"});
    assert_eq!(parse(&both), Err(LookupProblem::Combined));
    // What people search for is not for logs.
    let shown = format!("{:?}", parse(&json!({"words": "secret"})));
    assert!(!shown.contains("secret"), "{shown}");
}

#[test]
fn a_lookup_of_another_shape_is_refused() {
    let long = format!("{{\"item\":\"/{}\"}}", "a".repeat(LookupLimits::BYTES));
    for bytes in [&b""[..], b"[]", b"{\"item\":\"\xff\"}", long.as_bytes()] {
        assert_eq!(Lookup::parse(bytes), Err(LookupProblem::NotJson));
    }
    for wordless in [
        json!({}),
        json!({"items": null}),
        json!({"items": null, "words": null, "term": "tags:a"}),
        json!({"order": "date"}),
    ] {
        assert_eq!(parse(&wordless), Err(LookupProblem::NoWords), "{wordless}");
    }
    for unknown in [
        json!({"item": "/a/", "words": "a"}),
        json!({"words": "a", "search": "b"}),
        json!({"item": "/a/", "items": "post"}),
        json!({"item": "/a/", "page": 1}),
        json!({"items": "post", "drafts": true}),
    ] {
        assert_eq!(
            parse(&unknown),
            Err(LookupProblem::UnknownField),
            "{unknown}"
        );
    }
    for problem in [
        LookupProblem::NotJson,
        LookupProblem::UnknownField,
        LookupProblem::NoWords,
        LookupProblem::Combined,
    ] {
        assert!(problem.to_string().contains("lookup"));
    }
    let field = LookupProblem::Field {
        field: "page",
        expected: "a number",
    };
    assert_eq!(field.to_string(), "`page` of a lookup must be a number");
}

#[test]
fn the_items_around_one_and_the_listings_are_asked_for_alone() {
    let address = SitePath::new("/2026/12/17/first/").unwrap();
    let around = json!({"around": "/2026/12/17/first/"});
    assert_eq!(parse(&around), Ok(Lookup::Around(address)));
    assert_eq!(parse(&json!({"listings": true})), Ok(Lookup::Listings));
    for bad in [json!("first"), json!(1), json!(null)] {
        assert_eq!(wrong(&json!({"around": bad})), "around", "{bad}");
    }
    for bad in [json!(false), json!("post"), json!(null)] {
        assert_eq!(wrong(&json!({"listings": bad})), "listings", "{bad}");
    }
    for more in [
        json!({"around": "/a/", "item": "/a/"}),
        json!({"around": "/a/", "listings": true}),
        json!({"around": "/a/", "items": "post"}),
        json!({"around": "/a/", "body": true}),
        json!({"listings": true, "items": "post"}),
        json!({"listings": true, "page": 2}),
    ] {
        assert_eq!(parse(&more), Err(LookupProblem::UnknownField), "{more}");
    }
}

/// specs/034-navigation-menus contracts/host-interface.md.
#[test]
fn what_a_location_has_is_asked_for_alone() {
    let menu = |name: &str| Ok(Lookup::Menu(name.to_owned()));
    assert_eq!(parse(&json!({"menu": "primary"})), menu("primary"));
    // Any name can be asked for: one that is not declared has nothing.
    assert_eq!(
        parse(&json!({"menu": "No such-place"})),
        menu("No such-place")
    );
    for bad in [json!(true), json!(null), json!(["primary"])] {
        assert_eq!(wrong(&json!({"menu": bad})), "menu", "{bad}");
    }
    for more in [
        json!({"menu": "primary", "listings": true}),
        json!({"menu": "primary", "page": 2}),
    ] {
        assert_eq!(parse(&more), Err(LookupProblem::UnknownField), "{more}");
    }
}

#[test]
fn what_is_below_an_item_is_asked_for_by_its_address() {
    for kind in ["page", "guides"] {
        let below = json!({"items": kind, "below": "/about/", "page": 2});
        let address = SitePath::new("/about/").unwrap();
        assert_eq!(selection(&below), Some(Selection::Below(address)));
    }
    assert_eq!(wrong(&json!({"items": "page", "below": "about"})), "below");
    // Posts are never below others, and what is below one is not searched for.
    for refused in [
        json!({"items": "post", "below": "/a/"}),
        json!({"items": "page", "below": "/a/", "words": "a"}),
        json!({"below": "/a/", "words": "a"}),
    ] {
        assert_eq!(parse(&refused), Err(LookupProblem::BELOW), "{refused}");
    }
}

proptest! {
    #[test]
    fn no_bytes_make_reading_a_lookup_panic(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = Lookup::parse(&bytes);
    }
}
