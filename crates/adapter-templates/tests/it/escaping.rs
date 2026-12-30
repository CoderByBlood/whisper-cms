//! Each output is escaped for its place in the HTML, at the edges of the guard's state machine
//! (specs/023-template-engine/data-model.md, States of escaping).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use adapter_templates::Templates;
use application::configuration::ProblemCode;
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::html::RenderedContent;
use domain::template::{CleanedHtml, Decimal, TemplateLanguage, TemplateName, Value};
use proptest::prelude::*;
use testkit::random_templates::{HOSTILE, Piece, template};

use crate::reader::pieces;

/// What escaping `<"'&>` gives.
const ESCAPED: &str = "&lt;&quot;&#39;&amp;&gt;";

/// The output of the template `text`, or the codes of its problems.
fn render(text: &str) -> Result<String, Vec<ProblemCode>> {
    render_with(text, &Value::text("<\"'&>"))
}

/// The same with the value `x`. A rendering that stops has no codes.
pub fn render_with(text: &str, x: &Value) -> Result<String, Vec<ProblemCode>> {
    render_as("page", text, x)
}

/// The same for the template called `name`.
pub fn render_as(name: &str, text: &str, x: &Value) -> Result<String, Vec<ProblemCode>> {
    let name = TemplateName::new(name).map_err(|_| Vec::new())?;
    let file = name.file();
    let sources = [TemplateSource {
        name: &name,
        file: Path::new(&file),
        text: text.as_bytes(),
        original: false,
    }];
    let html = CleanedHtml::from(RenderedContent {
        html: "<b>cleaned</b>".to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    });
    let context = Value::fields([
        ("x", x.clone()),
        ("evil", Value::text("javascript:alert(1)")),
        ("body", Value::Html(html)),
    ]);
    let compiled = Templates
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .map_err(|problems| {
            problems
                .iter()
                .map(|problem| problem.code)
                .collect::<Vec<_>>()
        })?;
    let mut out = String::new();
    Templates
        .render(
            &compiled,
            &name,
            &context,
            &RenderSettings::new(&TimeZoneName::utc()),
            &mut out,
        )
        .map_err(|_| Vec::new())?;
    Ok(out)
}

#[test]
fn rcdata_escapes_everything_whatever_the_case_of_its_tag() {
    assert_eq!(
        render("<TITLE>{{ body }}</TITLE><TextArea>{{ x }}</TextArea>{{ body }}"),
        Ok(format!(
            "<TITLE>&lt;b&gt;cleaned&lt;/b&gt;</TITLE><TextArea>{ESCAPED}</TextArea><b>cleaned</b>"
        ))
    );
}

#[test]
fn quoted_attributes_escape_both_quotes() {
    assert_eq!(
        render("<p title=\"{{ x }}\" class='{{ x }}' data-a = \"{{ body }}\"></p>"),
        Ok(format!(
            "<p title=\"{ESCAPED}\" class='{ESCAPED}' data-a = \"&lt;b&gt;cleaned&lt;/b&gt;\"></p>"
        ))
    );
}

#[test]
fn addresses_are_checked_whatever_the_case_or_the_quotes() {
    let invalid = "about:invalid#whisper";
    assert_eq!(
        render(
            "<A HREF='{{ evil }}'></A><svg><a xlink:href=\"{{ evil }}\"></a></svg><form action=\"{{ evil }}\">"
        ),
        Ok(format!(
            "<A HREF='{invalid}'></A><svg><a xlink:href=\"{invalid}\"></a></svg><form action=\"{invalid}\">"
        ))
    );
}

#[test]
fn a_value_after_a_static_prefix_cannot_begin_a_scheme() {
    assert_eq!(
        render("<a href=\"&#32;{{ evil }}\"></a><a href=\"/{{ evil }}\"></a>"),
        Ok("<a href=\"&#32;javascript%3Aalert%281%29\"></a><a href=\"/javascript%3Aalert%281%29\"></a>".to_owned())
    );
}

#[test]
fn a_value_after_a_tag_is_text_again() {
    assert_eq!(
        render("<p class=\"a\">{{ x }}</p><br/>{{ x }}<!-- note -->{{ x }}"),
        Ok(format!(
            "<p class=\"a\">{ESCAPED}</p><br/>{ESCAPED}<!-- note -->{ESCAPED}"
        ))
    );
}

#[test]
fn places_where_no_escaper_is_safe_are_refused() {
    for template in [
        "<p class={{ x }}>",
        "<p onclick=\"{{ x }}\">",
        "<P STYLE=\"{{ x }}\">",
        "<iframe srcdoc=\"{{ x }}\"></iframe>",
        "<svg><animate attributeName=\"href\" values=\"{{ x }}\"/></svg>",
        "<script>{{ x }}</script>",
        "<STYLE>{{ x }}</STYLE>",
        "<noscript>{{ x }}</noscript>",
        "<svg><script>{{ x }}</script></svg>",
        "<!-- {{ x }} -->",
        "<{{ x }}>",
        "<p {{ x }}=\"a\">",
        "<!DOCTYPE {{ x }}>",
    ] {
        assert_eq!(
            render(template),
            Err(vec![ProblemCode::TemplateUnsafePlace]),
            "{template}"
        );
    }
}

/// Every kind of value, and what `css` writes for it, if it does not stop the rendering.
fn styles() -> Vec<(Value, Option<&'static str>)> {
    let decimal = |number| Decimal::new(number).map(Value::Decimal).unwrap();
    let html = CleanedHtml::from(RenderedContent {
        html: "#fff".to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    });
    vec![
        (Value::text("#0a84ff"), Some("#0a84ff")),
        (Value::text("#0A84FFcc"), Some("#0a84ffcc")),
        (Value::text("#fA0"), Some("#ffaa00")),
        (Value::text(""), Some("")),
        (Value::Integer(-12), Some("-12")),
        (decimal(1.5), Some("1.5")),
        (decimal(-0.25), Some("-0.25")),
        (Value::text("12"), None),
        (Value::text("red"), None),
        (Value::text("#0a84ff;"), None),
        (Value::text(" #0a84ff"), None),
        (Value::Bool(true), None),
        (Value::Html(html), None),
        (Value::list([Value::text("#0a84ff")]), None),
        (Value::fields([("a", Value::Integer(1))]), None),
    ]
}

#[test]
fn styles_show_colours_and_numbers_and_nothing_else() {
    for (value, shown) in styles() {
        for (before, after) in [
            ("<style>a{b:", "}</style>"),
            ("<STYLE>/* \"", "\" */</STYLE><p title=\"a\">"),
            ("<svg><style>a{b:", "}</style></svg>"),
            ("<p style=\"b:", "\">"),
            ("<p STYLE='", "'>"),
            ("<b>", "</b>"),
            ("<p title=\"", "\">"),
        ] {
            let page = render_with(&format!("{before}{{{{ x|css }}}}{after}"), &value);
            let wanted = shown.map(|shown| format!("{before}{shown}{after}"));
            assert_eq!(page, wanted.ok_or_else(Vec::new), "{before}: {value:?}");
        }
    }
    let missing = render("<style>a{b:{{ gone|css }}{{ gone.deeper|css }}}</style>");
    assert_eq!(missing, Ok("<style>a{b:}</style>".to_owned()));
}

#[test]
fn the_whole_output_of_a_style_is_checked() {
    let color = Value::text("#0a84ff");
    for expression in ["'}</style>' ~ x|css", "'red' or x|css", "x ~ ';' ~ x|css"] {
        for place in ["<style>V</style>", "<p style=\"V\">"] {
            let template = place.replace('V', &format!("{{{{ {expression} }}}}"));
            assert_eq!(render_with(&template, &color), Err(vec![]), "{template}");
        }
    }
    let either = "<style>{{ gone or x|css }}</style>";
    assert_eq!(
        render_with(either, &color),
        Ok("<style>#0a84ff</style>".to_owned())
    );
}

#[test]
fn a_style_needs_css_as_its_last_filter_and_a_place_of_its_own() {
    for template in [
        "<style>{{ x|css|upper }}</style>",
        "<style>{{ x|css() }}</style>",
        "<style>{{ css }}</style>",
        "<style>{{ x.css }}</style>",
        "<style>a</sty{{ x|css }}le></style>",
        "<style>a<{{ x|css }}</style>",
        "<p style={{ x|css }}>",
        "<p onclick=\"{{ x|css }}\">",
        "<iframe srcdoc=\"{{ x|css }}\"></iframe>",
        "<svg><animate values=\"{{ x|css }}\"/></svg>",
        "<script>{{ x|css }}</script>",
        "<!-- {{ x|css }} -->",
        "<noscript>{{ x|css }}</noscript>",
    ] {
        let page = render(template);
        assert_eq!(
            page,
            Err(vec![ProblemCode::TemplateUnsafePlace]),
            "{template}"
        );
    }
}

/// Values for a style: hostile text, whatever text, colours, and numbers.
fn any_value() -> impl Strategy<Value = Value> {
    prop_oneof![
        proptest::sample::select(HOSTILE.to_vec()).prop_map(Value::text),
        any::<String>().prop_map(|text| Value::text(&text)),
        "#[0-9a-fA-F]{0,9}".prop_map(|text| Value::text(&text)),
        any::<i64>().prop_map(Value::Integer),
        any::<f64>()
            .prop_map(|number| Decimal::new(number).map_or(Value::Bool(true), Value::Decimal)),
    ]
}

proptest! {
    /// What a style shows has only the characters of research R5 of specs/029-extension-configuration, and a
    /// browser finds the same page around it.
    #[test]
    fn no_value_leaves_its_style(value in any_value()) {
        let template = "<style>a{b:{{ x|css }}}</style><p style=\"{{ x|css }}\">.</p>";
        if let Ok(page) = render_with(template, &value) {
            let shown = page
                .strip_prefix("<style>a{b:")
                .and_then(|rest| rest.split_once("}</style>"))
                .map(|(shown, _)| shown)
                .unwrap();
            prop_assert!(shown.chars().all(|one| "#0123456789abcdef-.".contains(one)), "{shown}");
            let open = |name: &str, attributes| Piece::Open(name.to_owned(), attributes);
            let style = vec![("style".to_owned(), shown.to_owned())];
            let wanted = vec![
                open("style", vec![]),
                Piece::Text(format!("a{{b:{shown}}}")),
                Piece::Close("style".to_owned()),
                open("p", style),
                Piece::Text(".".to_owned()),
                Piece::Close("p".to_owned()),
            ];
            prop_assert_eq!(pieces(&page), (wanted, 0));
        }
    }
}

#[test]
fn tags_and_attributes_open_in_one_branch_are_refused() {
    for template in [
        "{% if x %}<p class=\"{% endif %}a\">",
        "{% for y in [1] %}<p>{{ y }}<b class=\"{% endfor %}",
        "{% with y = x %}<i title=\"{% endwith %}\">",
    ] {
        assert_eq!(
            render(template),
            Err(vec![ProblemCode::TemplateBranches]),
            "{template}"
        );
    }
}

/// What a reader of XML makes of `written`: its references replaced; `None` when it has a character
/// that would begin markup, end a value in quotes, or be changed by the reader.
fn read_back(written: &str) -> Option<String> {
    let mut read = String::new();
    let mut rest = written;
    while let Some(first) = rest.chars().next() {
        let (one, length) = match first {
            '<' | '>' | '"' | '\'' | '\r' => return None,
            '&' => [
                ("&amp;", '&'),
                ("&lt;", '<'),
                ("&gt;", '>'),
                ("&quot;", '"'),
                ("&#39;", '\''),
                ("&#13;", '\r'),
            ]
            .into_iter()
            .find(|(entity, _)| rest.starts_with(entity))
            .map(|(entity, one)| (one, entity.len()))?,
            other => (other, other.len_utf8()),
        };
        read.push(one);
        rest = rest.get(length..)?;
    }
    Some(read)
}

/// Whether XML 1.0 can hold `one`: its production `Char`.
fn in_xml(one: char) -> bool {
    matches!(one, '\t' | '\n' | '\r' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..)
}

proptest! {
    /// A value in XML never adds markup or ends its quotes, and reads back as it was.
    #[test]
    fn no_value_changes_the_elements_of_xml(
        value in prop_oneof![
            proptest::sample::select(HOSTILE.to_vec()).prop_map(str::to_owned),
            any::<String>(),
            "[\\x00-\\x20&<>\"'\\]\\-\u{fffd}-\u{ffff}]{0,12}",
        ]
    ) {
        let page = render_as("feed.xml", "<a b=\"{{ x }}\" c='{{ x }}'>{{ x }}</a>", &Value::text(&value))
            .unwrap();
        let shown = page
            .strip_prefix("<a b=\"")
            .and_then(|rest| rest.strip_suffix("</a>"))
            .and_then(|rest| rest.split_once("\" c='"))
            .and_then(|(first, rest)| rest.split_once("'>").map(|(second, third)| [first, second, third]))
            .unwrap();
        let wanted: String = value.chars().filter(|one| in_xml(*one)).collect();
        for one in shown {
            prop_assert_eq!(read_back(one), Some(wanted.clone()));
        }
    }
}

/// Renders the random template of `seed`, and checks that a browser finds in its page exactly the
/// template's elements, attributes, and addresses, and every value as written (SC-001, FR-010).
pub fn random_templates_add_nothing_and_read_back(seeds: std::ops::Range<u64>) {
    let file = Path::new("templates/page.html");
    for seed in seeds {
        let random = template(seed);
        let rendered = TemplateName::new("page")
            .map_err(|error| error.to_string())
            .and_then(|name| {
                let sources = [TemplateSource {
                    name: &name,
                    file,
                    text: random.text.as_bytes(),
                    original: false,
                }];
                let compiled = Templates
                    .compile(TemplateLanguage::Jinja, &sources, &[])
                    .map_err(|problems| format!("{problems:?}"))?;
                let mut out = String::new();
                Templates
                    .render(
                        &compiled,
                        &name,
                        &random.context,
                        &RenderSettings::new(&TimeZoneName::utc()),
                        &mut out,
                    )
                    .map(|()| out)
                    .map_err(|failure| failure.to_string())
            });
        assert_eq!(
            rendered.as_deref().map(pieces),
            Ok((random.pieces, 0)),
            "seed {seed}: {}\n{rendered:?}",
            random.text
        );
    }
}

#[test]
fn of_ten_thousand_random_templates_with_hostile_values_none_adds_markup_and_each_value_reads_back()
{
    random_templates_add_nothing_and_read_back(0..10_000);
}

/// specs/034-navigation-menus contracts/host-interface.md: each level is escaped as the first.
#[test]
fn every_level_of_a_recursive_loop_is_escaped_for_its_place() {
    let node = |below| {
        Value::fields([
            ("label", Value::text("</a><script>\"'&")),
            ("address", Value::text("javascript:alert(1)")),
            ("below", below),
        ])
    };
    let tree = (0..5).fold(Value::list([]), |below, _| Value::list([node(below)]));
    let html = "{% for e in x recursive %}<a href=\"{{ e.address }}\" title='{{ e.label }}'>{{ e.label }}</a>\
                {% if e.below %}<ul>{{ loop(e.below) }}</ul>{% endif %}{% endfor %}";
    let label = "&lt;/a&gt;&lt;script&gt;&quot;&#39;&amp;";
    let link = format!("<a href=\"about:invalid#whisper\" title='{label}'>{label}</a>");
    let expected = format!("{}{}", [link.as_str(); 5].join("<ul>"), "</ul>".repeat(4));
    assert_eq!(render_with(html, &tree), Ok(expected));
    let xml = "{% for e in x recursive %}<e n=\"{{ e.label }}\">{{ e.label }}{{ loop(e.below) }}</e>{% endfor %}";
    let shown = render_as("feed.xml", xml, &tree).unwrap();
    assert_eq!(shown.matches("<e n=\"").count(), 5, "{shown}");
    assert!(
        !shown.contains("<script>") && !shown.contains("\"'"),
        "{shown}"
    );
}

/// Texts are looked at in parts of many bytes, so each place in such a part, and between two, counts.
#[test]
fn a_special_character_is_escaped_wherever_it_is() {
    for (special, html, xml) in [
        ("<", "&lt;", "&lt;"),
        (">", "&gt;", "&gt;"),
        ("&", "&amp;", "&amp;"),
        ("\"", "&quot;", "&quot;"),
        ("'", "&#39;", "&#39;"),
        ("\r", "\r", "&#13;"),
        ("é", "é", "é"),
        // XML cannot hold these. The last has bytes like those of the one before it.
        ("\0", "\0", ""),
        ("\u{1f}", "\u{1f}", ""),
        ("\u{fffe}", "\u{fffe}", ""),
        ("\u{ff5e}", "\u{ff5e}", "\u{ff5e}"),
    ] {
        for before in 0..70 {
            let (start, end) = ("a".repeat(before), "b".repeat(70 - before));
            let value = Value::text(&format!("{start}{special}{end}{special}"));
            let shown = render_with("{{ x }}", &value).unwrap();
            assert_eq!(shown, format!("{start}{html}{end}{html}"));
            let shown = render_as("feed.xml", "<a>{{ x }}</a>", &value).unwrap();
            assert_eq!(shown, format!("<a>{start}{xml}{end}{xml}</a>"));
        }
    }
}
