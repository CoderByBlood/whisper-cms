//! Contract tests for templates as data: languages, names, values, limits, filters, and failures
//! (specs/023-template-engine/data-model.md).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::extension::PackagePath;
use domain::html::RenderedContent;
use domain::template::{
    CleanedHtml, Decimal, FILTERS, RenderFailure, RenderReason, TESTS, TemplateLanguage,
    TemplateLimits, TemplateName, Value,
};

#[test]
fn a_language_is_named_exactly_as_a_manifest_writes_it() {
    assert_eq!(TemplateLanguage::ALL, &[TemplateLanguage::Jinja]);
    assert_eq!(
        TemplateLanguage::named("jinja"),
        Some(TemplateLanguage::Jinja)
    );
    assert_eq!(TemplateLanguage::Jinja.to_string(), "jinja");
    for other in ["Jinja", "liquid", "twig", "", " jinja"] {
        assert_eq!(TemplateLanguage::named(other), None, "{other}");
    }
}

#[test]
fn a_name_is_the_path_of_its_file_below_templates_without_html() {
    let name = TemplateName::new("partials/post-summary").unwrap();
    assert_eq!(name.as_str(), "partials/post-summary");
    assert_eq!(name.to_string(), "partials/post-summary");
    assert_eq!(name.file(), "templates/partials/post-summary.html");
    let path = PackagePath::new("templates/partials/post-summary.html").unwrap();
    assert_eq!(TemplateName::of(&path), Some(name));
}

#[test]
fn a_name_follows_the_rules_of_package_paths() {
    for bad in [
        "",
        "../secrets",
        "a//b",
        ".hidden",
        "con",
        "a b",
        "a/b/c/d/e/f/g/h",
    ] {
        assert!(TemplateName::new(bad).is_err(), "{bad}");
    }
    assert!(TemplateName::new("a/b/c/d/e/f/g").is_ok());
}

#[test]
fn only_html_files_in_templates_are_templates() {
    for path in [
        "templates/post.txt",
        "templates/post.htm",
        "assets/post.html",
        "extension.toml",
        "templates/post.HTML",
    ] {
        let path = PackagePath::new(path).unwrap();
        assert_eq!(TemplateName::of(&path), None, "{path}");
    }
}

#[test]
fn only_fields_can_be_put_together() {
    let one = Value::fields([("a", Value::Integer(1)), ("b", Value::Integer(1))]);
    let two = Value::fields([("b", Value::Integer(2))]);
    let both = Value::fields([("a", Value::Integer(1)), ("b", Value::Integer(2))]);
    assert_eq!(one.and(&two), both);
    let number = Value::Integer(3);
    assert_eq!(one.and(&number), one);
    assert_eq!(number.and(&one), number);
}

#[test]
fn fields_are_kept_in_the_order_of_their_names() {
    let fields = Value::fields([
        ("b", Value::Integer(2)),
        ("a", Value::text("one")),
        ("b", Value::Bool(true)),
    ]);
    let names: Vec<_> = match &fields {
        Value::Fields(fields) => fields.keys().map(String::as_str).collect(),
        _ => Vec::new(),
    };
    assert_eq!(names, ["a", "b"]);
    let expected = [("a", Value::text("one")), ("b", Value::Bool(true))]
        .map(|(name, value)| (name.to_owned(), value));
    assert_eq!(fields, Value::Fields(BTreeMap::from(expected).into()));
}

#[test]
fn a_value_gives_what_it_is_made_of() {
    let html = Value::Html(CleanedHtml::from(RenderedContent {
        html: "<b>a</b>".to_owned(),
        outline: Vec::new(),
    }));
    let list = Value::list([Value::text("a"), html.clone()]);
    let fields = Value::fields([("b", list.clone())]);
    assert!(fields.members().eq([("b", &list)]));
    assert_eq!(list.members().count(), 0);
    assert!(list.entries().eq([&Value::text("a"), &html]));
    assert_eq!(fields.entries().count(), 0);
    assert_eq!(Value::text("a").written(), Some("a"));
    assert_eq!(html.written(), Some("<b>a</b>"));
    assert_eq!(list.written(), None);
}

#[test]
fn a_decimal_is_finite() {
    assert_eq!(Decimal::new(-0.25).unwrap().get(), -0.25);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(Decimal::new(bad), Err(InvalidValue::NotFinite));
    }
}

#[test]
fn cleaned_html_is_made_only_from_rendered_content() {
    let rendered = RenderedContent {
        html: "<p>Hi</p>".to_owned(),
        outline: Vec::new(),
    };
    let cleaned = CleanedHtml::from(rendered);
    assert_eq!(cleaned.as_str(), "<p>Hi</p>");
    assert_eq!(
        Value::Html(cleaned.clone()),
        Value::Html(CleanedHtml::from(RenderedContent {
            html: "<p>Hi</p>".to_owned(),
            outline: Vec::new(),
        }))
    );
}

#[test]
fn an_xml_template_keeps_its_ending_in_its_name() {
    let name = TemplateName::new("feeds/rss.xml").unwrap();
    assert_eq!(name.file(), "templates/feeds/rss.xml");
    assert!(name.is_xml());
    let path = PackagePath::new("templates/feeds/rss.xml").unwrap();
    assert_eq!(TemplateName::of(&path), Some(name));
    let html = TemplateName::new("feeds/xml").unwrap();
    assert_eq!(html.file(), "templates/feeds/xml.html");
    assert!(!html.is_xml());
    // Its name would be that of an XML template.
    let both = PackagePath::new("templates/feed.xml.html").unwrap();
    assert_eq!(TemplateName::of(&both), None);
}

#[test]
fn the_limits_are_those_of_the_research() {
    assert_eq!(TemplateLimits::TEMPLATE, 1 << 20);
    assert_eq!(TemplateLimits::TEMPLATES, 1_000);
    assert_eq!(TemplateLimits::NESTING, 64);
    assert_eq!(TemplateLimits::DEPTH, 32);
    assert_eq!(TemplateLimits::OUTPUT, 8 << 20);
    assert_eq!(TemplateLimits::WORK, 2_000_000);
    assert_eq!(TemplateLimits::RANGE, 10_000);
}

#[test]
fn the_filters_and_tests_are_those_of_the_research() {
    let filters: Vec<_> = FILTERS.iter().map(|filter| filter.name).collect();
    assert_eq!(
        filters,
        [
            "default",
            "length",
            "lower",
            "upper",
            "trim",
            "truncate",
            "join",
            "first",
            "last",
            "items",
            "date",
            "rss_date",
            "atom_date",
            "number",
            "urlencode",
            "css",
            "escape",
            "e"
        ]
    );
    let tests: Vec<_> = TESTS.iter().map(|test| test.name).collect();
    assert_eq!(
        tests,
        ["defined", "undefined", "none", "empty", "even", "odd", "in"]
    );
    assert!(FILTERS.iter().chain(TESTS).all(|one| !one.gives.is_empty()));
}

#[test]
fn a_failure_says_why_and_where_and_nothing_more() {
    let reasons = [
        (RenderReason::TooLarge, "too-large", "the page is too large"),
        (
            RenderReason::TooMuchWork,
            "too-much-work",
            "the template did too much work",
        ),
        (
            RenderReason::WrongKind,
            "wrong-kind",
            "a value is not of the kind that its use needs",
        ),
        (
            RenderReason::NoTemplate,
            "no-template",
            "the theme has no such template",
        ),
    ];
    for (reason, name, says) in reasons {
        assert_eq!(reason.as_str(), name);
        assert_eq!(reason.to_string(), name);
        assert_eq!(reason.says(), says);
        let mut failure = RenderFailure {
            reason,
            template: TemplateName::new("post").unwrap(),
            original: false,
            line: 3,
            column: 7,
        };
        assert_eq!(failure.to_string(), format!("post:3:7: {says}"));
        failure.original = true;
        assert_eq!(failure.to_string(), format!("parent:post:3:7: {says}"));
    }
}
