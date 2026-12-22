//! Each output is escaped for its place in the HTML, at the edges of the guard's state machine
//! (specs/023-template-engine/data-model.md, States of escaping).

use std::path::Path;

use adapter_templates::Templates;
use application::configuration::ProblemCode;
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::html::RenderedContent;
use domain::template::{CleanedHtml, TemplateLanguage, TemplateName, Value};
use testkit::random_templates::template;

use crate::reader::pieces;

/// What escaping `<"'&>` gives.
const ESCAPED: &str = "&lt;&quot;&#39;&amp;&gt;";

/// The output of the template `text`, or the codes of its problems.
fn render(text: &str) -> Result<String, Vec<ProblemCode>> {
    let name = TemplateName::new("page").map_err(|_| Vec::new())?;
    let sources = [TemplateSource {
        name: &name,
        file: Path::new("templates/page.html"),
        text: text.as_bytes(),
    }];
    let html = CleanedHtml::from(RenderedContent {
        html: "<b>cleaned</b>".to_owned(),
        outline: Vec::new(),
    });
    let context = Value::fields([
        ("x", Value::text("<\"'&>")),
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
