//! The HTML a site permits (specs/016-content-rendering data-model.md `domain::html`, research R8).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};

use domain::configuration::InvalidValue;
use domain::html::{
    AddressUse, AttributeName, ElementName, HtmxUse, MAX_ADDITIONS, PermittedHtml, htmx_use,
};
use proptest::prelude::*;

fn element(name: &str) -> ElementName {
    ElementName::parse(name).unwrap()
}

fn attributes(names: &[&str]) -> BTreeSet<AttributeName> {
    names
        .iter()
        .map(|name| AttributeName::parse(name).unwrap())
        .collect()
}

fn with(everywhere: &[&str], elements: &[(&str, &[&str])]) -> Result<PermittedHtml, InvalidValue> {
    PermittedHtml::built_in().with(
        attributes(everywhere),
        elements
            .iter()
            .map(|(name, names)| (element(name), attributes(names)))
            .collect(),
    )
}

/// Whether `result` was refused for a reason that holds `part`.
fn refused<T: std::fmt::Debug>(result: &Result<T, InvalidValue>, part: &str) -> bool {
    matches!(result, Err(InvalidValue::BadHtml { reason }) if reason.contains(part))
}

const BUILT_IN: &str = "a abbr b bdi bdo blockquote br caption cite code col colgroup dd del \
    details dfn div dl dt em figcaption figure h1 h2 h3 h4 h5 h6 hr i img input ins kbd li mark ol \
    p pre q rp rt ruby s samp section small span strong sub summary sup table tbody td tfoot th \
    thead time tr u ul var wbr";

#[test]
fn the_built_in_list_is_text_structure_and_nothing_else() {
    let built_in = PermittedHtml::built_in();
    assert_eq!(PermittedHtml::default(), built_in);
    let names: Vec<&str> = built_in.elements().collect();
    assert_eq!(names, BUILT_IN.split_whitespace().collect::<Vec<_>>());
    for name in BUILT_IN.split_whitespace() {
        assert!(built_in.permits(name), "{name}");
    }
    for name in [
        "script", "style", "iframe", "form", "audio", "video", "svg", "x-y", "",
    ] {
        assert!(!built_in.permits(name), "{name}");
    }
}

#[test]
fn each_built_in_element_has_its_own_attributes() {
    let built_in = PermittedHtml::built_in();
    for (name, attribute, value) in [
        ("p", "id", "team"),
        ("p", "lang", "de"),
        ("a", "href", "/x/"),
        ("img", "srcset", "/a.png 2x"),
        ("th", "scope", "row"),
        ("ol", "start", "3"),
        ("details", "open", ""),
        ("code", "class", "language-rust"),
        ("input", "type", "checkbox"),
        ("input", "checked", ""),
        ("sup", "class", "footnote-ref"),
        ("a", "class", "footnote-backref"),
        ("section", "class", "footnotes"),
        ("a", "data-footnote-ref", ""),
    ] {
        assert!(
            built_in.permits_attribute(name, attribute, value),
            "{name} {attribute}"
        );
        let everywhere = ["id", "lang"].contains(&attribute);
        let own = built_in.attributes(name).any(|found| found == attribute);
        let shared = built_in
            .attributes_everywhere()
            .any(|found| found == attribute);
        assert_eq!(
            (own, shared),
            (!everywhere, everywhere),
            "{name} {attribute}"
        );
    }
    for (name, attribute, value) in [
        ("p", "class", "big"),
        ("p", "style", "color: red"),
        ("p", "onclick", "x()"),
        ("p", "href", "/x/"),
        ("td", "scope", "row"),
        ("code", "class", "big"),
        ("code", "class", "language-a overlay"),
        ("input", "type", "password"),
        ("a", "class", "footnotes"),
        ("p", "id", ""),
        ("p", "id", "a b"),
        ("script", "id", "x"),
    ] {
        assert!(
            !built_in.permits_attribute(name, attribute, value),
            "{name} {attribute}"
        );
    }
}

#[test]
fn a_site_adds_elements_and_attributes() {
    let permitted = with(
        &["class"],
        &[("iframe", &["src", "width"]), ("p", &["style"])],
    )
    .unwrap();
    assert!(permitted.permits("iframe"));
    assert!(permitted.permits_attribute("iframe", "src", "https://example.com/"));
    assert!(permitted.permits_attribute("iframe", "class", "x"));
    assert!(!permitted.permits_attribute("iframe", "height", "3"));
    assert!(permitted.permits_attribute("p", "class", "anything at all"));
    assert!(permitted.permits_attribute("p", "style", "color: red"));
    assert!(permitted.permits_attribute("p", "lang", "de"));
    assert!(!permitted.permits_attribute("li", "style", "color: red"));
    // What the built-in list gives an element stays.
    let more = with(&[], &[("a", &["target"])]).unwrap();
    assert!(more.permits_attribute("a", "href", "/"));
    assert!(more.permits_attribute("a", "target", "_blank"));
}

#[test]
fn an_inline_style_keeps_to_text_colour_and_size_and_loads_nothing() {
    let permitted = with(&["style"], &[]).unwrap();
    for value in ["background-color: url(x)", "color: URL(x)", "c\\6flor: red"] {
        assert!(!permitted.permits_attribute("p", "style", value), "{value}");
    }
    for property in [
        "color",
        "background-color",
        "text-align",
        "width",
        "font-size",
    ] {
        assert!(PermittedHtml::permits_style(property), "{property}");
    }
    for property in [
        "position",
        "background",
        "z-index",
        "content",
        "--x",
        "margin",
    ] {
        assert!(!PermittedHtml::permits_style(property), "{property}");
    }
}

#[test]
fn what_runs_script_or_changes_the_page_can_never_be_permitted() {
    for (name, reason) in [
        ("script", "runs script"),
        ("style", "whole page"),
        ("object", "plug-in"),
        ("embed", "plug-in"),
        ("applet", "plug-in"),
        ("param", "plug-in"),
        ("base", "head"),
        ("meta", "head"),
        ("link", "head"),
        ("title", "head"),
        ("head", "whole page"),
        ("body", "whole page"),
        ("html", "whole page"),
        ("frame", "whole page"),
        ("frameset", "whole page"),
        ("noframes", "reads its content"),
        ("noscript", "reads its content"),
        ("noembed", "reads its content"),
        ("template", "reads its content"),
        ("xmp", "reads its content"),
        ("plaintext", "reads its content"),
        ("svg", "not an HTML element"),
        ("math", "not an HTML element"),
        ("x-card", "not an HTML element"),
        ("blink", "not an HTML element"),
        ("IFRAME", "lowercase"),
        ("", "not an HTML element"),
    ] {
        assert!(refused(&ElementName::parse(name), reason), "{name}");
    }
    for (name, reason) in [
        ("onclick", "runs script"),
        ("on", "runs script"),
        ("srcdoc", "whole document"),
        ("ping", "reports"),
        ("http-equiv", "changes the page"),
        ("", "must be"),
        ("Class", "must be"),
        ("a b", "must be"),
        ("xlink:href", "must be"),
    ] {
        assert!(refused(&AttributeName::parse(name), reason), "{name}");
    }
    let longest = "a".repeat(64);
    assert_eq!(
        AttributeName::parse(&longest).unwrap().as_str(),
        longest.as_str()
    );
    assert!(refused(&AttributeName::parse(&"a".repeat(65)), "must be"));
    assert_eq!(element("iframe").as_str(), "iframe");
}

/// specs/089-page-feed-repairs contracts/library-api.md.
#[test]
fn what_an_attribute_of_htmx_holds_is_known_with_and_without_data() {
    let code = "hx-on hx-on:click hx-on::after-request hx-on--load hx-on-click hx-vals hx-vars hx-headers \
        hx-request hx-trigger hx-sse hx-ws";
    let address = "hx-get hx-post hx-put hx-patch hx-delete hx-push-url hx-replace-url sse-connect ws-connect";
    for (names, held) in [(code, HtmxUse::Code), (address, HtmxUse::Address)] {
        for name in names.split_whitespace() {
            let with = format!("data-{name}");
            assert_eq!(htmx_use(name), Some(held), "{name}");
            assert_eq!(htmx_use(&with), Some(held), "{with}");
            for name in [name, &with].into_iter().filter(|name| !name.contains(':')) {
                let parsed = AttributeName::parse(name);
                assert_eq!(
                    refused(&parsed, "it runs script"),
                    held == HtmxUse::Code,
                    "{name}"
                );
                assert_eq!(parsed.is_ok(), held == HtmxUse::Address, "{name}");
            }
        }
    }
    let others = "hx-target hx-only hx-valsx hx-get-x hx data-on data-id data-data-hx-on x-hx-on hx-swap sse-swap \
        ws-send href onclick data-";
    for name in others.split_whitespace().chain([""]) {
        assert_eq!(htmx_use(name), None, "{name}");
    }
}

#[test]
fn a_site_adds_at_most_100_of_each() {
    let many = |count: usize| -> BTreeSet<AttributeName> {
        (0..count)
            .map(|n| AttributeName::parse(&format!("data-{n}")).unwrap())
            .collect()
    };
    let built_in = PermittedHtml::built_in;
    assert!(
        built_in()
            .with(many(MAX_ADDITIONS), BTreeMap::new())
            .is_ok()
    );
    let too_many = built_in().with(many(MAX_ADDITIONS + 1), BTreeMap::new());
    assert!(refused(&too_many, "at most 100"));
    let one = |count| BTreeMap::from([(element("nav"), many(count))]);
    assert!(built_in().with(BTreeSet::new(), one(MAX_ADDITIONS)).is_ok());
    let too_many = built_in().with(BTreeSet::new(), one(MAX_ADDITIONS + 1));
    assert!(refused(&too_many, "at most 100"));
}

#[test]
fn attributes_that_hold_an_address_say_what_for() {
    let of = |name: &str| AttributeName::parse(name).unwrap().address_use();
    for name in ["href", "action", "formaction", "cite", "longdesc"] {
        assert_eq!(of(name), Some(AddressUse::Link), "{name}");
    }
    for name in ["src", "srcset", "poster", "background", "data", "lowsrc"] {
        assert_eq!(of(name), Some(AddressUse::Load), "{name}");
    }
    assert_eq!(of("title"), None);
}

#[test]
fn an_address_is_accepted_for_its_use_only() {
    for address in [
        "#team",
        "/about/#x",
        "/",
        "https://example.com/a?b#c",
        "HTTPS://example.com",
        "http://example.com/",
        "mailto:a@example.com",
        "tel:+4912345",
    ] {
        assert!(AddressUse::Link.accepts(address), "{address}");
    }
    for address in ["/media/a.png", "https://example.com/a.png"] {
        assert!(AddressUse::Load.accepts(address), "{address}");
    }
    for address in [
        "",
        "about.md",
        "//evil.example/",
        "/\\evil.example/",
        "/\t/evil.example/",
        " https://example.com/",
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "java\nscript:alert(1)",
        "data:text/html,x",
        "https://a:b@example.com/",
        "https://a@example.com/",
        "https://",
        "vbscript:x",
        ":x",
        "1a:x",
    ] {
        assert!(!AddressUse::Link.accepts(address), "{address:?}");
        assert!(!AddressUse::Load.accepts(address), "{address:?}");
    }
    for address in [
        "#x",
        "http://example.com/a.png",
        "mailto:a@example.com",
        "tel:1",
    ] {
        assert!(!AddressUse::Load.accepts(address), "{address}");
    }
}

#[test]
fn only_names_html_has_are_known() {
    for name in ["iframe", "script", "wbr"] {
        assert_eq!(ElementName::known(name), Some(name));
    }
    assert_eq!(ElementName::known("string"), None);
    for name in ["onclick", "srcdoc", "class"] {
        assert_eq!(AttributeName::known(name), Some(name));
    }
    assert_eq!(AttributeName::known("secret"), None);
}

#[test]
fn additions_are_listed_for_the_fingerprint() {
    assert_eq!(PermittedHtml::built_in().additions(), Vec::new());
    let permitted = with(&["class"], &[("iframe", &["src", "width"]), ("nav", &[])]).unwrap();
    assert_eq!(
        permitted.additions(),
        [
            ("html.attributes".to_owned(), "class".to_owned()),
            ("html.elements.iframe".to_owned(), "src width".to_owned()),
            ("html.elements.nav".to_owned(), String::new()),
        ]
    );
}

proptest! {
    /// No set of additions permits what can never be permitted (SC-002).
    #[test]
    fn no_additions_permit_the_refused(
        names in prop::collection::btree_set("[a-z]{1,9}|on[a-z]{1,5}|srcdoc|ping|script|iframe", 0..20),
    ) {
        let attributes: BTreeSet<_> =
            names.iter().filter_map(|name| AttributeName::parse(name).ok()).collect();
        let elements = names
            .iter()
            .filter_map(|name| ElementName::parse(name).ok())
            .map(|name| (name, attributes.clone()))
            .collect();
        let permitted = PermittedHtml::built_in().with(attributes, elements).unwrap();
        for name in ["script", "style", "object", "embed", "base", "meta", "template", "svg"] {
            prop_assert!(!permitted.permits(name));
        }
        for element in permitted.elements() {
            for attribute in permitted.attributes(element).chain(permitted.attributes_everywhere()) {
                prop_assert!(!attribute.starts_with("on") && attribute != "srcdoc" && attribute != "ping");
            }
        }
    }
}
