//! Contract tests of what a handler answers (specs/025-theme-runtime data-model.md, research R5, R7;
//! contracts/http.md, contracts/host-interface.md).

use domain::html::RenderedContent;
use domain::template::{CleanedHtml, Decimal, TemplateName, Value};
use domain::theme::{
    AnswerLimits, AnswerProblem, Choice, HeaderProblem, PageHeader, PageStatus, SitePath,
    ThemeAnswer, ValuePath, ValueRoot, to_json,
};
use proptest::prelude::*;
use serde_json::json;

fn parse(answer: &serde_json::Value) -> Result<ThemeAnswer, AnswerProblem> {
    ThemeAnswer::parse(answer.to_string().as_bytes())
}

fn html(text: &str) -> Value {
    Value::Html(CleanedHtml::from(RenderedContent {
        html: text.to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    }))
}

fn found() -> Value {
    Value::fields([(
        "item",
        Value::fields([
            ("title", Value::text("Hello")),
            ("body", html("<p>Hi</p>")),
            ("terms", Value::list([Value::text("a"), Value::text("b")])),
        ]),
    )])
}

/// The context that `context` gives a template.
fn context(context: &serde_json::Value, lookups: &[Value]) -> Result<Value, AnswerProblem> {
    let answer = parse(&json!({"template": "post", "context": context}))?;
    let lookups: Vec<Option<Value>> = lookups.iter().cloned().map(Some).collect();
    answer.context(
        &found(),
        &lookups,
        &Value::text("the site"),
        None,
        Vec::new(),
    )
}

#[test]
fn a_value_of_a_lookup_that_found_nothing_is_missing() {
    let answer =
        parse(&json!({"template": "post", "context": {"a": {"$value": "lookup.1.title"}}}));
    let given = answer
        .unwrap()
        .context(&found(), &[None], &Value::text("x"), None, Vec::new());
    assert_eq!(given, Ok(Value::fields([("site", Value::text("x"))])));
}

#[test]
fn templates_have_menus_and_regions_unless_the_handler_uses_the_name() {
    let site = Value::text("the site");
    for place in ["menus", "regions"] {
        let given = |context: serde_json::Value| {
            let answer = parse(&json!({"template": "post", "context": context})).unwrap();
            let shown = vec![(place, Value::text("the host's"))];
            answer.context(&found(), &[], &site, None, shown).unwrap()
        };
        let named = |name| Value::fields([("site", site.clone()), (place, Value::text(name))]);
        assert_eq!(given(json!({})), named("the host's"));
        assert_eq!(given(json!({place: "mine"})), named("mine"));
    }
}

#[test]
fn templates_have_the_settings_unless_the_handler_uses_the_name() {
    let (site, settings) = (Value::text("the site"), Value::text("the settings"));
    let given = |context: serde_json::Value, settings| {
        let answer = parse(&json!({"template": "post", "context": context})).unwrap();
        answer
            .context(&found(), &[], &site, settings, Vec::new())
            .unwrap()
    };
    let named =
        |name: &str| Value::fields([("site", site.clone()), ("settings", Value::text(name))]);
    assert_eq!(given(json!({}), Some(&settings)), named("the settings"));
    assert_eq!(
        given(json!({"settings": "mine"}), Some(&settings)),
        named("mine")
    );
    assert_eq!(
        given(json!({}), None),
        Value::fields([("site", site.clone())])
    );
}

#[test]
fn a_page_has_a_template_and_may_have_a_status_headers_and_a_context() {
    let answer = parse(&json!({
        "template": "partials/post",
        "status": 404,
        "headers": [["Cache-Control", "max-age=300"], ["vary", "Accept"], ["Vary", "Origin"]],
        "context": {"a": 1},
    }))
    .unwrap();
    let ThemeAnswer::Page {
        status,
        headers,
        template,
        context,
    } = answer
    else {
        panic!("not a page")
    };
    assert_eq!(status, PageStatus::new(404));
    let headers: Vec<_> = headers
        .iter()
        .map(|one| (one.name(), one.value()))
        .collect();
    assert_eq!(
        headers,
        [
            ("cache-control", "max-age=300"),
            ("vary", "Accept"),
            ("vary", "Origin")
        ]
    );
    let expected = TemplateName::new("partials/post").unwrap();
    assert_eq!(template, Choice::Named(expected));
    assert_eq!(context.len(), 1);

    let least = parse(&json!({"template": "post"})).unwrap();
    assert!(
        matches!(least, ThemeAnswer::Page { status: None, headers, context, .. }
        if headers.is_empty() && context.is_empty())
    );
}

#[test]
fn a_redirect_has_an_address_of_the_site_and_is_for_now_unless_it_says_so() {
    let to = |text| SitePath::new(text).unwrap();
    for (answer, permanent) in [
        (json!({"redirect": "/a/?q=1"}), false),
        (json!({"redirect": "/a/?q=1", "permanent": false}), false),
        (json!({"redirect": "/a/?q=1", "permanent": true}), true),
    ] {
        let answer = parse(&answer).unwrap();
        assert_eq!(
            answer,
            ThemeAnswer::Redirect {
                to: to("/a/?q=1"),
                permanent
            }
        );
        let none = answer.context(
            &found(),
            &[],
            &Value::text("the site"),
            Some(&Value::text("x")),
            vec![("menus", Value::text("y"))],
        );
        assert_eq!(none, Ok(Value::fields([])));
    }
    assert_eq!(to("/a/").as_str(), "/a/");
    for elsewhere in [
        "",
        "a",
        "//example.org/",
        "/\\example.org/",
        "https://example.org/",
        "/a b",
        "/é/",
        "/a\r\nb",
    ] {
        assert_eq!(
            parse(&json!({"redirect": elsewhere})),
            Err(AnswerProblem::Field {
                field: "redirect",
                expected: "an address on the site that begins with `/`"
            }),
            "{elsewhere}"
        );
    }
    assert_eq!(SitePath::new(&format!("/{}", "a".repeat(2_048))), None);
}

#[test]
fn an_answer_of_another_shape_is_refused() {
    for bytes in [
        &b""[..],
        b"[]",
        b"null",
        b"\"post\"",
        b"{",
        b"{\"template\":\"\xff\"}",
        b"{}x",
    ] {
        assert_eq!(ThemeAnswer::parse(bytes), Err(AnswerProblem::NotJson));
    }
    let field = |answer: serde_json::Value| match parse(&answer) {
        Err(AnswerProblem::Field { field, .. }) => field,
        _ => "",
    };
    assert_eq!(field(json!({"template": "../secret"})), "template");
    assert_eq!(field(json!({"template": 1})), "template");
    assert_eq!(field(json!({"template": "a", "context": []})), "context");
    assert_eq!(
        field(json!({"template": "a", "context": {"$value": "found"}})),
        "context"
    );
    assert_eq!(field(json!({"template": "a", "headers": {}})), "headers");
    assert_eq!(field(json!({"template": "a", "headers": ["a"]})), "headers");
    assert_eq!(
        field(json!({"template": "a", "headers": [["link"]]})),
        "headers"
    );
    assert_eq!(
        field(json!({"template": "a", "headers": [["link", 1]]})),
        "headers"
    );
    assert_eq!(field(json!({"redirect": "/", "permanent": 1})), "permanent");
    assert_eq!(field(json!({"redirect": 1})), "redirect");
    for unknown in [
        json!({"template": "a", "redirect": "/"}),
        json!({"template": "a", "permanent": true}),
        json!({"template": "a", "html": "<p>"}),
        json!({"redirect": "/", "status": 301}),
    ] {
        assert_eq!(
            parse(&unknown),
            Err(AnswerProblem::UnknownField),
            "{unknown}"
        );
    }
    assert_eq!(parse(&json!({})), Err(AnswerProblem::Neither));
    let large = format!("{{\"template\":\"{}\"}}", "a".repeat(AnswerLimits::BYTES));
    assert_eq!(
        ThemeAnswer::parse(large.as_bytes()),
        Err(AnswerProblem::TooLarge)
    );
}

#[test]
fn only_statuses_that_have_a_page_are_allowed() {
    for (status, allowed) in [
        (0, false),
        (100, false),
        (199, false),
        (200, true),
        (203, true),
        (204, false),
        (206, false),
        (301, false),
        (304, false),
        (399, false),
        (400, true),
        (599, true),
        (600, false),
    ] {
        assert_eq!(
            PageStatus::new(status).map(PageStatus::get),
            allowed.then_some(status)
        );
        let answer = parse(&json!({"template": "a", "status": status}));
        assert_eq!(answer.is_ok(), allowed, "{status}");
    }
    for other in [
        json!(65_736),
        json!(-200),
        json!(200.5),
        json!("200"),
        json!(null),
    ] {
        assert!(
            parse(&json!({"template": "a", "status": other})).is_err(),
            "{other}"
        );
    }
}

#[test]
fn only_the_listed_headers_may_be_set() {
    let names: Vec<_> = PageHeader::names().collect();
    assert_eq!(
        names,
        [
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
        ]
    );
    for name in names {
        let header = PageHeader::new(&name.to_uppercase(), "public").unwrap();
        assert_eq!((header.name(), header.value()), (name, "public"));
        assert_eq!(header.repeats(), matches!(name, "link" | "vary"));
        let twice =
            parse(&json!({"template": "a", "headers": [[name, "public"], [name, "public"]]}));
        let repeated = AnswerProblem::Header {
            position: 2,
            problem: HeaderProblem::Repeated,
        };
        assert_eq!(
            twice.err(),
            (!header.repeats()).then_some(repeated),
            "{name}"
        );
    }
    for name in [
        "set-cookie",
        "server",
        "content-length",
        "content-type",
        "transfer-encoding",
        "connection",
        "location",
        "refresh",
        "x-content-type-options",
        "x-custom",
        "",
        "vary ",
        "vary\r\nx",
    ] {
        assert_eq!(
            PageHeader::new(name, "a"),
            Err(HeaderProblem::Name),
            "{name}"
        );
    }
}

#[test]
fn a_value_cannot_begin_another_header() {
    let long = "a".repeat(PageHeader::VALUE);
    assert!(PageHeader::new("link", &long).is_ok());
    let over = format!("{long}a");
    for value in [
        "",
        " ",
        " a",
        "a ",
        "a\r\nset-cookie: b=c",
        "a\nb",
        "a\tb",
        "é",
        "a\0",
        &over,
    ] {
        assert_eq!(
            PageHeader::new("link", value),
            Err(HeaderProblem::Value),
            "{value}"
        );
    }
}

#[test]
fn cache_control_has_only_directives_that_are_known() {
    for good in [
        "no-store",
        "No-Cache",
        "public, max-age=31536000, immutable",
        "private,must-revalidate,proxy-revalidate,must-understand,no-transform",
        "s-maxage=1, stale-while-revalidate=60, stale-if-error=0",
    ] {
        assert!(PageHeader::new("cache-control", good).is_ok(), "{good}");
    }
    for bad in [
        "max-age",
        "max-age=",
        "max-age=-1",
        "max-age=1.5",
        "max-age=12345678901",
        "no-store=1",
        "public,",
        "public;max-age=1",
        "forever",
        "no-cache=\"set-cookie\"",
    ] {
        assert_eq!(
            PageHeader::new("cache-control", bad),
            Err(HeaderProblem::Directive),
            "{bad}"
        );
    }
}

#[test]
fn headers_are_limited_in_number_and_size() {
    let links = |count: usize, length: usize| {
        let value = "a".repeat(length);
        parse(&json!({"template": "a", "headers": vec![json!(["link", value]); count]}))
    };
    assert!(links(AnswerLimits::HEADERS, 1).is_ok());
    assert_eq!(
        links(AnswerLimits::HEADERS + 1, 1),
        Err(AnswerProblem::TooManyHeaders)
    );
    assert!(links(2, 4_092).is_ok());
    assert_eq!(links(2, 4_093), Err(AnswerProblem::TooManyHeaders));
}

#[test]
fn a_context_has_values_of_the_theme_and_of_the_host() {
    let lookup = Value::fields([("items", Value::list([Value::text("first")]))]);
    let given = context(
        &json!({
            "text": "<b>", "whole": -3, "part": 1.5, "huge": u64::MAX, "yes": true,
            "list": [1, null, {"$value": "found.item.terms.1"}, {"$value": "found.nothing"}],
            "inner": {"none": null, "html": {"$value": "found.item.body"}},
            "found": {"$value": "found"},
            "related": {"$value": "lookup.1.items.0"},
            "missing": {"$value": "found.item.image.alt"},
            "beyond": {"$value": "found.item.terms.2"},
            "inside_text": {"$value": "found.item.title.x"},
        }),
        &[lookup],
    )
    .unwrap();
    #[expect(
        clippy::cast_precision_loss,
        reason = "that is what the number becomes"
    )]
    let huge = Value::Decimal(Decimal::new(u64::MAX as f64).unwrap());
    assert_eq!(
        given,
        Value::fields([
            ("site", Value::text("the site")),
            ("text", Value::text("<b>")),
            ("whole", Value::Integer(-3)),
            ("part", Value::Decimal(Decimal::new(1.5).unwrap())),
            ("huge", huge),
            ("yes", Value::Bool(true)),
            ("list", Value::list([Value::Integer(1), Value::text("b")])),
            ("inner", Value::fields([("html", html("<p>Hi</p>"))])),
            ("found", found()),
            ("related", Value::text("first")),
        ])
    );
    let own = context(&json!({"site": "mine"}), &[]).unwrap();
    assert_eq!(own, Value::fields([("site", Value::text("mine"))]));
}

#[test]
fn no_context_can_make_html() {
    let given = context(&json!({"a": {"html": "<script>"}, "b": "<script>"}), &[]).unwrap();
    assert_eq!(
        given,
        Value::fields([
            ("site", Value::text("the site")),
            ("a", Value::fields([("html", Value::text("<script>"))])),
            ("b", Value::text("<script>")),
        ])
    );
    for tried in [
        json!({"$html": "<script>"}),
        json!({"$value": "found", "x": 1}),
        json!({"$value": 1}),
        json!({"$value": "request.path"}),
        json!({"a": {"$": 1}}),
        json!({"a": [{"$value": ""}]}),
    ] {
        let refused = context(&json!({"x": tried}), &[]);
        assert_eq!(refused, Err(AnswerProblem::Dollar), "{tried}");
    }
}

#[test]
fn a_path_to_a_lookup_that_was_not_made_is_refused_wherever_it_is() {
    for tried in [
        json!({"x": {"$value": "lookup.1"}}),
        json!({"x": [{"$value": "lookup.1.items"}]}),
        json!({"x": {"y": {"$value": "lookup.1"}}}),
    ] {
        assert_eq!(
            context(&tried, &[]),
            Err(AnswerProblem::NoLookup),
            "{tried}"
        );
    }
}

#[test]
fn a_path_has_a_root_that_the_host_gives_and_at_most_sixteen_parts() {
    let root = |text: &str| ValuePath::parse(text).map(|path| path.root());
    assert_eq!(root("found"), Some(ValueRoot::Found));
    assert_eq!(root("lookup.20.items.0"), Some(ValueRoot::Lookup(19)));
    assert_eq!(
        root(&format!("found{}", ".a".repeat(15))),
        Some(ValueRoot::Found)
    );
    assert_eq!(root(&format!("found{}", ".a".repeat(16))), None);
    for bad in [
        "", "Found", "found.", "found..a", ".found", "lookup", "lookup.0", "lookup.x", "site",
    ] {
        assert_eq!(root(bad), None, "{bad}");
    }
}

#[test]
fn a_context_is_at_most_thirty_two_levels_deep() {
    let nested = |levels: usize| {
        let inner = (0..levels).fold(json!(1), |inner, at| {
            if at % 2 == 0 {
                json!([inner])
            } else {
                json!({"a": inner})
            }
        });
        parse(&json!({"template": "a", "context": {"a": inner}}))
    };
    assert!(nested(AnswerLimits::DEPTH - 1).is_ok());
    assert_eq!(nested(AnswerLimits::DEPTH), Err(AnswerProblem::TooDeep));
    assert_eq!(nested(200), Err(AnswerProblem::NotJson));
}

#[test]
fn no_problem_shows_a_value_of_the_answer() {
    for answer in [
        json!({"template": "SECRET SECRET"}),
        json!({"template": "a", "SECRET": 1}),
        json!({"template": "a", "status": "SECRET"}),
        json!({"template": "a", "headers": [["SECRET", "SECRET"]]}),
        json!({"template": "a", "headers": [["cache-control", "SECRET"]]}),
        json!({"template": "a", "context": {"$SECRET": 1}}),
        json!({"template": "a", "context": "SECRET"}),
        json!({"redirect": "SECRET"}),
    ] {
        let problem = parse(&answer).unwrap_err();
        assert!(!problem.to_string().contains("SECRET"), "{problem}");
        assert!(!format!("{problem:?}").contains("SECRET"), "{problem:?}");
    }
    for problem in [
        AnswerProblem::Missing,
        AnswerProblem::TooLarge,
        AnswerProblem::NotJson,
        AnswerProblem::Neither,
        AnswerProblem::TooManyHeaders,
        AnswerProblem::TooDeep,
        AnswerProblem::NoLookup,
        AnswerProblem::Elsewhere,
    ] {
        assert_ne!(problem.to_string(), "");
    }
}

#[test]
fn the_data_of_a_theme_is_json_with_names_in_place_of_html() {
    let value = Value::fields([
        (
            "b",
            Value::list([html("x"), Value::Integer(-1), Value::Bool(false)]),
        ),
        ("a", Value::Decimal(Decimal::new(0.5).unwrap())),
        ("t", Value::text("\u{1}\"\\<é")),
        ("e", Value::fields([])),
        ("l", Value::list([])),
    ]);
    assert_eq!(
        to_json(&value, "lookup.1"),
        "{\"a\":0.5,\"b\":[{\"$value\":\"lookup.1.b.0\"},-1,false],\"e\":{},\"l\":[],\
         \"t\":\"\\u0001\\\"\\\\<é\"}"
    );
}

/// Values of every kind but HTML and numbers with a fraction, a few levels deep.
fn values() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        any::<i64>().prop_map(Value::Integer),
        any::<bool>().prop_map(Value::Bool),
        "\\PC{0,8}".prop_map(|text| Value::text(&text)),
    ];
    leaf.prop_recursive(4, 32, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::list),
            prop::collection::btree_map("[a-z]{1,4}", inner, 0..4).prop_map(
                |fields| Value::fields(
                    fields
                        .iter()
                        .map(|(name, value)| (name.as_str(), value.clone()))
                )
            ),
        ]
    })
}

proptest! {
    #[test]
    fn data_that_a_theme_passes_on_stays_the_same(value in values()) {
        let text = to_json(&value, "found");
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        let given = context(&json!({"x": json}), &[]).unwrap();
        prop_assert_eq!(given, Value::fields([("site", Value::text("the site")), ("x", value)]));
    }

    #[test]
    fn no_bytes_make_reading_an_answer_panic(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = ThemeAnswer::parse(&bytes);
    }
}

/// The number that a template gets when a handler answers with `number`.
fn arriving(number: f64) -> Option<f64> {
    let given = context(&json!({ "n": number }), &[]).ok()?;
    let Value::Fields(fields) = given else {
        return None;
    };
    match fields.get("n") {
        Some(Value::Decimal(number)) => Some(number.get()),
        _ => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// specs/081-plugin-events research R9.
    #[test]
    fn a_decimal_arrives_as_it_was_written_whatever_its_bits(
        number in any::<u64>().prop_map(f64::from_bits).prop_filter("finite", |one| one.is_finite())
    ) {
        prop_assert_eq!(arriving(number).map(f64::to_bits), Some(number.to_bits()));
    }
}

/// specs/032-default-theme contracts/host-interface.md, *An answer*.
#[test]
fn a_page_may_leave_the_choice_of_its_template_to_the_host() {
    let answer = parse(&json!({"hierarchy": true, "status": 404, "context": {"a": 1}})).unwrap();
    let ThemeAnswer::Page {
        status,
        template,
        context,
        ..
    } = answer
    else {
        panic!("not a page")
    };
    assert_eq!(
        (status, template),
        (PageStatus::new(404), Choice::Hierarchy)
    );
    assert_eq!(context.len(), 1);
    for wrong in [json!(false), json!("true"), json!(1), json!(null)] {
        let expected = AnswerProblem::Field {
            field: "hierarchy",
            expected: "`true`",
        };
        assert_eq!(parse(&json!({"hierarchy": wrong})), Err(expected));
    }
    for both in [
        json!({"hierarchy": true, "template": "post"}),
        json!({"hierarchy": true, "redirect": "/"}),
        json!({"hierarchy": true, "template": "post", "redirect": "/"}),
    ] {
        assert_eq!(parse(&both), Err(AnswerProblem::UnknownField), "{both}");
    }
}
