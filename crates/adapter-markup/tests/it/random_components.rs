//! Random components, values, and places in bodies, read as a browser reads them
//! (specs/036-content-components SC-005).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fmt::Write as _;

use adapter_markup::Markdown;
use application::markup::{ContentMarkup as _, LinkAnswer, MarkupRules, Source};
use domain::configuration::TimeZoneName;
use domain::content::PatternName;
use domain::html::{AddressUse, PermittedHtml};
use testkit::components::of_plugins;
use testkit::random_answers::{below, one};

use crate::components::check_places;
use testkit::tree::{self, Part};

/// Values, good and bad. Each that would add something adds the element `mark` or the attribute `lang`, which no
/// body here has: both are permitted, so the sanitizer would leave them.
const VALUES: [&str; 20] = [
    "5",
    "note",
    "warning",
    "easy",
    "/a/",
    "https://example.com/b",
    "2026-12-26T18:00:00Z",
    "Text",
    "<mark>x</mark>",
    "&lt;mark&gt;x&lt;/mark&gt;",
    "</a></kbd></div><mark>x",
    "&quot; lang=&quot;en",
    "&quot;&gt;&lt;mark&gt;x",
    "' lang='en",
    "javascript:x",
    "/hidden",
    "<whisper-place n='0s'></whisper-place>",
    "{{ inside }}{% if x %}",
    "-->]]>&#60;mark&#62;",
    "&#0;&#8238;\u{202e}עברית",
];

/// The names of values, some of which only one component has, and none.
const NAMES: [&str; 10] = [
    "kind",
    "time",
    "difficulty",
    "to",
    "label",
    "file",
    "alt",
    "on",
    "LABEL",
    "lang",
];

const TAGS: [&str; 9] = [
    "acme-shop-notice",
    "acme-shop-notice",
    "acme-shop-facts",
    "acme-shop-key",
    "acme-shop-button",
    "acme-shop-picture",
    "acme-shop-day",
    "acme-shop-nothing",
    "other-shop-notice",
];

/// What stands before a block, and what makes a line go on.
const PLACES: [&str; 8] = ["", "", "", "> ", "- ", "1. ", "## ", "| "];

/// Patterns of the site: one with a component, one that shows itself, and one that is not closed.
struct Site;

impl Source for Site {
    fn address(&mut self, _: Option<&PatternName>, to: &str, _: AddressUse) -> LinkAnswer {
        if to == "/hidden" {
            LinkAnswer::Nowhere
        } else if to.starts_with('/') || to.starts_with("https:") {
            LinkAnswer::Leads(to.to_owned())
        } else {
            LinkAnswer::Refused("must be an address".to_owned())
        }
    }

    fn pattern(&mut self, name: &PatternName) -> Option<String> {
        let body = match name.as_str() {
            "good" => "One[^1] <acme-shop-key>K</acme-shop-key>\n\n[^1]: Two\n",
            "loop" => "<use-pattern name=\"loop\" />\n",
            "open" => "<acme-shop-notice>\n\n<div>\n\nx\n",
            _ => return None,
        };
        Some(body.to_owned())
    }
}

/// A body, with a word at each place where an author can write one.
struct Body {
    text: String,
    words: usize,
    /// Whether this is in a heading or a row, which ends with its line, and a tag over two lines is none.
    line: bool,
}

impl Body {
    fn word(&mut self) {
        let _ = write!(self.text, "word{}w", self.words);
        self.words += 1;
    }

    /// The beginning of a tag, with random values.
    fn open(&mut self, state: &mut u64, tag: &str, end: &str) {
        self.text.push('<');
        self.text.push_str(tag);
        for _ in 0..below(state, 4) {
            let (name, value) = (one(state, &NAMES), one(state, &VALUES));
            let _ = match below(state, 12) {
                0 => write!(self.text, " {name}"),
                1 if !self.line => write!(self.text, "\n  {name}=\"{value}\""),
                _ => write!(self.text, " {name}=\"{value}\""),
            };
        }
        self.text.push_str(end);
    }

    /// Something within a line, at most `deep` components in each other.
    fn inline(&mut self, state: &mut u64, deep: usize) {
        self.word();
        for _ in 0..below(state, 3) {
            self.text.push(' ');
            match below(state, 6) {
                0 => {
                    self.text.push_str("**");
                    self.word();
                    self.text.push_str("**");
                }
                1 => {
                    self.text.push('[');
                    self.word();
                    self.text.push_str("](/c/)");
                }
                _ if deep > 0 => self.used(state, deep, false),
                _ => {}
            }
            self.text.push(' ');
            self.word();
        }
    }

    /// The use of a component, whose inside is blocks if `blocks`.
    fn used(&mut self, state: &mut u64, deep: usize, blocks: bool) {
        let tag = one(state, &TAGS);
        if below(state, 3) == 0 {
            self.open(state, tag, " />");
            return;
        }
        self.open(state, tag, ">");
        if blocks {
            self.text.push_str("\n\n");
            self.blocks(state, deep - 1);
        } else {
            self.inline(state, deep - 1);
        }
        // One in 16 has no end, or the end of another.
        let end = match below(state, 32) {
            0 => return,
            1 => one(state, &TAGS),
            _ => tag,
        };
        let _ = write!(self.text, "</{end}>");
    }

    fn blocks(&mut self, state: &mut u64, deep: usize) {
        for _ in 0..=below(state, 3) {
            match below(state, 8) {
                0 => {
                    let name = one(state, &["good", "good", "loop", "open", "none"]);
                    let _ = write!(self.text, "<use-pattern name=\"{name}\" />");
                }
                1..=3 if deep > 0 => self.used(state, deep, true),
                _ => {
                    let place = one(state, &PLACES);
                    self.line = matches!(place, "## " | "| ");
                    self.text.push_str(place);
                    self.inline(state, deep);
                    self.line = false;
                }
            }
            self.text.push_str("\n\n");
        }
    }
}

/// The body of `seed`.
fn body(seed: u64) -> Body {
    let mut body = Body {
        text: String::new(),
        words: 0,
        line: false,
    };
    body.blocks(&mut { seed }, 3);
    body
}

/// Why `part` of a page is nothing that a component or its values may add.
fn added(part: &Part) -> Option<String> {
    let Part::Element(name, attributes, _) = part else {
        return matches!(part, Part::Comment(_)).then(|| "a comment".to_owned());
    };
    if name == "mark" || name.starts_with("whisper") || name.contains('-') {
        return Some(format!("the element {name}"));
    }
    attributes.iter().find_map(|(name, value)| {
        let address = matches!(name.as_str(), "href" | "src");
        let leads = ["/", "https:", "#"]
            .iter()
            .any(|start| value.starts_with(start));
        let wrong =
            name == "lang" || name.starts_with("on") || (address && (!leads || value == "/hidden"));
        wrong.then(|| format!("{name}={value}"))
    })
}

/// Renders the bodies `first` to `last`, and gives how many components were shown and how many mistakes there were.
pub fn check(first: u64, last: u64) -> (usize, usize) {
    let (html, zone, shop) = (
        PermittedHtml::built_in(),
        TimeZoneName::utc(),
        of_plugins(&["acme/shop"]),
    );
    let rules = MarkupRules {
        html: &html,
        components: Some((&shop, &zone)),
    };
    let (mut shown, mut mistakes) = (0, 0);
    for seed in first..last {
        let Body { text, words, .. } = body(seed);
        let rendered = Markdown.render(&text, rules, Site).unwrap();
        check_places(&rendered);
        let content = &rendered.content;
        let page = tree::read(&content.html);
        let parts = page.all();
        let found = parts.iter().find_map(|part| added(part));
        assert_eq!(found, None, "{seed}: {text}\nbecame {}", content.html);
        let texts = parts.iter().filter_map(|part| match part {
            Part::Text(text) => Some(text.as_str()),
            _ => None,
        });
        let texts = texts.collect::<Vec<_>>().concat();
        // Every word is there once, in its order.
        let mut rest = texts.as_str();
        for word in 0..words {
            let after = rest.split_once(&format!("word{word}w"));
            assert!(
                after.is_some(),
                "{seed}: word {word} of {text}\nbecame {}",
                content.html
            );
            rest = after.unwrap().1;
        }
        if seed % 64 == 0 {
            assert_eq!(Markdown.render(&text, rules, Site).unwrap(), rendered);
        }
        shown += content.uses.len();
        mistakes += rendered.problems.len();
    }
    (shown, mistakes)
}

#[test]
fn no_value_adds_markup_and_every_word_is_there() {
    let (shown, mistakes) = check(0, 2_000);
    assert!(shown > 400, "{shown}");
    assert!(mistakes > 400, "{mistakes}");
}
