//! No body, and no page into which something is put, takes time out of proportion to its size (SC-005, research R1 and R3). These tests run
//! alone, in a release build, with the profile `timing`.

use std::time::{Duration, Instant};

use adapter_markup::{Insertions, Markdown};
use application::markup::{ContentMarkup, LinkAnswer, MarkupRules};
use application::proposals::InsertionMarkup;
use domain::html::PermittedHtml;

/// The largest body that a content file can hold.
const LARGEST: usize = 16 << 20;

/// The smallest body that is measured.
const SMALLEST: usize = 64 << 10;

/// The shortest time that is compared: below it, a body that no longer fits a cache of the
/// processor can take more than three times as long as one that does.
const MEASURABLE: Duration = Duration::from_millis(100);

/// A body built to make reading slow: its name, what comes first, and what is repeated after it.
type Pattern = (&'static str, String, String);

fn pattern(name: &'static str, first: &str, repeated: &str) -> Pattern {
    (name, first.to_owned(), repeated.to_owned())
}

fn patterns() -> Vec<Pattern> {
    let mut patterns = html();
    patterns.extend(markdown());
    patterns
}

/// Patterns of text, tags, and raw elements.
fn html() -> Vec<Pattern> {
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
fn markdown() -> Vec<Pattern> {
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
fn body(first: &str, repeated: &str, size: usize) -> String {
    let times = (size - first.len().min(size)) / repeated.len();
    format!("{first}{}", repeated.repeat(times))
}

/// How long checking and rendering `body` take, with links that lead somewhere and nowhere.
fn taken(body: &str) -> Duration {
    let permitted = PermittedHtml::built_in();
    let start = Instant::now();
    let report = Markdown.inspect(body, MarkupRules::html(&permitted));
    let leads = Markdown.render(body, MarkupRules::html(&permitted), |to: &str, _| {
        LinkAnswer::Leads(to.into())
    });
    let nowhere = Markdown.render(body, MarkupRules::html(&permitted), |_: &str, _| {
        LinkAnswer::Nowhere
    });
    let taken = start.elapsed();
    assert_eq!(leads.err(), report.excess);
    assert_eq!(nowhere.err(), report.excess);
    taken
}

/// The first size at which `body` takes long enough to be measured, and its time.
fn measurable(first: &str, repeated: &str) -> (usize, Duration) {
    let mut size = SMALLEST;
    loop {
        let time = taken(&body(first, repeated, size));
        if time >= MEASURABLE || size * 2 >= LARGEST {
            return (size, time);
        }
        size *= 2;
    }
}

/// The size of a body and how long it, twice, and four times as much take, if each takes over
/// three times as long as the one before.
fn out_of_step(first: &str, repeated: &str) -> Option<(usize, [Duration; 3])> {
    let over = |time: Duration, before: Duration| time > before.max(MEASURABLE) * 3;
    let (size, time) = measurable(first, repeated);
    let twice = taken(&body(first, repeated, size * 2));
    // Where a body outgrows the processor's cache, the time takes one step of about three times.
    // Work out of step with the size shows at the next doubling too.
    let again = over(twice, time).then(|| taken(&body(first, repeated, size * 4)))?;
    over(again, twice).then_some((size, [time, twice, again]))
}

#[test]
fn twice_the_size_takes_at_most_three_times_as_long() {
    let slow: Vec<String> = patterns()
        .into_iter()
        .filter_map(|(name, first, repeated)| {
            // Other work on the machine can slow one measurement, but not each of them.
            let tries: Vec<_> = (0..3)
                .map_while(|_| out_of_step(&first, &repeated))
                .collect();
            (tries.len() == 3).then(|| format!("{name}: {tries:?}"))
        })
        .collect();
    assert_eq!(slow, Vec::<String>::new());
}

/// One pattern for each part that reads a body: the Markdown parser's blocks, brackets, and
/// emphasis, then the readers of tags and raw elements, the search for limits, the sanitizer, and
/// the numbering of headings. Each takes seconds at the largest size, so only these are tried there.
const AT_THE_LARGEST: [&str; 8] = [
    "quotes on lines",
    "open brackets",
    "stars and underscores",
    "open tags of a block",
    "raw elements in turn",
    "elements in each other",
    "references",
    "numbered headings",
];

#[test]
fn the_largest_body_takes_time_in_step_with_its_size() {
    let slow: Vec<String> = patterns()
        .into_iter()
        .filter(|(name, _, _)| AT_THE_LARGEST.contains(name))
        .filter_map(|(name, first, repeated)| {
            // Three doublings, each of which may take three times as long.
            let eighth = taken(&body(&first, &repeated, LARGEST / 8));
            let largest = taken(&body(&first, &repeated, LARGEST));
            (largest > eighth * 27).then(|| format!("{name}: {eighth:?}, then {largest:?}"))
        })
        .collect();
    assert_eq!(slow, Vec::<String>::new());
}

/// Pages built to make finding their places slow (specs/026-plugin-response-proposals research R5).
fn pages() -> Vec<Pattern> {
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

#[test]
fn finding_the_places_of_a_page_takes_time_in_step_with_its_size() {
    /// The size of a page that is measured, and four times that size.
    const SIZES: [usize; 2] = [1 << 20, 4 << 20];
    let taken = |page: &str| {
        let start = Instant::now();
        std::hint::black_box(Insertions.places(page));
        start.elapsed()
    };
    let slow: Vec<String> = pages()
        .into_iter()
        .filter_map(|(name, first, repeated)| {
            let pages = SIZES.map(|size| body(&first, &repeated, size));
            let tries: Vec<_> = (0..3)
                .map(|_| pages.each_ref().map(|page| taken(page)))
                .take_while(|[one, four]| *four > (*one).max(MEASURABLE / 4) * 8)
                .collect();
            (tries.len() == 3).then(|| format!("{name}: {tries:?}"))
        })
        .collect();
    assert_eq!(slow, Vec::<String>::new());
}
