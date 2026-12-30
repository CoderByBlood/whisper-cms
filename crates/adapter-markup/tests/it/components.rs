//! Components and patterns in the Markdown of a body (specs/036-content-components research R2, R3, R5, R8, and
//! R10).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use adapter_markup::Markdown;
use application::markup::{
    ContentMarkup, LinkAnswer, MarkupReport, MarkupRules, Rendered, Source, UseFault, Used,
};
use domain::component::{Component, Components, OfferedComponents};
use domain::configuration::TimeZoneName;
use domain::content::PatternName;
use domain::html::{AddressUse, PermittedHtml};
use domain::media::{PictureSize, Shown};
use domain::policy::ExtensionId;
use testkit::components::of_plugins;

use testkit::tree::{self, Part};

/// A site with patterns, whose addresses lead to themselves, but for those with `hidden`, which lead nowhere now,
/// and those with a scheme that is none for content.
#[derive(Default)]
pub struct Site {
    patterns: BTreeMap<&'static str, String>,
    /// Every address asked for, after the pattern that it is in.
    asked: Vec<String>,
}

impl Site {
    fn with(patterns: &[(&'static str, &str)]) -> Self {
        let patterns = patterns.iter();
        Self {
            patterns: patterns
                .map(|(name, body)| (*name, (*body).to_owned()))
                .collect(),
            asked: Vec::new(),
        }
    }
}

impl Source for &mut Site {
    fn address(&mut self, from: Option<&PatternName>, to: &str, _: AddressUse) -> LinkAnswer {
        let from = from.map_or_else(String::new, |name| format!("{name}: "));
        self.asked.push(from + to);
        if to.contains("hidden") {
            LinkAnswer::Nowhere
        } else if to.starts_with("javascript:") {
            LinkAnswer::Refused("must be an address".to_owned())
        } else {
            LinkAnswer::Leads(to.to_owned())
        }
    }

    fn pattern(&mut self, name: &PatternName) -> Option<String> {
        self.patterns.get(name.as_str()).cloned()
    }
}

/// `body` on `site`, which has the components of `acme/shop`.
fn on(site: &mut Site, body: &str) -> Rendered {
    rendered(site, body, &of_plugins(&["acme/shop"]))
}

fn rendered(site: &mut Site, body: &str, components: &Components) -> Rendered {
    let (html, zone) = (PermittedHtml::built_in(), TimeZoneName::utc());
    let rules = MarkupRules {
        html: &html,
        components: Some((components, &zone)),
    };
    let one = Markdown.render(body, rules, &mut *site).unwrap();
    check_places(&one);
    one
}

/// Every range of `rendered` is in its HTML, on its characters, and apart from others or inside another's inside;
/// and nothing that only the host writes is in it.
pub fn check_places(rendered: &Rendered) {
    let content = &rendered.content;
    let mut around: Vec<(usize, usize)> = Vec::new();
    let mut last = 0;
    for kept in &content.uses {
        assert!(
            content.html.get(kept.whole.clone()).is_some(),
            "{content:?}"
        );
        assert!(kept.whole.start >= last, "{content:?}");
        last = kept.whole.start;
        around.retain(|(_, end)| {
            *end > kept.whole.start || (*end == kept.whole.start && kept.whole.is_empty())
        });
        if let Some((start, end)) = around.last() {
            assert!(
                kept.whole.start >= *start && kept.whole.end <= *end,
                "{content:?}"
            );
        }
        if let Some(inside) = &kept.inside {
            assert!(content.html.get(inside.clone()).is_some(), "{content:?}");
            assert!(kept.whole.start <= inside.start && inside.end <= kept.whole.end);
            around.push((inside.start, inside.end));
        }
    }
    assert!(!content.html.contains("<whisper"), "{content:?}");
}

/// The HTML of `body`, in which nothing is wrong.
fn html(body: &str) -> String {
    let rendered = on(&mut Site::default(), body);
    assert_eq!(rendered.problems, [], "{body}");
    rendered.content.html
}

/// Each mistake of `rendered` with its place.
fn wrong(rendered: &Rendered) -> Vec<String> {
    let problems = rendered.problems.iter().map(|one| {
        let fault = match &one.fault {
            UseFault::Value(value) => format!("{}: {}", value.name, value.fault),
            UseFault::Bound(bound) => bound.to_string(),
            UseFault::Loop(way) => {
                let way: Vec<_> = way.iter().map(PatternName::as_str).collect();
                format!("Loop {}", way.join(" "))
            }
            other => format!("{other:?}"),
        };
        format!(
            "{}:{} {} {fault}",
            one.position.line, one.position.column, one.used
        )
    });
    problems.collect()
}

/// The HTML and the mistakes of `body`.
fn mistaken(body: &str) -> (String, Vec<String>) {
    let rendered = on(&mut Site::default(), body);
    let wrong = wrong(&rendered);
    (rendered.content.html, wrong)
}

/// The form of a notice around `inside`.
fn notice(inside: &str) -> String {
    format!("<div>\n<p><strong>Note</strong></p>\n{inside}\n</div>")
}

#[test]
fn a_component_for_blocks_stands_between_paragraphs() {
    // With empty lines, the inside is Markdown.
    let body =
        "Before.\n\n<acme-shop-notice>\n\nDo **not**.\n\n- a\n\n</acme-shop-notice>\n\nAfter.\n";
    let inside = "\n<p>Do <strong>not</strong>.</p>\n<ul>\n<li>a</li>\n</ul>\n";
    assert_eq!(
        html(body),
        format!("<p>Before.</p>\n{}\n<p>After.</p>\n", notice(inside))
    );
    // Without them, it is text; HTML in it stays.
    let body = "<acme-shop-notice>\nDo **not** <i>x</i>.\n</acme-shop-notice>\n";
    assert_eq!(html(body), notice("\nDo **not** <i>x</i>.\n") + "\n");
    // On one line, or with a tag over several, it is as its author means it.
    let one_line = "<acme-shop-notice>Do **not**.</acme-shop-notice>\n";
    let paragraph = "<p>Do <strong>not</strong>.</p>";
    assert_eq!(html(one_line), notice(paragraph) + "\n");
    let several = "<acme-shop-notice\n  kind=\"note\">\n\nDo **not**.\n\n</acme-shop-notice>\n";
    assert_eq!(html(several), notice(&format!("\n{paragraph}\n")) + "\n");
    let split = "<acme-shop-notice>One\n\ntwo</acme-shop-notice>\n";
    assert_eq!(html(split), notice("<p>One</p>\n<p>two</p>") + "\n");
    // A `>` that begins a line is a quotation for Markdown, so such a tag is none.
    let (shown, wrong) = mistaken("<acme-shop-notice\n>\n\nx\n\n</acme-shop-notice>\n");
    assert!(shown.contains("&lt;acme-shop-notice"), "{shown}");
    assert_eq!(wrong, ["6:1 <acme-shop-notice> Unopened"]);
    // A single tag, and one closed at once.
    let facts = "<ul>\n<li>Time: 10</li>\n</ul>";
    for body in [
        "<acme-shop-facts time=\"10\" />\n",
        "<acme-shop-facts time=\"10\"></acme-shop-facts>\n",
        "<acme-shop-facts time=\"10\">\n</acme-shop-facts>\n",
        "<acme-shop-facts\ntime=10\n/>\n",
        "<ACME-Shop-Facts TIME = '10' />\n",
    ] {
        assert_eq!(html(body).trim_end(), facts, "{body}");
    }
    let two = "<acme-shop-facts time=\"10\" />\n<acme-shop-facts time=\"10\" />\n";
    assert_eq!(html(two), format!("{facts}\n{facts}\n"));
    assert_eq!(html("<acme-shop-notice />"), notice("") + "\n");
}

#[test]
fn a_component_for_sentences_stands_in_text() {
    let key = "<acme-shop-key>**K**</acme-shop-key>";
    let shown = "<kbd><strong>K</strong></kbd>";
    for (body, expected) in [
        (
            format!("Press {key} now."),
            format!("<p>Press {shown} now.</p>\n"),
        ),
        (key.to_owned(), format!("<p>{shown}</p>\n")),
        (
            format!("- {key}\n"),
            format!("<ul>\n<li>{shown}</li>\n</ul>\n"),
        ),
        (
            format!("[a {key}](/x)"),
            format!("<p><a href=\"/x\">a {shown}</a></p>\n"),
        ),
        (format!("*{key}*"), format!("<p><em>{shown}</em></p>\n")),
    ] {
        assert_eq!(html(&body), expected);
    }
    let table = html(&format!("| a |\n| - |\n| {key} |\n"));
    assert!(table.contains(&format!("<td>{shown}</td>")), "{table}");
    let heading = on(&mut Site::default(), &format!("## Press {key}\n"));
    assert_eq!(
        heading.content.html,
        format!("<h2 id=\"press-k\">Press {shown}</h2>\n")
    );
    let entry = heading.content.outline.first().unwrap();
    assert_eq!(
        (entry.text.as_str(), entry.anchor.as_str()),
        ("Press K", "press-k")
    );
    let note = html(&format!("Text[^n]\n\n[^n]: With {key}.\n"));
    assert!(note.contains(&format!("With {shown}.")), "{note}");
}

#[test]
fn blocks_stand_where_blocks_can() {
    let facts = "<acme-shop-facts time=\"5\" />";
    let shown = "<ul>\n<li>Time: 5</li>\n</ul>";
    assert_eq!(
        html(&format!("- a\n\n  {facts}\n")),
        format!("<ul>\n<li>\n<p>a</p>\n{shown}\n</li>\n</ul>\n")
    );
    assert_eq!(
        html(&format!("> {facts}\n")),
        format!("<blockquote>\n{shown}\n</blockquote>\n")
    );
    let inside = html(&format!(
        "<acme-shop-notice>\n\n{facts}\n\n</acme-shop-notice>\n"
    ));
    assert_eq!(inside, notice(&format!("\n{shown}\n")) + "\n");
    for (body, column) in [
        (format!("a {facts} b"), 3),
        (format!("# a {facts}\n"), 5),
        (format!("*{facts}*"), 2),
    ] {
        let (html, wrong) = mistaken(&body);
        assert!(!html.contains("Time"), "{html}");
        assert_eq!(wrong, [format!("1:{column} <acme-shop-facts> InText")]);
    }
    // One around it that its author wrote is taken away as that of Markdown is.
    assert_eq!(html(&format!("<p>\n{facts}\n</p>\n")).trim(), shown);
    // A cell can hold blocks.
    let cell = html(&format!("| a |\n| - |\n| {facts} |\n"));
    assert!(cell.contains(&format!("<td>{shown}</td>")), "{cell}");
    let cell = html(&format!(
        "<table>\n<tr>\n<td>\n{facts}\n</td>\n</tr>\n</table>\n"
    ));
    assert!(cell.contains(shown), "{cell}");
    let (row, wrong) = mistaken(&format!(
        "<table>\n{facts}\n<tr><td>x</td></tr>\n</table>\n"
    ));
    assert!(
        !row.contains("Time") && wrong == ["2:1 <acme-shop-facts> InText"],
        "{row}"
    );
}

#[test]
fn nothing_is_a_component_in_code() {
    let tag = "<acme-shop-facts time=\"10\" />";
    let escaped = "&lt;acme-shop-facts time=\"10\" /&gt;";
    for body in [
        format!("`{tag}`"),
        format!("    {tag}\n"),
        format!("```\n{tag}\n```\n"),
    ] {
        assert!(html(&body).contains(escaped), "{body}");
    }
    // An empty line in a tag, and a tag that is not finished, are text.
    assert!(html("<acme-shop-facts\n\ntime=\"10\" />").contains("&lt;acme-shop-facts"));
    assert_eq!(html(&format!("<!-- {tag} -->")).trim(), "");
    assert_eq!(html(&format!("<script>{tag}</script>")).trim(), "");
}

/// The attributes and the text of the first link of `body`, as a browser reads its HTML.
fn link(body: &str) -> (Vec<(String, String)>, String) {
    let html = html(body);
    let page = tree::read(&html);
    let Some(Part::Element(_, attributes, parts)) = tree::element(&page, "a") else {
        return (Vec::new(), html);
    };
    let [Part::Text(text)] = parts.as_slice() else {
        return (Vec::new(), html);
    };
    (attributes.clone(), text.clone())
}

#[test]
fn values_are_text_whatever_they_hold() {
    for (written, value) in [
        ("a &amp; b", "a & b"),
        ("&quot;&gt;&lt;b&gt;x&lt;/b&gt;", "\"><b>x</b>"),
        ("<script>", "<script>"),
        ("&quot; onclick=&quot;x", "\" onclick=\"x"),
        ("**b** `c` [d](e)", "**b** `c` [d](e)"),
        ("{{ to }}", "{{ to }}"),
        ("שלום", "שלום"),
        ("one\n  two", "one two"),
        (
            "<whisper-place n='0s'></whisper-place>",
            "<whisper-place n='0s'></whisper-place>",
        ),
    ] {
        let (attributes, text) = link(&format!(
            "<acme-shop-button to=\"/x\" label=\"{written}\" />"
        ));
        let expected =
            [("href", "/x"), ("title", value)].map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!(
            (attributes.as_slice(), text.as_str()),
            (&expected[..], value)
        );
    }
}

#[test]
fn addresses_lead_where_the_site_says() {
    let mut site = Site::default();
    let body = "[a](/1) <acme-shop-button to=\" /2 \" label=\"b\" /> [c](/3)\n\n\
                <acme-shop-picture file=\"/4.png\" alt=\"d\" />\n";
    let shown = on(&mut site, body);
    assert_eq!(site.asked, ["/1", "/2", "/3", "/4.png"]);
    assert_eq!(shown.problems, []);
    assert!(
        shown
            .content
            .html
            .contains("<img src=\"/4.png\" alt=\"d\">")
    );
    // One that leads nowhere now is as if it was left out, and nothing tells of it.
    let hidden = "<acme-shop-button to=\"/hidden\" label=\"b\" />\n\n\
                  <acme-shop-picture file=\"/hidden.png\" alt=\"d\" />\n";
    assert_eq!(html(hidden), "b\n<figure>d</figure>\n");
    // One that content may not have is a mistake.
    let (html, wrong) = mistaken("x <acme-shop-button to=\"javascript:x\" label=\"b\" />");
    assert_eq!(html, "<p>x </p>\n");
    assert_eq!(wrong, ["1:3 <acme-shop-button> to: must be an address"]);
    let day = "<acme-shop-day on=\"2026-12-26T18:00:00Z\" />";
    assert_eq!(
        self::html(day),
        "<time datetime=\"2026-12-26T18:00:00Z\">26 December 2026</time>\n"
    );
}

/// specs/037-media-references FR-027: only what an author names is looked up, not a picture of the plugin's own.
#[test]
fn a_picture_of_the_form_itself_stays_as_it_is() {
    /// Knows the size of every picture.
    struct Sized;
    impl Source for Sized {
        fn address(&mut self, _: Option<&PatternName>, to: &str, _: AddressUse) -> LinkAnswer {
            LinkAnswer::Leads(to.to_owned())
        }
        fn pattern(&mut self, _: &PatternName) -> Option<String> {
            None
        }
        fn picture(&mut self, _: Option<&PatternName>, written: &str) -> Option<Shown> {
            Some(Shown {
                address: written.to_owned(),
                pixels: PictureSize::new(8, 6),
                variants: Vec::new(),
            })
        }
    }
    let shop = testkit::components::shop();
    let picture = { shop.all().iter() }
        .find(|one| one.name().as_str() == "picture")
        .unwrap();
    let form =
        "<p><img src=\"/_theme/frame.png\" alt=\"\"><img src=\"{{ file }}\" alt=\"{{ alt }}\"></p>";
    let framed = Component::new(
        picture.name().clone(),
        picture.description().clone(),
        picture.values().to_vec(),
        (false, false),
        form,
    );
    let id = ExtensionId::parse("acme/shop").unwrap();
    let offered = OfferedComponents::new(vec![framed.unwrap()]).unwrap();
    let components = Components::new([(id, offered)]);
    let (html, zone) = (PermittedHtml::built_in(), TimeZoneName::utc());
    let rules = MarkupRules {
        html: &html,
        components: Some((&components, &zone)),
    };
    let body = "<acme-shop-picture file=\"/a.png\" alt=\"A\" />\n";
    let shown = Markdown.render(body, rules, Sized).unwrap();
    assert_eq!(shown.problems, []);
    let expected = "<img src=\"/_theme/frame.png\" alt=\"\"><img src=\"/a.png\" alt=\"A\" width=\"8\" height=\"6\">";
    let html = shown.content.html;
    assert!(html.contains(expected), "{html}");
}

#[test]
fn a_mistake_costs_only_the_component() {
    for (body, shown, problems) in [
        (
            "<acme-shop-nothing>\n\n**x**\n\n</acme-shop-nothing>",
            "\n<p><strong>x</strong></p>\n\n",
            vec!["1:1 <acme-shop-nothing> Unknown"],
        ),
        (
            "a <acme-shop-nothing /> b",
            "<p>a  b</p>\n",
            vec!["1:3 <acme-shop-nothing> Unknown"],
        ),
        (
            "<acme-shop-nothing />",
            "\n",
            vec!["1:1 <acme-shop-nothing> Unknown"],
        ),
        (
            "<acme-shop-notice kind=\"odd\">**x**</acme-shop-notice>",
            "<p><strong>x</strong></p>\n",
            vec!["1:1 <acme-shop-notice> kind: "],
        ),
        (
            "<acme-shop-facts />",
            "\n",
            vec!["1:1 <acme-shop-facts> time: is required"],
        ),
        (
            "<acme-shop-facts time=\"1\" TIME=\"2\" size=\"3\" />",
            "\n",
            vec![
                "1:1 <acme-shop-facts> size: is not a value of this component",
                "1:1 <acme-shop-facts> time: is given twice",
            ],
        ),
        (
            "a\n\n  <acme-shop-notice>\n\nb",
            "<p>a</p>\n  \n<p>b</p>\n",
            vec!["3:3 <acme-shop-notice> Unclosed"],
        ),
        (
            "a </acme-shop-key> b",
            "<p>a  b</p>\n",
            vec!["1:3 <acme-shop-key> Unopened"],
        ),
        (
            "<acme-shop-facts time=\"1\">x</acme-shop-facts>",
            "<p>x</p>\n",
            vec!["1:1 <acme-shop-facts> Inside"],
        ),
        (
            "*a <acme-shop-key>b* c</acme-shop-key>",
            "<p><em>a b</em> c</p>\n",
            vec![
                "1:4 <acme-shop-key> Unclosed",
                "1:23 <acme-shop-key> Unopened",
            ],
        ),
        ("<use-pattern />", "\n", vec!["1:1 <use-pattern> NoPattern"]),
        (
            "<use-pattern name=\"gone\" />",
            "\n",
            vec!["1:1 <use-pattern> NoPattern"],
        ),
        (
            "<use-pattern name=\"No Name\" />",
            "\n",
            vec!["1:1 <use-pattern> NoPattern"],
        ),
        (
            "<use-pattern name=\"a\" of=\"b\" />",
            "\n",
            vec![
                "1:1 <use-pattern> of: is not a value of this component",
                "1:1 <use-pattern> NoPattern",
            ],
        ),
        (
            "a <use-pattern name=\"a\" />",
            "<p>a </p>\n",
            vec!["1:3 <use-pattern> InText"],
        ),
    ] {
        let (html, wrong) = mistaken(body);
        assert_eq!(html, shown, "{body}");
        assert_eq!(wrong.len(), problems.len(), "{wrong:?}");
        for (wrong, problem) in wrong.iter().zip(problems) {
            assert!(wrong.starts_with(problem), "{wrong}");
        }
    }
    // One closed in another order: the outer one is wrong, and the inner one is there.
    let crossed =
        "<acme-shop-notice>\n\n<acme-shop-notice kind=\"warning\">\n\nx\n\n</acme-shop-notice>\n";
    let (html, wrong) = mistaken(crossed);
    assert_eq!(wrong, ["1:1 <acme-shop-notice> Unclosed"]);
    assert!(html.contains("Warning") && !html.contains("Note"), "{html}");
}

/// Text and other components around one, in the same line.
#[test]
fn what_stands_beside_a_component_is_kept() {
    for (body, shown, problems) in [
        // What an author closes too much is taken away, and the rest is there.
        (
            "</b><acme-shop-notice>x</acme-shop-notice>",
            "<div>\n<p><strong>Note</strong></p>\n<p>x</p>\n</div>\n",
            vec![],
        ),
        // A paragraph of nothing but a wrong tag is none.
        (
            "a\n\n<acme-shop-key odd></acme-shop-key>\n\nb",
            "<p>a</p>\n\n<p>b</p>\n",
            vec!["3:1 <acme-shop-key> odd: is not a value of this component"],
        ),
        (
            "<acme-shop-notice>*<acme-shop-facts time=\"5\" />*</acme-shop-notice>",
            "<p><em></em></p>\n",
            vec![
                "1:1 <acme-shop-notice> InText",
                "1:20 <acme-shop-facts> InText",
            ],
        ),
    ] {
        let (html, wrong) = mistaken(body);
        assert_eq!(html, shown, "{body}");
        assert_eq!(wrong, problems, "{body}");
    }
}

#[test]
fn an_inside_cannot_break_out_of_its_form() {
    for inside in [
        "</div></div>x",
        "</p>x",
        "<p>x",
        "<b>x</b></b>",
        "x</ul>",
        "<!-- a -->x",
    ] {
        let body = format!("<acme-shop-notice>\n{inside}\n</acme-shop-notice>\n\n<i>after</i>\n");
        let shown = html(&body);
        let page = tree::read(&shown);
        let form = tree::element(&page, "div").unwrap();
        assert!(
            form.all().contains(&&Part::Text("x".to_owned())) || format!("{form:?}").contains('x')
        );
        assert!(tree::element(form, "i").is_none(), "{shown}");
        assert_eq!(shown.matches("<div>").count(), 1, "{shown}");
    }
    // What closes an element around the component ends it too.
    let (html, wrong) = mistaken("<div>\n<acme-shop-notice>\nx\n</div>\n</acme-shop-notice>\n");
    assert_eq!(
        wrong,
        [
            "2:1 <acme-shop-notice> Unclosed",
            "5:1 <acme-shop-notice> Unopened"
        ]
    );
    assert!(html.starts_with("<div>\n\nx\n</div>"), "{html}");
}

#[test]
fn a_component_that_is_missing_leaves_its_inside_and_no_sign() {
    for (body, shown) in [
        (
            "<other-shop-notice kind=\"secret\">\n\n**x**\n\n</other-shop-notice>",
            "\n<p><strong>x</strong></p>\n\n",
        ),
        (
            "<other-shop-notice kind=\"secret\">**x**</other-shop-notice>",
            "<p><strong>x</strong></p>\n",
        ),
        ("a <other-shop-key>x</other-shop-key> b", "<p>a x b</p>\n"),
        ("<other-shop-facts time=\"secret\" />", "\n"),
        // A paragraph of nothing but such tags is none.
        (
            "a\n\n<other-shop-key></other-shop-key>\n\nb",
            "<p>a</p>\n\n<p>b</p>\n",
        ),
        (
            "![a <other-shop-key>b</other-shop-key>](/x)",
            "<p><img src=\"/x\" alt=\"a b\"></p>\n",
        ),
    ] {
        assert_eq!(html(body), shown, "{body}");
    }
    let alternative = mistaken("![a <acme-shop-key>b</acme-shop-key>](/x)");
    let shown = "<p><img src=\"/x\" alt=\"a b\"></p>\n".to_owned();
    assert_eq!(
        alternative,
        (shown, vec!["1:5 <acme-shop-key> InText".to_owned()])
    );
    let taken = of_plugins(&["a-b/c", "a/b-c"]);
    let two = rendered(&mut Site::default(), "a <a-b-c-key>x</a-b-c-key>", &taken);
    assert_eq!(two.content.html, "<p>a x</p>\n");
    assert_eq!(wrong(&two), ["1:3 <a-b-c-key> Taken"]);
}

#[test]
fn the_result_says_where_each_component_is() {
    let body = "é\n\n<acme-shop-notice>\n\nPress <acme-shop-key>K</acme-shop-key>.\n\n\
                <acme-shop-facts time=\"5\" />\n\n</acme-shop-notice>\n\n<acme-shop-button to=\"/x\" label=\"b\" />\n";
    let content = on(&mut Site::default(), body).content;
    let of = |range: std::ops::Range<usize>| content.html.get(range).unwrap();
    let uses: Vec<_> = { content.uses.iter() }
        .map(|kept| {
            (
                kept.tag.as_str(),
                of(kept.whole.clone()),
                kept.inside.clone().map(of),
            )
        })
        .collect();
    let key = "<kbd>K</kbd>";
    let facts = "<ul>\n<li>Time: 5</li>\n</ul>";
    let inside = format!("\n<p>Press {key}.</p>\n{facts}\n");
    assert_eq!(
        uses,
        [
            (
                "acme-shop-notice",
                notice(&inside).as_str(),
                Some(inside.as_str())
            ),
            ("acme-shop-key", key, Some("K")),
            ("acme-shop-facts", facts, None),
            ("acme-shop-button", "<a href=\"/x\" title=\"b\">b</a>", None),
        ]
    );
    let values = &content.uses.first().unwrap().values;
    assert_eq!(
        values
            .get("kind")
            .and_then(domain::template::Value::written),
        Some("note")
    );
    // Nothing that an author writes is taken for one.
    let forged = "<whisper-place n=\"0s\">a</whisper-place>\n\n<acme-shop-notice />\n";
    assert_eq!(on(&mut Site::default(), forged).content.uses.len(), 1);
}

#[test]
fn patterns_are_shown_from_their_own_place() {
    let mut site = Site::with(&[
        (
            "letters",
            "## Write\n\nto [us](/us) <acme-shop-key>K</acme-shop-key>[^n]\n\n[^n]: Or not.\n",
        ),
        (
            "twice",
            "<use-pattern name=\"letters\" />\n\n<use-pattern name=\"letters\" />\n",
        ),
    ]);
    let body = "## Write\n\n[a](/a)[^n]\n\n<use-pattern name=\"twice\" />\n\n[^n]: Mine.\n";
    let shown = on(&mut site, body);
    assert_eq!(
        site.asked
            .iter()
            .filter(|one| *one == "letters: /us")
            .count(),
        2
    );
    assert!(site.asked.contains(&"/a".to_owned()), "{:?}", site.asked);
    let html = &shown.content.html;
    let anchors: Vec<_> = shown
        .content
        .outline
        .iter()
        .map(|one| one.anchor.as_str())
        .collect();
    assert_eq!(anchors, ["write", "write-1", "write-2"]);
    assert_eq!(shown.content.uses.len(), 2);
    // Each reference leads to its own note, and back.
    let page = tree::read(html);
    let all = page.all();
    let value = |part: &Part, name: &str| match part {
        Part::Element(_, attributes, _) => attributes
            .iter()
            .find(|(one, _)| one == name)
            .map(|(_, value)| value.clone()),
        _ => None,
    };
    let ids: Vec<_> = all.iter().filter_map(|part| value(part, "id")).collect();
    let led: Vec<_> = { all.iter() }
        .filter_map(|part| value(part, "href"))
        .filter_map(|to| to.strip_prefix('#').map(str::to_owned))
        .collect();
    assert_eq!(led.len(), 6, "{html}");
    for to in &led {
        assert_eq!(
            ids.iter().filter(|id| *id == to).count(),
            1,
            "{to} in {html}"
        );
        assert_eq!(
            led.iter().filter(|other| *other == to).count(),
            1,
            "{to} in {html}"
        );
    }
}

#[test]
fn a_pattern_that_shows_itself_is_left_out() {
    let mut site = Site::with(&[
        ("a", "in a\n\n<use-pattern name=\"b\" />"),
        ("b", "in b\n\n<use-pattern name=\"a\" />"),
        ("c", "in c\n\n<use-pattern name=\"a\" />"),
        ("wrong", "in it\n\n<acme-shop-facts />\n"),
    ]);
    let one = on(&mut site, "x\n\n<use-pattern name=\"a\" />\n");
    assert_eq!(one.content.html, "<p>x</p>\n\n");
    assert_eq!(wrong(&one), ["3:1 <use-pattern> Loop a b a"]);
    // The mistake is that of the pattern which has it.
    let other = on(&mut site, "x\n\n<use-pattern name=\"c\" />\n");
    assert_eq!(other.content.html, "<p>x</p>\n<p>in c</p>\n\n\n");
    assert_eq!(wrong(&other), [""; 0]);
    let other = on(&mut site, "<use-pattern name=\"wrong\" />\n");
    assert_eq!(other.content.html, "<p>in it</p>\n\n\n");
    assert_eq!(wrong(&other), [""; 0]);
}

/// `count` components inside each other.
fn nested(count: usize) -> String {
    let mut body = "<acme-shop-notice>\n\n".repeat(count) + "x\n\n";
    body.push_str(&"</acme-shop-notice>\n\n".repeat(count));
    body
}

#[test]
fn what_one_body_shows_is_bounded() {
    let count = |body: &str| {
        let shown = on(&mut Site::default(), body);
        (shown.content.uses.len(), wrong(&shown))
    };
    assert_eq!(count(&nested(16)), (16, vec![]));
    let deep = "33:1 <acme-shop-notice> more than 16 components are inside each other";
    assert_eq!(count(&nested(18)), (16, vec![deep.to_owned()]));
    let key = "<acme-shop-key>K</acme-shop-key>\n\n";
    assert_eq!(count(&key.repeat(1_000)), (1_000, vec![]));
    let many = "2001:1 <acme-shop-key> there are more than 1000 components and patterns";
    assert_eq!(count(&key.repeat(1_002)), (1_000, vec![many.to_owned()]));

    let chain = [("a", "b"), ("b", "c"), ("c", "d"), ("d", "e"), ("e", "")];
    let bodies = chain.map(|(name, next)| {
        let next = if next.is_empty() {
            String::new()
        } else {
            format!("<use-pattern name=\"{next}\" />")
        };
        (name, format!("in {name}\n\n{next}"))
    });
    let mut site = Site::with(&bodies.each_ref().map(|(name, body)| (*name, body.as_str())));
    let four = on(&mut site, "<use-pattern name=\"b\" />");
    assert!(four.content.html.contains("in e") && four.problems.is_empty());
    let five = on(&mut site, "<use-pattern name=\"a\" />");
    assert!(five.content.html.contains("in d") && !five.content.html.contains("in e"));
    let deep = "1:1 <use-pattern> more than 4 patterns are inside each other";
    assert_eq!(wrong(&five), [deep]);

    // Ten that each use ten that each use ten that each use ten.
    let ten = |name: &str| format!("<use-pattern name=\"{name}\" />\n\n").repeat(10);
    let (a, b, c) = (ten("b"), ten("c"), ten("d"));
    let mut site = Site::with(&[("a", &a), ("b", &b), ("c", &c), ("d", "word")]);
    let shown = on(&mut site, "<use-pattern name=\"a\" />");
    let words = shown.content.html.matches("word").count();
    assert!((800..1_000).contains(&words), "{words}");
    assert_eq!(
        wrong(&shown),
        ["1:1 <use-pattern> there are more than 1000 components and patterns"]
    );
}

#[test]
fn what_components_add_is_bounded() {
    let long = "word ".repeat(100_000);
    let mut site = Site::with(&[("long", &long)]);
    let body = "<use-pattern name=\"long\" />\n\n".repeat(3) + "after";
    let shown = on(&mut site, &body);
    let html = &shown.content.html;
    assert!(
        html.len() > 1_000_000 && html.len() < 1_100_000,
        "{}",
        html.len()
    );
    assert!(html.contains("after"));
    assert_eq!(
        wrong(&shown),
        ["5:1 <use-pattern> components and patterns add more than 1 MiB"]
    );
    // A body whose components break a limit of bodies is shown without them.
    let quotes = "> ".repeat(99);
    let body =
        format!("a\n\n{quotes}<acme-shop-facts time=\"5\" />\n\n<use-pattern name=\"hello\" />\n");
    let shown = on(&mut Site::with(&[("hello", "Hello\n")]), &body);
    let (html, wrong) = (&shown.content.html, wrong(&shown));
    assert!(
        !html.contains("Time") && !html.contains("Hello") && html.starts_with("<p>a</p>"),
        "{html}"
    );
    let nested =
        "with its components and patterns, the body has more than 100 elements inside each other";
    assert_eq!(wrong, [format!("3:199 <acme-shop-facts> {nested}")]);
}

#[test]
fn a_body_that_is_too_much_without_components_is_refused() {
    let deep = "> ".repeat(101) + "<acme-shop-facts time=\"5\" />";
    let attributes = format!("<acme-shop-facts {}/>", "a ".repeat(101));
    let components = of_plugins(&["acme/shop"]);
    let (permitted, zone) = (PermittedHtml::built_in(), TimeZoneName::utc());
    let rules = MarkupRules {
        html: &permitted,
        components: Some((&components, &zone)),
    };
    for body in [deep, attributes] {
        let found = Markdown.inspect(&body, rules).excess;
        assert!(found.is_some());
        let refused = Markdown
            .render(&body, rules, |_: &str, _| LinkAnswer::Nowhere)
            .err();
        assert_eq!(refused, found);
        let refused = Markdown.render(&body, rules, &mut Site::default()).err();
        assert_eq!(refused, found);
    }
    let plain = Markdown.render(&"> ".repeat(101), rules, &mut Site::default());
    assert!(plain.is_err());
    let html = MarkupRules::html(&permitted);
    let plain = Markdown.render(&("> ".repeat(101) + "x"), html, &mut Site::default());
    assert!(plain.is_err());
}

/// What an inspection finds in `body`: each use, and the number of addresses and of what is not permitted.
fn found(body: &str, components: bool) -> (Vec<String>, usize, usize) {
    let shop = of_plugins(&["acme/shop"]);
    let (permitted, zone) = (PermittedHtml::built_in(), TimeZoneName::utc());
    let rules = MarkupRules {
        html: &permitted,
        components: components.then_some((&shop, &zone)),
    };
    let MarkupReport {
        links,
        refused,
        uses,
        ..
    } = Markdown.inspect(body, rules);
    let uses = uses.iter().map(|one| {
        let name = match &one.used {
            Used::Pattern(name) => format!("{name:?}"),
            Used::Component(tag) => tag.to_string(),
        };
        let mut text = String::new();
        write!(text, "{}:{} {name}", one.position.line, one.position.column).unwrap();
        text + if one.unformatted { " unformatted" } else { "" }
    });
    (uses.collect(), links.len(), refused.len())
}

#[test]
fn an_inspection_tells_every_use() {
    let body = "é <acme-shop-button to=\"/x\" label=\"b\" /> [a](/b)\n\n\
                > <other-shop-notice>\n> text\n> </other-shop-notice>\n\n\
                <acme-shop-notice>\n\ntext\n\n</acme-shop-notice>\n\n<use-pattern name=\"a\" />\n\n<use-pattern />\n";
    let uses = [
        "1:3 acme-shop-button",
        "3:3 other-shop-notice unformatted",
        "7:1 acme-shop-notice",
        "13:1 Some(PatternName(Slug(\"a\")))",
        "15:1 None",
    ];
    assert_eq!(found(body, true), (uses.map(str::to_owned).to_vec(), 1, 0));
    // An end is one if there is no beginning for it.
    let ends = "<acme-shop-notice />\n\n</acme-shop-notice>\n\n<acme-shop-key>a</acme-shop-key> b</acme-shop-key> </b>\n";
    let uses = [
        "1:1 acme-shop-notice",
        "3:1 acme-shop-notice",
        "5:1 acme-shop-key",
        "5:35 acme-shop-key",
    ];
    assert_eq!(found(ends, true).0, uses);
    // One without anything in it has nothing that is not formatted.
    let empty = "<acme-shop-notice>\n</acme-shop-notice>\n";
    assert_eq!(found(empty, true).0, ["1:1 acme-shop-notice"]);
    // Where components are not for, they are what HTML does not have.
    assert_eq!(found(body, false), (vec![], 1, 5));
    // As is a name that no component can have.
    assert_eq!(
        found("<x-y>a</x-y> <b onclick=\"x\">c</b>", true),
        (vec![], 0, 2)
    );
}

#[test]
fn rendering_the_result_again_changes_nothing() {
    let body = "# A\n\n<acme-shop-notice>\n\n<acme-shop-facts time=\"5\" />\n\nPress <acme-shop-key>K</acme-shop-key>\n\n\
                </acme-shop-notice>\n\n<acme-shop-picture file=\"/a.png\" alt=\"A\" />\n";
    let once = html(body);
    // Empty lines between blocks show nothing.
    let lines = |html: &str| -> Vec<String> {
        let lines = html.lines().filter(|line| !line.is_empty());
        lines.map(str::to_owned).collect()
    };
    assert_eq!(lines(&html(&once)), lines(&once));
}

/// Elements that end by themselves, as those of a list, end in the inside where they began.
#[test]
fn elements_without_an_end_do_not_go_on_after_a_component() {
    for (inside, shown) in [
        ("<p>one\n", "<p>one</p>"),
        ("<li>one\n", "\none\n"),
        ("<select><option>one<option>two</select>\n", "onetwo"),
        ("<ul><li>one<li>two</ul>\n", "<li>one</li><li>two</li>"),
        ("<dl><dt>one<dd>two</dl>\n", "<dt>one</dt><dd>two</dd>"),
    ] {
        let html = html(&format!(
            "<acme-shop-notice>\n\n{inside}\n</acme-shop-notice>\n\nafter\n"
        ));
        assert!(html.contains(shown), "{inside}: {html}");
        assert!(html.ends_with("</div>\n<p>after</p>\n"), "{inside}: {html}");
    }
}

/// Drawings and formulas are taken away with all that is in them. With them goes the place of a component, so nobody can
/// say any more which place is whose: the others are shown, and no theme changes them.
#[test]
fn a_component_that_is_taken_away_with_its_element_leaves_the_others() {
    for name in ["svg", "math", "template"] {
        let body = format!(
            "x <{name}><acme-shop-key>K</acme-shop-key></{name}> <acme-shop-key>L</acme-shop-key>\n"
        );
        let shown = on(&mut Site::default(), &body);
        assert_eq!(shown.content.html, "<p>x  <kbd>L</kbd></p>\n", "{name}");
        assert_eq!(shown.content.uses, [], "{name}");
        assert_eq!(wrong(&shown), [""; 0], "{name}");
    }
}

/// A pattern has one value and nothing between its tags.
#[test]
fn a_wrong_use_of_a_pattern_shows_nothing_of_it() {
    for (body, shown, problems) in [
        (
            "<use-pattern name=\"hello\">\n\n</use-pattern>",
            "<p>Hello</p>",
            vec![],
        ),
        (
            "<use-pattern name=\"hello\">\n\nx\n\n</use-pattern>",
            "<p>x</p>",
            vec!["1:1 <use-pattern> Inside"],
        ),
        (
            "<use-pattern name=\"hello\" name=\"hello\" />",
            "",
            vec!["1:1 <use-pattern> name: is given twice"],
        ),
        (
            "<use-pattern name=\"hello\" kind=\"x\" />",
            "",
            vec!["1:1 <use-pattern> kind: is not a value of this component"],
        ),
    ] {
        let found = on(&mut Site::with(&[("hello", "Hello\n")]), body);
        assert_eq!(found.content.html.trim(), shown, "{body}");
        assert_eq!(wrong(&found), problems, "{body}");
    }
}

/// SC-002: other tools for Markdown, which know no components, show every word of every inside, formatted, whether
/// they pass on HTML or leave it out.
#[test]
fn other_tools_show_what_stands_inside() {
    let post = "Serves *four*.\n\n<acme-shop-facts time=\"25\" difficulty=\"easy\" />\n\n\
                <acme-shop-notice kind=\"warning\">\n\nDo not **shake** the tin.\n\n- Open it\n- Pour it\n\n\
                </acme-shop-notice>\n\nPress <acme-shop-key>*K*</acme-shop-key> to go on.\n\n\
                <use-pattern name=\"letters\" />\n\nThe end.\n";
    let shown = [
        "<p>Serves <em>four</em>.</p>",
        "<p>Do not <strong>shake</strong> the tin.</p>\n<ul>\n<li>Open it</li>\n<li>Pour it</li>\n</ul>",
        "<em>K</em>",
        " to go on.</p>",
        "<p>The end.</p>",
    ];
    for passed_on in [true, false] {
        let mut options = comrak::Options::default();
        options.render.r#unsafe = passed_on;
        let html = comrak::markdown_to_html(post, &options);
        assert_eq!(html.contains("acme-shop"), passed_on, "{html}");
        for part in shown {
            assert!(html.contains(part), "`{part}` in {html}");
        }
        assert!(passed_on || !html.contains("warning"), "{html}");
    }
}

/// A `/` ends a tag only where it is no part of a value.
#[test]
fn only_a_slash_of_its_own_ends_a_tag() {
    for (body, problems) in [
        ("a <acme-shop-key >b</acme-shop-key> c", vec![]),
        (
            "a <acme-shop-key kind=x/>b</acme-shop-key> c",
            vec!["1:3 <acme-shop-key> kind: is not a value of this component"],
        ),
        (
            "a <acme-shop-key kind=x />b</acme-shop-key> c",
            vec![
                "1:3 <acme-shop-key> kind: is not a value of this component",
                "1:28 <acme-shop-key> Unopened",
            ],
        ),
    ] {
        assert_eq!(mistaken(body).1, problems as Vec<&str>, "{body}");
    }
}

/// An end tag of `<plaintext>` is left out, and what follows it is told at its own place.
#[test]
fn a_component_after_the_end_of_plain_text_is_read_as_any_other() {
    let of = |before: &str| {
        mistaken(&format!(
            "<div>{before}<acme-shop-facts time=\"5\" /><acme-shop-key odd></acme-shop-key></div>"
        ))
    };
    let (html, wrong) = of("</plaintext>");
    assert_eq!(html, of("").0);
    assert_eq!(
        wrong,
        ["1:46 <acme-shop-key> odd: is not a value of this component"]
    );
}
