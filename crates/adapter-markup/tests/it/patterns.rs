//! Bodies built to make reading them slow, and pages built to make finding their places slow (SC-005, research R1 and R3;
//! specs/026-plugin-response-proposals research R5).

use adapter_markup::Markdown;
use application::markup::{ContentMarkup, LinkAnswer, MarkupRules};
use domain::html::PermittedHtml;

/// A body built to make reading slow: its name, what comes first, and what is repeated after it.
pub type Pattern = (&'static str, String, String);

fn pattern(name: &'static str, first: &str, repeated: &str) -> Pattern {
    (name, first.to_owned(), repeated.to_owned())
}

pub fn patterns() -> Vec<Pattern> {
    let mut patterns = html();
    patterns.extend(markdown());
    patterns
}

/// Patterns of text, tags, and raw elements.
pub fn html() -> Vec<Pattern> {
    let attributes = (0..100)
        .map(|n| format!(" a{n}"))
        .collect::<Vec<_>>()
        .concat();
    let many = (0..30)
        .map(|n| format!("<b title={n}>"))
        .collect::<Vec<_>>()
        .concat();
    vec![
        // Taking out what is not permitted, or leads nowhere, must not make the rest slow to read.
        pattern("text around elements taken out", "", "&<x></x>"),
        pattern("text around links taken out", "", "&[](/x)"),
        pattern("text around images taken out", "", "&![](/x)"),
        pattern("text around entries taken out", "<div>\n", "&<li></li>"),
        pattern("elements around links taken out", "<p>\n", "<a href=/x><b>"),
        pattern("elements around entries taken out", "<p>\n", "<li><div>"),
        pattern("elements after plain text", "<plaintext>\n", "<div>"),
        pattern("text", "", "Plain *text* with a [link](/x) and `code`.\n\n"),
        pattern("ampersands", "", "&"),
        pattern("ampersands apart", "", "&&&&&&&&&&&&&&&&&&&&&&&& text\n\n"),
        pattern("no-break spaces", "", "\u{a0}"),
        pattern(
            "ampersands in values",
            "",
            "<b title=\"&&&&&&&&&&&&&&&&&&\">x</b> ",
        ),
        pattern("one value of ampersands", "<b title=\"", "&"),
        pattern("references", "", "&amp;"),
        pattern("less-thans", "", "<"),
        pattern("open tags", "", "<a "),
        pattern("open tags of a block", "<div>\n", "<a "),
        pattern("open comments", "", "a <!-- "),
        pattern("open comments of a block", "<div>\n", "<!-- "),
        pattern("open declarations", "", "a <!A "),
        // Each of these hid from the first look the attributes that follow.
        pattern("attributes after a comment", "<div><!-- --!><b", " a=b"),
        pattern(
            "attributes after an end tag without a name",
            "<div></\"<!-- ><b",
            " a=b",
        ),
        pattern(
            "attributes after a script in a script",
            "<div><script><!--<script></script><!-- </script></script><b",
            " a=b",
        ),
        pattern("dashes of a comment", "<div>\n<!--", "-"),
        pattern("almost ends of comments", "<div>\n<!--", "--!"),
        pattern("comments", "<div>\n", "<!-- --!>"),
        pattern("end tags without a name", "<div>\n", "</\""),
        pattern(
            "comments in scripts",
            "<div>\n<script>",
            "<!--<script></script>-->",
        ),
        pattern("open instructions", "", "a <? "),
        pattern("open character data", "", "a <![CDATA[ "),
        pattern("end tags", "<div>\n", "</b>"),
        pattern(
            "attributes at the limit",
            "",
            &format!("<b{attributes}>x</b> "),
        ),
        pattern("attributes over the limit", "<div", " a=b"),
        pattern("elements in each other", "<p>\n", "<div>"),
        pattern("links never closed", "<p>\n", "<a href=/x>"),
        pattern("formatting never closed", &format!("<p>{many}"), "<p>x"),
        pattern("formatting misnested", "<p>\n", "<b><i></b></i>"),
        pattern("tables in tables", "<p>\n", "<table><td>"),
        pattern("text in tables", "<table>\n", "x<b>y</b><tr>"),
        pattern("open scripts", "", "a <script> "),
        pattern("scripts", "", "a <script>b</script> "),
        pattern("open styles of a block", "<style>\n", "</s <"),
        pattern("almost ends of styles", "<style>\n", "</styl"),
        pattern(
            "raw elements in turn",
            "<div>\n",
            "<xmp></style><title></xmp></title>",
        ),
        pattern("identifiers", "<div>\n", "<p id=a>"),
        pattern("sources", "<img srcset=\"", "/a 1x, "),
        pattern("commas in sources", "<img srcset=\"", ","),
        pattern("styles", "<p style=\"", "color:red;"),
        pattern("forbidden characters", "", "\0"),
    ]
}

/// Patterns of Markdown.
pub fn markdown() -> Vec<Pattern> {
    vec![
        pattern("quotes", "", "> "),
        pattern("quotes on lines", "", "> > > a\n"),
        pattern("lists", "", "- "),
        pattern("lists on lines", "", "- a\n  - b\n    1. c\n"),
        pattern("open brackets", "", "["),
        pattern("open images", "", "!["),
        pattern("closed brackets", "", "]"),
        pattern("brackets in turn", "", "[]"),
        pattern("open links", "", "[a]("),
        pattern("open link targets", "", "[a](<b"),
        pattern("links in links", "", "[a](/b)["),
        pattern("stars", "", "*"),
        pattern("stars and words", "", "*a "),
        pattern("strong in turn", "", "*a **a "),
        pattern("stars and underscores", "", "*a_ "),
        pattern("strikes", "", "~a ~~b "),
        pattern("backticks", "", "`"),
        pattern("backticks of every length", "", "`a``b```c````d"),
        pattern("backslashes", "", "\\"),
        pattern("equal headings", "", "# a\n"),
        pattern("numbered headings", "", "# a 1\n# a\n"),
        pattern("headings in lists", "", "- # a\n"),
        pattern("table columns", "", "|a"),
        pattern("table rows", "|a|b|\n|-|-|\n", "|c|d|\n"),
        pattern(
            "short table rows",
            &format!("{}\n{}\n", "|a".repeat(500), "|-".repeat(500)),
            "|\n",
        ),
        pattern("task lists", "", "- [ ] a\n"),
        pattern("footnotes", "", "[^a] "),
        pattern("definitions of footnotes", "", "[^a]: b\n"),
        pattern("references to one footnote", "[^a]: b\n\n", "[^a]"),
        pattern("link references", "[a]: /b\n\n", "[a] "),
        pattern(
            "a long link reference",
            &format!("[a]: /{}\n\n", "b".repeat(50_000)),
            "[a] ",
        ),
        pattern("definitions of references", "", "[a]: /b\n"),
        pattern("bare addresses", "", "https://a.b "),
        pattern("one bare address", "https://a.b/", "("),
        pattern("closing brackets after an address", "https://a.b/", ")"),
        pattern("entities after an address", "https://a.b/", "&a;"),
        pattern("almost mail addresses", "", "a@"),
        pattern("words that are almost mail addresses", "", "a.b-"),
        pattern("colons", "", "http:"),
        pattern("w", "", "www."),
        pattern("line endings", "", "\n"),
        pattern("spaces", "", " "),
        pattern("spaces at the ends of lines", "", "a   \n"),
        pattern("tabs", "", "\ta\n"),
        pattern("rules", "", "***\n"),
        pattern("underlined headings", "", "a\n-\n"),
        pattern("a paragraph of underlines", "", "a\n= b\n"),
        pattern("fences", "", "```\n"),
    ]
}

/// The body of at most `size` bytes of a pattern.
pub fn body(first: &str, repeated: &str, size: usize) -> String {
    let times = (size - first.len().min(size)) / repeated.len();
    format!("{first}{}", repeated.repeat(times))
}

/// Pages built to make finding their places slow (specs/026-plugin-response-proposals research R5).
pub fn pages() -> Vec<Pattern> {
    let attributes: Vec<_> = (0..1_000).map(|number| format!(" a{number}")).collect();
    let attributes = attributes.concat();
    vec![
        pattern("heads", "", "<head>"),
        pattern("almost bodies", "<body>", "</body"),
        pattern("open tags", "", "<body "),
        pattern("open comments", "", "<!-- </body>"),
        pattern("open titles", "", "<title></body>"),
        pattern("attributes", "<body", " a</head>"),
        pattern(
            "attributes at the limit",
            "",
            &format!("<body{attributes}>"),
        ),
        pattern("one value", "<body title=\"", "</body>"),
        pattern("drawings", "", "<svg><title></body>"),
        pattern("less-thans", "", "<"),
    ]
}

/// Checks and renders `body`, with links that lead somewhere and nowhere.
pub fn read(body: &str) {
    let permitted = PermittedHtml::built_in();
    let report = Markdown.inspect(body, MarkupRules::html(&permitted));
    let leads = Markdown.render(body, MarkupRules::html(&permitted), |to: &str, _| {
        LinkAnswer::Leads(to.into())
    });
    let nowhere = Markdown.render(body, MarkupRules::html(&permitted), |_: &str, _| {
        LinkAnswer::Nowhere
    });
    assert_eq!(leads.err(), report.excess);
    assert_eq!(nowhere.err(), report.excess);
}
