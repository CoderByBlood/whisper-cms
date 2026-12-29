//! Markdown becomes the HTML it means, its addresses lead where they are answered to, and its
//! headings have anchors (US1, US3, US4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_markup::Markdown;
use application::markup::{ContentMarkup, LinkAnswer, MarkupRules};
use domain::html::{AddressUse, PermittedHtml, RenderedContent};

/// `body` rendered, and the addresses asked for, each answered by `answer`.
fn answered(
    body: &str,
    answer: impl Fn(&str) -> LinkAnswer,
) -> (RenderedContent, Vec<(String, AddressUse)>) {
    let mut asked = Vec::new();
    let content = Markdown
        .render(
            body,
            MarkupRules::html(&PermittedHtml::built_in()),
            |written: &str, used| {
                asked.push((written.to_owned(), used));
                answer(written)
            },
        )
        .unwrap();
    (content.content, asked)
}

fn html(body: &str) -> String {
    answered(body, |to| LinkAnswer::Leads(to.to_owned())).0.html
}

fn nowhere(body: &str) -> String {
    answered(body, |_| LinkAnswer::Nowhere).0.html
}

/// The level, text, and anchor of each heading in `body`.
fn outline(body: &str) -> Vec<(u8, String, String)> {
    answered(body, |_| LinkAnswer::Nowhere)
        .0
        .outline
        .into_iter()
        .map(|entry| (entry.level, entry.text, entry.anchor.to_string()))
        .collect()
}

fn anchors(body: &str) -> Vec<String> {
    outline(body)
        .into_iter()
        .map(|(_, _, anchor)| anchor)
        .collect()
}

#[test]
fn headings_lists_and_links_become_their_elements() {
    assert_eq!(
        html("# Soup\n\n- leek\n- [salt](/salt/ \"Salt\")\n"),
        "<h1 id=\"soup\">Soup</h1>\n<ul>\n<li>leek</li>\n\
         <li><a href=\"/salt/\" title=\"Salt\">salt</a></li>\n</ul>\n"
    );
}

#[test]
fn githubs_extensions_become_their_elements() {
    assert_eq!(
        html("| a |\n| :-: |\n| b |\n"),
        "<table>\n<thead>\n<tr>\n<th align=\"center\">a</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n\
         <td align=\"center\">b</td>\n</tr>\n</tbody>\n</table>\n"
    );
    assert_eq!(
        html("~~old~~ https://example.com"),
        "<p><del>old</del> <a href=\"https://example.com\">https://example.com</a></p>\n"
    );
    let tasks = html("- [x] done\n- [ ] open\n");
    assert_eq!(tasks.matches("type=\"checkbox\"").count(), 2, "{tasks}");
    assert_eq!(tasks.matches("disabled=\"\"").count(), 2, "{tasks}");
    assert_eq!(tasks.matches("checked=\"\"").count(), 1, "{tasks}");
}

#[test]
fn a_footnote_and_its_reference_link_to_each_other() {
    let html = html("Text[^n]\n\n[^n]: The note.\n");
    for part in [
        "id=\"fnref-n\"",
        "href=\"#fn-n\"",
        "id=\"fn-n\"",
        "href=\"#fnref-n\"",
        "The note.",
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
}

#[test]
fn a_code_block_keeps_its_text_and_marks_its_language() {
    assert_eq!(
        html("```rust\nlet a: Vec<u8> = \"&\";\n\n  x\n```\n"),
        "<pre><code class=\"language-rust\">let a: Vec&lt;u8&gt; = \"&amp;\";\n\n  x\n\
         </code></pre>\n"
    );
}

#[test]
fn an_empty_body_gives_an_empty_result() {
    for body in ["", "\n", "  \n\t\n", "<!-- wp:paragraph -->"] {
        assert_eq!(html(body).trim(), "");
    }
    assert_eq!(html(""), "");
}

#[test]
fn line_endings_and_forbidden_characters_change_nothing() {
    let body = "# A\n\ntext\nmore\n\n<div>\nin\n</div>\n\n```\ncode\n```\n";
    assert_eq!(html(&body.replace('\n', "\r\n")), html(body));
    assert_eq!(html(&body.replace('\n', "\r")), html(body));
    assert_eq!(html("a\0b"), "<p>a\u{fffd}b</p>\n");
}

#[test]
fn permitted_html_is_kept_and_completed() {
    let body = "<details open><summary>More</summary>\n\nPress <kbd>Esc</kbd>.\n\n</details>\n";
    assert_eq!(
        html(body),
        "<details open=\"\"><summary>More</summary>\n<p>Press <kbd>Esc</kbd>.</p>\n</details>\n"
    );
    assert_eq!(html("a <em>b"), "<p>a <em>b</em></p><em>\n</em>");
    assert!(
        html("<table><tr><td colspan=\"2\">a</td></tr></table>")
            .contains("<td colspan=\"2\">a</td>")
    );
}

#[test]
fn html_left_half_written_does_not_swallow_the_markdown_after_it() {
    for half in [
        "<div title=\"left open",
        "<!-- left open",
        "<div><b title='",
        "<table",
    ] {
        let html = html(&format!("> {half}\n\n**after**\n"));
        assert!(html.contains("<strong>after</strong>"), "{half}: {html}");
    }
}

#[test]
fn plain_text_elements_do_not_swallow_the_markdown_after_them() {
    assert_eq!(
        html("a <plaintext> b\n\n**c**\n"),
        "<p>a  b</p>\n<p><strong>c</strong></p>\n"
    );
}

#[test]
fn list_entries_stay_in_lists_only() {
    assert_eq!(html("<ul><li>a</li></ul>"), "<ul><li>a</li></ul>\n");
    assert_eq!(
        html("<dl><dt>a</dt><dd>b</dd></dl>"),
        "<dl><dt>a</dt><dd>b</dd></dl>\n"
    );
    assert_eq!(html("<div><li>a</li><dt>b</dt></div>"), "<div>ab</div>\n");
    assert_eq!(
        html("<ul><li>a</li></ul><li>b</li>"),
        "<ul><li>a</li></ul>b\n"
    );
}

#[test]
fn the_content_of_scripts_and_the_like_is_not_shown() {
    assert_eq!(
        html("a <script>*b*</script> c <style>d</style> e"),
        "<p>a  c  e</p>\n"
    );
    assert_eq!(html("a <script>b <i>c</i> d</script> e"), "<p>a  e</p>\n");
    assert_eq!(html("a <script>b"), "<p>a b</p>\n");
    assert_eq!(
        html("a </script> <title>b</title><title>c"),
        "<p>a  c</p>\n"
    );
}

#[test]
fn each_address_is_asked_for_once_as_written() {
    let (content, asked) = answered(
        "[a](one.md#x) [b][ref] [![c](two.jpg)](three.md)\n\n\
         <img src=\"four.jpg\" srcset=\"five.jpg 1x, six.jpg 2x, seven.jpg, ,eight.jpg\">\n\n\
         <blockquote cite=\"nine.md\">q</blockquote>\n\n[ref]: <a b.md>\n",
        |to| LinkAnswer::Leads(format!("/{to}")),
    );
    let link = |written: &str| (written.to_owned(), AddressUse::Link);
    let load = |written: &str| (written.to_owned(), AddressUse::Load);
    assert_eq!(
        asked,
        [
            link("one.md#x"),
            link("a%20b.md"),
            link("three.md"),
            load("two.jpg"),
            load("four.jpg"),
            load("five.jpg"),
            load("six.jpg"),
            load("seven.jpg"),
            load("eight.jpg"),
            link("nine.md"),
        ]
    );
    for part in [
        "<a href=\"/one.md#x\">a</a>",
        "<a href=\"/a%20b.md\">b</a>",
        "<a href=\"/three.md\"><img src=\"/two.jpg\" alt=\"c\"></a>",
        "srcset=\"/five.jpg 1x, /six.jpg 2x, /seven.jpg, /eight.jpg\"",
        "<blockquote cite=\"/nine.md\">",
    ] {
        assert!(content.html.contains(part), "{part} in {}", content.html);
    }
}

#[test]
fn an_address_that_leads_nowhere_leaves_the_content_alone() {
    assert_eq!(nowhere("a [*b*](c.md \"T\") d"), "<p>a <em>b</em> d</p>\n");
    assert_eq!(nowhere("![*a* b](c.jpg \"T\")"), "<p>a b</p>\n");
    assert_eq!(nowhere("<a href=\"x\" title=\"T\">b</a> c"), "<p>b c</p>\n");
    assert_eq!(nowhere("<img src=\"x\"> c"), "<p> c</p>\n");
    assert_eq!(nowhere("<q cite=\"x\">a</q>"), "<p><q>a</q></p>\n");
    assert_eq!(
        answered("[![a](b.jpg)](c.md)", |to| match to {
            "b.jpg" => LinkAnswer::Leads("/b.jpg".to_owned()),
            _ => LinkAnswer::Nowhere,
        })
        .0
        .html,
        "<p><img src=\"/b.jpg\" alt=\"a\"></p>\n"
    );
    assert_eq!(
        answered("<img src=\"/a\" srcset=\"b 1x, c 2x\">", |to| match to {
            "b" => LinkAnswer::Nowhere,
            to => LinkAnswer::Leads(format!("/{}", to.trim_start_matches('/'))),
        })
        .0
        .html,
        "<img src=\"/a\" srcset=\"/c 2x\">\n"
    );
    assert_eq!(
        answered("<img src=\"/a\" srcset=\"b 1x\">", |to| match to {
            "b" => LinkAnswer::Nowhere,
            to => LinkAnswer::Leads(to.to_owned()),
        })
        .0
        .html,
        "<img src=\"/a\">\n"
    );
    // The end tag that is taken out is the one of the link that leads nowhere.
    assert_eq!(
        answered("<a href=\"no\">a<a href=\"/b\">b</a></a>", |to| match to {
            "no" => LinkAnswer::Nowhere,
            to => LinkAnswer::Leads(to.to_owned()),
        })
        .0
        .html,
        "<p>a<a href=\"/b\">b</a></p>\n"
    );
}

#[test]
fn an_anchor_is_made_from_the_text_of_its_heading() {
    for (heading, anchor) in [
        ("## Getting started", "getting-started"),
        ("## Überblick & Ziele", "überblick-ziele"),
        ("## The `code` of [a *link*](/x)", "the-code-of-a-link"),
        ("## A note[^1]\n\n[^1]: x", "a-note"),
        ("## ?!", "section"),
        ("##", "section"),
        ("<h2>In <b>HTML</b></h2>", "in-html"),
        ("Two\nlines\n---", "two-lines"),
    ] {
        assert_eq!(anchors(heading), [anchor], "{heading}");
    }
    assert_eq!(
        outline("# One `1`\n\n### Two\n# 日本語\n"),
        [
            (1, "One 1".to_owned(), "one-1".to_owned()),
            (3, "Two".to_owned(), "two".to_owned()),
            (1, "日本語".to_owned(), "日本語".to_owned()),
        ]
    );
    let levels: Vec<u8> = outline("# a\n## a\n### a\n#### a\n##### a\n###### a\n")
        .into_iter()
        .map(|(level, _, _)| level)
        .collect();
    assert_eq!(levels, [1, 2, 3, 4, 5, 6]);
}

#[test]
fn every_identifier_is_given_once() {
    assert_eq!(
        anchors("# Example\n# Example\n# Example"),
        ["example", "example-1", "example-2"]
    );
    assert_eq!(anchors("# A\n# A 1\n# A"), ["a", "a-1", "a-2"]);
    // The author's own identifiers come first, wherever they are.
    assert_eq!(anchors("# A\n\n<p id=\"a\">x</p>"), ["a-1"]);
    assert_eq!(
        anchors("<h2 id=\"Mine\">A</h2>\n\n# Mine"),
        ["Mine", "mine"]
    );
    let twice = html("<p id=\"a\">x</p>\n<p id=\"a\">y</p>\n<p id=\"\">z</p>");
    assert_eq!(twice, "<p id=\"a\">x</p>\n<p>y</p>\n<p>z</p>\n");
    // A browser repeats formatting that is left open, with its identifier.
    let repeated = html("<b id=\"x\">a\n\nb\n\nc");
    assert_eq!(repeated.matches("id=\"x\"").count(), 1, "{repeated}");
}

#[test]
fn many_equal_headings_are_numbered_in_order() {
    let found = anchors(&"# a\n".repeat(2000));
    assert_eq!(found.len(), 2000);
    assert_eq!(found.last().unwrap(), "a-1999");
}

/// Addresses that start with `/gone` lead nowhere, and others where they say.
fn known(written: &str, _: AddressUse) -> LinkAnswer {
    if written.starts_with("/gone") {
        LinkAnswer::Nowhere
    } else {
        LinkAnswer::Leads(written.to_owned())
    }
}

#[test]
fn each_address_of_an_element_is_answered_by_itself() {
    for (body, expected) in [
        (
            "<img src=\"/a.jpg\" srcset=\"/a.jpg, /gone.jpg 2x, /b.jpg 3x\">",
            "<img src=\"/a.jpg\" srcset=\"/a.jpg, /b.jpg 3x\">",
        ),
        (
            "<img src=\"/a.jpg\" srcset=\"/gone.jpg 2x\">",
            "<img src=\"/a.jpg\">",
        ),
        ("<img src=\"/gone.jpg\" alt=\"Soup\">", "Soup"),
        ("<q cite=\"/gone/\">x</q>", "<q>x</q>"),
        (
            "<a href=\"/gone/\">x</a> <a href=\"/b/\">y</a>",
            "x <a href=\"/b/\">y</a>",
        ),
        ("<input type=\"text\">x", "x"),
        ("<p src=\"/a.jpg\">x</p>", "<p>x</p>"),
    ] {
        let rendered = Markdown
            .render(body, MarkupRules::html(&PermittedHtml::built_in()), known)
            .unwrap();
        let html = rendered.content.html.replace("<p>", "").replace("</p>", "");
        let expected = expected.replace("<p>", "").replace("</p>", "");
        assert_eq!(html.trim(), expected, "{body}");
    }
}

#[test]
fn formatting_that_crosses_a_paragraph_is_closed_in_both() {
    assert_eq!(
        html("<div><b>a<p>b</b>c</p></div>"),
        "<div><b>a</b><p><b>b</b>c</p></div>\n"
    );
}

/// The text of each picture of `body`, and whether it is alone in a link.
fn pictures(body: &str) -> Vec<(Option<String>, bool, (u32, u32))> {
    let html = PermittedHtml::built_in();
    let report = Markdown.inspect(body, MarkupRules::html(&html));
    let pictures = report.pictures.into_iter();
    let place = |at: application::configuration::Position| (at.line, at.column);
    pictures
        .map(|one| (one.alt, one.is_alone, place(one.position)))
        .collect()
}

#[test]
fn the_text_of_a_picture_is_what_a_reader_would_hear() {
    let text = |text: &str| Some(text.to_owned());
    for (body, alt) in [
        (
            "![A *big* `bowl`\nof soup](a.jpg)",
            text("A big bowl of soup"),
        ),
        ("![A ![small](b.jpg) bowl](a.jpg)", text("A small bowl")),
        ("![A [bowl](b.md)](a.jpg)", text("A bowl")),
        ("![*  *](a.jpg)", text("*  *")),
        ("![&nbsp;](a.jpg)", None),
        ("<img alt=' a\nb ' src=a.jpg>", text("a\nb")),
        ("<img src=a.jpg alt>", text("")),
        ("<div>\n<img src=a.jpg alt=' '>\n</div>", None),
        ("<img>", None),
    ] {
        let found: Vec<_> = { pictures(body).into_iter() }.map(|one| one.0).collect();
        assert_eq!(found, [alt], "{body}");
    }
    assert_eq!(pictures("`![](a.jpg)` <button><!-- <img> -->"), []);
    let places: Vec<_> = pictures("a ![](a.jpg)\n\n> <p>b <img></p>");
    let places: Vec<_> = places.into_iter().map(|one| one.2).collect();
    assert_eq!(places, [(1, 3), (3, 8)]);
}

#[test]
fn a_decorative_picture_is_alone_in_a_link_without_words() {
    for (body, alone) in [
        ("[<img src=a.jpg alt=''>](b.md)", vec![true]),
        ("[<img src=a.jpg alt=''> ](b.md \" \")", vec![true]),
        ("[<img src=a.jpg alt=''>](b.md \"Home\")", vec![false]),
        ("[<img src=a.jpg alt=''> Home](b.md)", vec![false]),
        ("[`Home` <img src=a.jpg alt=''>](b.md)", vec![false]),
        (
            "[<img src=a.jpg alt=''><img src=b.jpg alt='B'>](b.md)",
            vec![false; 2],
        ),
        (
            "[<img src=a.jpg alt=''><img src=b.jpg alt=''>](b.md)",
            vec![true; 2],
        ),
        ("[![](a.jpg)](b.md)", vec![false]),
        ("[<img src=a.jpg alt=''>](b.md) words", vec![true]),
        ("<a href=b.md><img src=a.jpg alt=''></a> words", vec![true]),
        ("<a href=b.md><img src=a.jpg alt=''> words</a>", vec![false]),
        (
            "<a href=b.md title='Home'><img src=a.jpg alt=''></a>",
            vec![false],
        ),
        (
            "<a href=b.md aria-label='Home'><img src=a.jpg alt=''></a>",
            vec![false],
        ),
        (
            "<a href=b.md>\n\n<img src=a.jpg alt=''>\n\n</a>\n\nwords",
            vec![true],
        ),
        ("<a href=b.md><img src=a.jpg alt=''>", vec![true]),
        ("<a name=b><img src=a.jpg alt=''></a>", vec![false]),
        ("<img src=a.jpg alt=''>", vec![false]),
    ] {
        let found: Vec<_> = { pictures(body).into_iter() }.map(|one| one.1).collect();
        assert_eq!(found, alone, "{body}");
    }
}
