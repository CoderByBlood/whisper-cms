//! Contract tests of the text of HTML that a search finds (specs/030-site-search FR-002, research R6).

use domain::html::RenderedContent;

/// The words of `html`, as a search takes them.
fn words(html: &str) -> Vec<String> {
    let content = RenderedContent {
        html: html.to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    };
    content
        .text()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

#[test]
fn tags_of_blocks_divide_words_and_tags_in_a_line_do_not() {
    assert_eq!(
        words("<p>one</p><p>two<br>three</p>"),
        ["one", "two", "three"]
    );
    assert_eq!(words("<td>a</td><td>b</td>"), ["a", "b"]);
    assert_eq!(words("<p>un<em>believ</em>able</p>"), ["unbelievable"]);
}

#[test]
fn no_tag_name_or_attribute_is_a_word_but_the_description_of_an_image_is() {
    let html = "<p class=\"box\" title=\"tip\"><a href=\"/sea/\">x</a>\
                <img src=\"boat.jpg\" alt=\"A &quot;red&quot; boat\" title=\"seen\">y</p>";
    assert_eq!(words(html), ["x", "A", "\"red\"", "boat", "y"]);
    // The value of another attribute that looks like a description is none.
    assert_eq!(words("<img title=\"x alt=\" src=\"y\">z"), ["z"]);
    assert_eq!(words("<img src=\"alt=\" alt=\"boat\">"), ["boat"]);
    assert_eq!(words("<p alt=\"none\">z</p>"), ["z"]);
}

#[test]
fn characters_that_html_writes_as_entities_are_themselves() {
    assert_eq!(
        words("<p>R&amp;D &lt;b&gt; a&nbsp;b & c</p>"),
        ["R&D", "<b>", "a", "b", "&", "c"]
    );
}

/// However long, and wherever its characters begin.
#[test]
fn a_long_text_is_whole() {
    for start in ["", "a", "ab"] {
        let text = format!("{start}{}", "wörd→".repeat(1_000));
        assert_eq!(words(&format!("<p>{text}</p>")), [text]);
    }
}

/// An excerpt is made of what is read, without the descriptions of images.
#[test]
fn the_first_words_have_no_descriptions() {
    let html = "<p>One <img src=\"a.jpg\" alt=\"boat\"> two</p>".to_owned();
    let content = RenderedContent {
        html,
        outline: Vec::new(),
        uses: Vec::new(),
    };
    assert_eq!(content.first_words(9), "One two");
    assert_eq!(content.first_words(2), "One two");
    assert_eq!(content.first_words(1), "One…");
    assert_eq!(content.first_words(0), "…");
}

#[test]
fn unfinished_html_gives_what_there_is() {
    assert_eq!(words("one <a href=\"x"), ["one"]);
    assert_eq!(words("<img alt=\"boat"), ["boat"]);
    assert_eq!(words(""), Vec::<String>::new());
}
