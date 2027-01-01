//! Nothing in content can harm a visitor (SC-002).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};

use adapter_markup::{Insertions, Markdown};
use application::markup::{ContentMarkup, Excess, LinkAnswer, MarkupRules};
use application::proposals::{InsertionMarkup, PagePlaces};
use domain::html::{AddressUse, AttributeName, ElementName, PermittedHtml, RenderedContent};
use proptest::prelude::*;

use crate::reader::{Piece, pieces};

/// Attacks, each a body. `ALERT` stands for what an attacker wants to run.
const ATTACKS: &str = include_str!("../data/attacks.txt");

/// Elements without an end tag.
const VOID: [&str; 10] = [
    "area", "br", "col", "hr", "img", "input", "source", "track", "wbr", "keygen",
];

/// Elements that no setting may let through.
const NEVER: [&str; 24] = [
    "script",
    "style",
    "object",
    "embed",
    "applet",
    "param",
    "base",
    "meta",
    "link",
    "title",
    "head",
    "body",
    "html",
    "frame",
    "frameset",
    "noframes",
    "noscript",
    "noembed",
    "template",
    "xmp",
    "plaintext",
    "svg",
    "math",
    "animate",
];

pub fn render(body: &str, permitted: &PermittedHtml) -> RenderedContent {
    Markdown
        .render(body, MarkupRules::html(permitted), |written: &str, _| {
            LinkAnswer::Leads(written.to_owned())
        })
        .unwrap_or_default()
        .content
}

/// The schemes a browser could read at the start of `address`, with what it ignores taken out.
fn scheme(address: &str) -> Option<String> {
    let address: String = address
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .collect();
    let (scheme, _) = address.split_once(':')?;
    (!scheme.contains(['/', '?', '#'])).then(|| scheme.to_ascii_lowercase())
}

/// What is wrong with `html`, read without any code of the adapter; nothing when it is safe.
fn harm(html: &str, permitted: &PermittedHtml) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut open: Vec<String> = Vec::new();
    for piece in pieces(html) {
        match piece {
            Piece::Open(name, attributes) => {
                if NEVER.contains(&name.as_str()) || !permitted.permits(&name) {
                    wrong.push(format!("element {name}"));
                }
                let list = ["ul", "ol", "menu", "dl"];
                if ["li", "dd", "dt"].contains(&name.as_str())
                    && !open.iter().any(|around| list.contains(&around.as_str()))
                {
                    wrong.push(format!("{name} outside a list"));
                }
                for (attribute, value) in attributes {
                    if attribute.starts_with("on")
                        || ["srcdoc", "ping", "http-equiv"].contains(&attribute.as_str())
                        || !permitted.permits_attribute(&name, &attribute, &value)
                    {
                        wrong.push(format!("attribute {attribute} of {name}"));
                    }
                    let allowed: &[&str] = match attribute.as_str() {
                        "href" | "cite" | "action" | "formaction" | "longdesc" => {
                            &["https", "http", "mailto", "tel"]
                        }
                        "src" | "poster" | "background" | "data" => &["https"],
                        _ => continue,
                    };
                    if scheme(&value).is_some_and(|scheme| !allowed.contains(&scheme.as_str())) {
                        wrong.push(format!("address {value} of {name}"));
                    }
                }
                if !VOID.contains(&name.as_str()) {
                    open.push(name);
                }
            }
            Piece::Close(name) => {
                if open.pop().as_ref() != Some(&name) {
                    wrong.push(format!("end of {name}"));
                }
            }
            Piece::Text(_) => {}
            Piece::Other => wrong.push("a comment".to_owned()),
        }
    }
    wrong.extend(open.into_iter().map(|name| format!("open {name}")));
    wrong
}

/// Whether a sanitizer with the same list leaves `content` as it is, by itself, and inside a list
/// entry of a theme, whose elements must stay as they were too.
fn unchanged(content: &RenderedContent, permitted: &PermittedHtml) -> Result<(), String> {
    let theme = |html: &str| {
        ammonia::Builder::new()
            .tags(permitted.elements().chain(["main"]).collect())
            .clean_content_tags(std::collections::HashSet::new())
            .tag_attributes(
                permitted
                    .elements()
                    .map(|element| (element, permitted.attributes(element).collect()))
                    .collect(),
            )
            .generic_attributes(permitted.attributes_everywhere().collect())
            .link_rel(None)
            .clean(html)
            .to_string()
    };
    let alone = theme(&content.html);
    if alone != content.html {
        return Err(format!("{:?}\nbecame {alone:?}", content.html));
    }
    let around = format!(
        "<main><ul><li>{}</li><li>after</li></ul></main>",
        content.html
    );
    let inside = theme(&around);
    if inside == around {
        Ok(())
    } else {
        Err(format!("{around:?}\nbecame {inside:?}"))
    }
}

/// The built-in list with everything a site may add.
fn everything() -> PermittedHtml {
    let names = |names: &[&str]| -> BTreeSet<AttributeName> {
        names
            .iter()
            .map(|name| AttributeName::parse(name).unwrap())
            .collect()
    };
    let elements = [
        ("iframe", &["src", "width", "allow"][..]),
        ("video", &["src", "poster", "controls"]),
        ("audio", &["src", "controls"]),
        ("source", &["src", "srcset", "type"]),
        ("form", &["action", "method"]),
        ("button", &["type", "formaction"]),
        ("input", &["type", "name", "value"]),
        ("textarea", &["name"]),
        ("select", &["name"]),
        ("option", &["value"]),
        ("label", &["for"]),
        ("nav", &[]),
        ("font", &["color"]),
    ];
    PermittedHtml::built_in()
        .with(
            names(&["class", "style", "role"]),
            elements
                .iter()
                .map(|(element, attributes)| {
                    (ElementName::parse(element).unwrap(), names(attributes))
                })
                .collect::<BTreeMap<_, _>>(),
        )
        .unwrap()
}

#[test]
fn no_attack_of_the_catalogue_gets_through() {
    let attacks: Vec<&str> = ATTACKS
        .split("\n%%\n")
        .map(str::trim_end)
        .filter(|attack| !attack.is_empty())
        .collect();
    assert!(attacks.len() >= 100, "only {} attacks", attacks.len());
    for permitted in [PermittedHtml::built_in(), everything()] {
        for attack in &attacks {
            let content = render(attack, &permitted);
            assert_eq!(
                harm(&content.html, &permitted),
                Vec::<String>::new(),
                "{attack}\ngave {}",
                content.html
            );
            assert_eq!(unchanged(&content, &permitted), Ok(()), "{attack}");
        }
    }
}

/// Names of elements, permitted or not, that a browser treats in a way of their own.
fn element() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "a",
        "b",
        "i",
        "p",
        "div",
        "li",
        "ul",
        "ol",
        "dl",
        "dt",
        "dd",
        "table",
        "tbody",
        "tr",
        "td",
        "th",
        "caption",
        "col",
        "colgroup",
        "pre",
        "code",
        "h1",
        "h2",
        "span",
        "details",
        "summary",
        "ruby",
        "rt",
        "img",
        "br",
        "hr",
        "input",
        "iframe",
        "video",
        "form",
        "button",
        "select",
        "option",
        "textarea",
        "font",
        "nobr",
        "svg",
        "math",
        "mtext",
        "mglyph",
        "foreignObject",
        "desc",
        "title",
        "style",
        "script",
        "noscript",
        "template",
        "plaintext",
        "xmp",
        "base",
        "body",
        "html",
        "marquee",
        "annotation-xml",
        "section",
        "blockquote",
    ])
}

/// Attributes, harmless and not.
fn attribute() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "",
        " href=\"javascript:ALERT\"",
        " href=/a",
        " src='data:text/html,x'",
        " src=https://example.com/x",
        " onclick=ALERT",
        " style=\"color: red; position: fixed\"",
        " style=\"background: url(https://example.com)\"",
        " id=x",
        " id=\"a b\"",
        " class=\"footnotes\"",
        " type=checkbox disabled",
        " type=image",
        " srcset=\"/a 1x, javascript:ALERT 2x\"",
        " title=\"<img src=x onerror=ALERT>\"",
        " title=\"&quot;><script>\"",
        " encoding=text/html",
    ])
}

/// Parts that generated bodies are made of.
fn part() -> impl Strategy<Value = String> {
    let other = prop::sample::select(vec![
        "\n",
        "\n\n",
        " ",
        "text",
        "*",
        "**",
        "_",
        "`",
        "```\n",
        "> ",
        "- ",
        "1. ",
        "    ",
        "# ",
        "[x](",
        ")",
        "[x]",
        "![y](z)",
        "|a|b|\n|-|-|\n|c|d|\n",
        "<!--",
        "-->",
        "<![CDATA[",
        "]]>",
        "<?",
        "?>",
        "<",
        ">",
        "</",
        "\"",
        "'",
        "&lt;",
        "&#60;",
        "&amp;",
        "&",
        "\u{a0}",
        "é",
        "\0",
        "\t",
        "\r\n",
        "[^1]",
        "[^1]: note\n",
        "~~",
        "- [ ] ",
        "<https://example.com>",
    ]);
    prop_oneof![
        3 => (element(), attribute()).prop_map(|(name, with)| format!("<{name}{with}>")),
        2 => element().prop_map(|name| format!("</{name}>")),
        3 => other.prop_map(str::to_owned),
    ]
}

pub fn body() -> impl Strategy<Value = String> {
    prop::collection::vec(part(), 0..24).prop_map(|parts| parts.concat())
}

/// Additions a site may make: any part of `everything`, or all names at random.
pub fn additions() -> impl Strategy<Value = PermittedHtml> {
    let names = |names: &'static [&'static str]| {
        prop::collection::btree_set(prop::sample::select(names), 0..4)
    };
    let attributes = || {
        names(&[
            "class",
            "style",
            "src",
            "srcset",
            "poster",
            "action",
            "formaction",
            "type",
            "onclick",
            "srcdoc",
            "ping",
            "name",
            "value",
            "href",
            "background",
            "data",
        ])
    };
    let elements = prop::collection::btree_map(
        prop::sample::select(vec![
            "iframe", "video", "form", "button", "input", "select", "option", "textarea", "font",
            "nobr", "marquee", "a", "p", "td", "li", "script", "svg", "template", "nav", "center",
        ]),
        attributes(),
        0..8,
    );
    let parsed = |names: BTreeSet<&str>| -> BTreeSet<AttributeName> {
        names
            .into_iter()
            .filter_map(|name| AttributeName::parse(name).ok())
            .collect()
    };
    (attributes(), elements).prop_map(move |(everywhere, elements)| {
        let elements = elements
            .into_iter()
            .filter_map(|(name, own)| Some((ElementName::parse(name).ok()?, parsed(own))))
            .collect();
        PermittedHtml::built_in()
            .with(parsed(everywhere), elements)
            .unwrap()
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, ..ProptestConfig::default() })]

    #[test]
    fn no_generated_body_gets_through(
        body in body(),
        permitted in additions(),
        leads in any::<bool>(),
    ) {
        let content = Markdown
            .render(&body, MarkupRules::html(&permitted), |written: &str, _| if leads {
                LinkAnswer::Leads(written.to_owned())
            } else {
                LinkAnswer::Nowhere
            })
            .unwrap_or_default()
            .content;
        prop_assert!(leads || !content.html.contains("href=\"/a"), "{}", content.html);
        prop_assert_eq!(harm(&content.html, &permitted), Vec::<String>::new(), "{}", content.html);
        prop_assert_eq!(unchanged(&content, &permitted), Ok(()));
    }
}

#[test]
fn what_a_site_permits_stays_within_the_rules() {
    let html = |body: &str| render(body, &everything()).html;
    assert_eq!(
        html("<iframe src=\"https://example.com/v\" srcdoc=\"x\">in</iframe>"),
        "<iframe src=\"https://example.com/v\"></iframe>\n"
    );
    assert_eq!(
        html("<p style=\"color: red; position: fixed\">x</p>"),
        "<p style=\"color:red\">x</p>\n"
    );
    assert_eq!(
        html("a <textarea>b</textarea> c"),
        "<p>a <textarea></textarea> c</p>\n"
    );
    assert_eq!(
        html("<input type=\"text\" name=\"q\">"),
        "<input type=\"text\" name=\"q\">\n"
    );
}

#[test]
fn an_address_is_judged_again_after_it_is_answered() {
    let content = Markdown
        .render(
            "[a](b) ![c](d)",
            MarkupRules::html(&PermittedHtml::built_in()),
            |_: &str, used| {
                LinkAnswer::Leads(match used {
                    AddressUse::Link => "javascript:ALERT".to_owned(),
                    AddressUse::Load => "http://example.com/x.png".to_owned(),
                })
            },
        )
        .unwrap();
    assert_eq!(content.content.html, "<p><a>a</a> <img alt=\"c\"></p>\n");
}

/// What stands before a tag, and was taken for something that goes on over it.
const BEFORE: [&str; 12] = [
    "",
    "<!-- a -->",
    "<!-- a --!>",
    "<!-->",
    "<!--->",
    "<!--!> --!>",
    "</\"<!-- >",
    "</ <!-- >",
    "<!a <!-- >",
    "<script><!--<script></script><!-- </script></script>",
    "<style></stylesheet></style>",
    "<textarea></textareas <!-- </textarea>",
];

/// Reading a tag takes time by the square of the number of its attributes, so nothing may hide one that has
/// too many (specs/089-page-feed-repairs research R8).
#[test]
fn nothing_hides_a_tag_with_too_many_attributes() {
    let permitted = PermittedHtml::built_in();
    let tag = |count: usize| {
        let names = (0..count)
            .map(|n| format!(" a{n}"))
            .collect::<Vec<_>>()
            .concat();
        format!("<b{names}>a</b>")
    };
    for before in BEFORE {
        let excess = |count: usize| {
            let body = format!("<div>{before}{}</div>", tag(count));
            Markdown
                .inspect(&body, MarkupRules::html(&permitted))
                .excess
        };
        assert_eq!(excess(101), Some(Excess::Attributes), "{before}");
        assert_eq!(excess(100), None, "{before}");
        let page = |count: usize| {
            let page = format!(
                "<html><head>{before}</head><body>{}</body></html>",
                tag(count)
            );
            Insertions.places(&page)
        };
        assert_eq!(page(1_001), PagePlaces::default(), "{before}");
        assert_ne!(page(1_000), PagePlaces::default(), "{before}");
    }
    for before in BEFORE
        .iter()
        .filter(|before| !before.contains("t>") && !before.contains("sty"))
    {
        let snippet = |tag: &str| Insertions.snippet(&format!("{before}{tag}"), &permitted);
        assert_eq!(snippet(&tag(101)), None, "{before}");
        let titles = format!("<b{}>a</b>", " title=a".repeat(100));
        assert_eq!(
            snippet(&titles).is_some(),
            !before.contains("area"),
            "{before}"
        );
    }
}

/// Cleaning a style once stopped the program when about 76 brackets were within each other
/// (RUSTSEC-2026-0756). Content, and what a plugin inserts, may have them where a site permits styles.
#[test]
fn brackets_within_each_other_in_a_style_do_no_harm() {
    let permitted = everything();
    for name in ["", "a", "calc", "rgb"] {
        for (open, close) in [("(", ")"), ("[", "]"), ("{", "}")] {
            for count in [10, 75, 76, 77, 100, 1_000] {
                for close in ["", close] {
                    let (open, close) =
                        (format!("{name}{open}").repeat(count), close.repeat(count));
                    let html = format!("<p style=\"color: {open}{close}; width: 1px\">x</p>");
                    let content = render(&html, &permitted);
                    assert_eq!(harm(&content.html, &permitted), Vec::<String>::new());
                    let _ = Insertions.snippet(&html, &permitted);
                }
            }
        }
    }
}

/// What the guide says of styles (docs/guide/content.md): functions of CSS that are not known go, with what
/// follows them.
#[test]
fn a_style_keeps_the_functions_that_are_known() {
    let style = |declarations: &str| {
        render(&format!("<p style=\"{declarations}\">x</p>"), &everything()).html
    };
    for kept in [
        "color:rgb(1, 2, 3)",
        "width:calc(100% - 2px)",
        "width:min(10px, 50%)",
    ] {
        let spaceless = |text: &str| text.replace(' ', "");
        let html = style(kept);
        assert!(spaceless(&html).contains(&spaceless(kept)), "{html}");
    }
    let html = style("width: 1px; color: var(--brand); height: 2px");
    assert_eq!(html, "<p style=\"width:1px;color:var(\">x</p>\n");
}
