//! Contract tests of the text of content that extensions get (specs/038-sitemaps-discovery research R6).

use domain::html::RenderedContent;
use proptest::prelude::*;

fn content(html: &str) -> RenderedContent {
    RenderedContent {
        html: html.to_owned(),
        outline: Vec::new(),
        uses: Vec::new(),
    }
}

/// All of the text of `html`.
fn text(html: &str) -> String {
    let (text, cut) = content(html).plain_text(usize::MAX);
    assert!(!cut);
    text
}

#[test]
fn words_are_one_space_apart_and_blocks_divide_them() {
    let html = "<h2 id=\"a\">Red\n boats</h2>\n<ul>\n<li>one</li><li>two</li></ul>\n\
                <table><tr><td>a</td><td>b</td></tr></table><p>un<em>believ</em>able<br>sea</p>";
    assert_eq!(text(html), "Red boats one two a b unbelievable sea");
    assert_eq!(text(" <p> </p>\n"), "");
    assert_eq!(text("<p>R&amp;D &lt;b&gt; a&nbsp;b</p>"), "R&D <b> a b");
}

#[test]
fn a_picture_is_what_describes_it() {
    let html =
        "<p>One<img src=\"a.jpg\" alt=\"A &quot;red&quot; boat\">two <a href=\"/b/\">b</a></p>";
    assert_eq!(text(html), "One A \"red\" boat two b");
}

/// Whatever its length, it is cut only where a character ends, and only if there is more.
#[test]
fn it_ends_at_the_limit_between_two_characters() {
    let page = content("<p>é<b>é</b> 写真</p>\n");
    let whole = "éé 写真";
    for most in 0..=whole.len() + 1 {
        let (text, cut) = page.plain_text(most);
        assert!(
            text.len() <= most && whole.starts_with(&text),
            "{most}: {text}"
        );
        assert_eq!(cut, most < whole.len(), "{most}");
    }
    assert_eq!(page.plain_text(3), ("é".to_owned(), true));
    // No space is left at its end.
    assert_eq!(page.plain_text(6), ("éé".to_owned(), true));
}

proptest! {
    /// It has just the words that a search takes, and no markup.
    #[test]
    fn it_has_the_words_of_the_search(
        parts in proptest::collection::vec(
            prop_oneof![
                "[a-zé写 \n]{0,12}".prop_map(String::from),
                proptest::sample::select(vec![
                    "<p>", "</p>", "<em>", "</em>", "<br>", "&amp;", "&lt;", "&gt;", "&quot;", "&nbsp;",
                    "<img src=\"a\" alt=\"x &lt; y\">", "<li>", "</li>",
                ]).prop_map(str::to_owned),
            ],
            0..30,
        ),
        most in 0_usize..60,
    ) {
        let html = parts.concat();
        let words = content(&html).text().split_whitespace().collect::<Vec<_>>().join(" ");
        prop_assert_eq!(&text(&html), &words);
        let (part, cut) = content(&html).plain_text(most);
        prop_assert!(part.len() <= most && words.starts_with(&part));
        prop_assert_eq!(cut, part != words);
    }
}
