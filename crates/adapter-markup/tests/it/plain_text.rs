//! The text of content that extensions get, of all that Markdown can be
//! (specs/038-sitemaps-discovery research R6).

use adapter_markup::Markdown;
use application::markup::{ContentMarkup as _, MarkupRules};
use domain::html::PermittedHtml;

use crate::examples::{EXAMPLES, Example, below_the_site};
use crate::reader::{Piece, pieces};

/// What a browser shows of `html`, and what describes its pictures, without any space.
fn seen(html: &str) -> String {
    let texts = pieces(html).into_iter().map(|piece| match piece {
        Piece::Text(text) => text,
        Piece::Open(name, attributes) if name == "img" => {
            let mut attributes = attributes.into_iter();
            let alt = attributes.find(|(name, _)| name == "alt");
            alt.map_or_default(|(_, alt)| alt)
        }
        _ => String::new(),
    });
    texts.collect::<String>().split_whitespace().collect()
}

/// The text of every published example has the words that the search takes from the same content, and all
/// that a reader sees.
#[test]
fn it_has_the_words_that_the_search_takes_and_all_that_is_seen() {
    let mut count = 0;
    for file in EXAMPLES {
        let examples: Vec<Example> = serde_json::from_str(file).unwrap();
        for example in examples {
            let permitted = PermittedHtml::built_in();
            let rules = MarkupRules::html(&permitted);
            let rendered = Markdown.render(&example.markdown, rules, below_the_site);
            let content = rendered.unwrap().content;
            let (text, cut) = content.plain_text(usize::MAX);
            assert!(!cut);
            let search = content.text();
            let words: Vec<_> = search.split_whitespace().collect();
            assert_eq!(text, words.join(" "), "{}", example.number);
            assert_eq!(words.concat(), seen(&content.html), "{}", example.number);
            count += 1;
        }
    }
    assert!(count > 650, "{count}");
}
